//! Cabinet writer for `.onepkg` packages: one folder, no compression or MSZIP, no LZX.
//!
//! Microsoft Cabinet Format documentation: CFHEADER, CFFOLDER, CFFILE, CFDATA and the checksum
//! method CSUMCompute; MSZIP per [MS-MCI] 2 (`CK`, then a deflate stream per block of at most
//! 32 KiB). docs/onenote-write.md section 1.7.

use super::deflate::deflate_fixed;
use super::{WriteError, WriteResult};
use crate::cab::csum_compute;

/// How the one folder is compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pack {
    None,
    Mszip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackEntry {
    /// Path inside the package; `/` separates folders (written as `\`, as OneNote does).
    pub path: String,
    pub data: Vec<u8>,
}

/// 2026-01-01 in MS-DOS date format, a fixed value so the output is deterministic.
const DOS_DATE: u16 = (46 << 9) | (1 << 5) | 1;
const BLOCK: usize = 32 * 1024;

/// Write a Cabinet holding `entries` in one folder.
pub fn write_cab(entries: &[PackEntry], pack: Pack) -> WriteResult<Vec<u8>> {
    if entries.len() > 0xFFFF {
        return Err(WriteError::TooLarge("package entries"));
    }
    // The uncompressed folder: the files one after the other.
    let mut folder: Vec<u8> = Vec::new();
    let mut files: Vec<(u32, u32, &PackEntry)> = Vec::new();
    for e in entries {
        let start = folder.len();
        folder.extend_from_slice(&e.data);
        if folder.len() > (1 << 31) {
            return Err(WriteError::TooLarge("package"));
        }
        files.push((e.data.len() as u32, start as u32, e));
    }
    // CFDATA blocks.
    let mut blocks: Vec<Vec<u8>> = Vec::new();
    for chunk in folder.chunks(BLOCK) {
        let (body, cb_uncomp) = match pack {
            Pack::None => (chunk.to_vec(), chunk.len()),
            Pack::Mszip => {
                let mut b = vec![b'C', b'K'];
                b.extend_from_slice(&deflate_fixed(chunk));
                (b, chunk.len())
            }
        };
        if body.len() > 0xFFFF {
            return Err(WriteError::TooLarge("package block"));
        }
        let mut hdr = Vec::new();
        hdr.extend_from_slice(&(body.len() as u16).to_le_bytes());
        hdr.extend_from_slice(&(cb_uncomp as u16).to_le_bytes());
        let csum = csum_compute(&hdr, csum_compute(&body, 0));
        let mut b = Vec::new();
        b.extend_from_slice(&csum.to_le_bytes());
        b.extend_from_slice(&hdr);
        b.extend_from_slice(&body);
        blocks.push(b);
    }
    // CFFILE records.
    let mut ff: Vec<u8> = Vec::new();
    for (cb, off, e) in &files {
        let name = e.path.replace('/', "\\");
        let utf = !name.is_ascii();
        ff.extend_from_slice(&cb.to_le_bytes());
        ff.extend_from_slice(&off.to_le_bytes());
        ff.extend_from_slice(&0u16.to_le_bytes());
        ff.extend_from_slice(&DOS_DATE.to_le_bytes());
        ff.extend_from_slice(&0u16.to_le_bytes());
        ff.extend_from_slice(&(0x20u16 | if utf { 0x80 } else { 0 }).to_le_bytes());
        ff.extend_from_slice(name.as_bytes());
        ff.push(0);
    }
    let coff_files = 36u32 + 8;
    let coff_data = coff_files as usize + ff.len();
    let data_len: usize = blocks.iter().map(Vec::len).sum();
    let total = coff_data + data_len;
    if total > (1 << 31) {
        return Err(WriteError::TooLarge("package"));
    }
    let mut out: Vec<u8> = Vec::with_capacity(total);
    out.extend_from_slice(b"MSCF");
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&coff_files.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.push(3); // versionMinor
    out.push(1); // versionMajor
    out.extend_from_slice(&1u16.to_le_bytes()); // cFolders
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // flags
    out.extend_from_slice(&0u16.to_le_bytes()); // setID
    out.extend_from_slice(&0u16.to_le_bytes()); // iCabinet
    out.extend_from_slice(&(coff_data as u32).to_le_bytes());
    out.extend_from_slice(&(blocks.len() as u16).to_le_bytes());
    let method: u16 = match pack {
        Pack::None => 0,
        Pack::Mszip => 1,
    };
    out.extend_from_slice(&method.to_le_bytes());
    out.extend_from_slice(&ff);
    for b in &blocks {
        out.extend_from_slice(b);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{Limits, Warnings};

    #[test]
    fn reads_back_in_both_modes() {
        let entries = vec![
            PackEntry {
                path: "a.one".into(),
                data: (0..70_000u32).map(|i| (i % 13) as u8).collect(),
            },
            PackEntry {
                path: "dir/b.onetoc2".into(),
                data: b"hello".to_vec(),
            },
            PackEntry {
                path: "empty".into(),
                data: Vec::new(),
            },
        ];
        for pack in [Pack::None, Pack::Mszip] {
            let cab = write_cab(&entries, pack).unwrap_or_default();
            let mut w = Warnings::new(10);
            let got = crate::cab::read_cab(&cab, &Limits::default(), &mut w).unwrap_or_default();
            assert_eq!(got.len(), 3);
            assert_eq!(
                got.first().map(|e| e.data.clone()),
                entries.first().map(|e| e.data.clone())
            );
            assert_eq!(got.get(1).map(|e| e.path.as_str()), Some("dir/b.onetoc2"));
            assert!(w.is_empty());
        }
    }
}
