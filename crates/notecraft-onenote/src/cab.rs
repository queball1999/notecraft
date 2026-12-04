//! `.onepkg` unpacking: a Cabinet file read in memory, bounded, with entry paths checked.
//!
//! Microsoft Cabinet Format documentation: CFHEADER, CFFOLDER, CFFILE, CFDATA, the checksum
//! method (CSUMCompute) and UTF names; MSZIP data per [MS-MCI] 2 (a 2 byte signature `CK`, then
//! one deflate stream per block, history kept across blocks). docs/onenote-import.md section 4.3
//! and decisions 5 and 6 of section 9. No compression, MSZIP, and LZX ([MS-PATCH] 2.2, the LZXD
//! format, see `lzx.rs`) are read; a folder with another method (Quantum) is an error, because
//! a package whose sections cannot be unpacked has nothing to import.

use crate::cursor::{le_uint, Cur};
use crate::error::{Limit, Limits, ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::inflate::inflate_append;
use crate::lzx::Lzx;
use std::collections::HashSet;

/// CFHEADER.flags ([Cabinet Format] CFHEADER).
const FLAG_PREV_CABINET: u16 = 0x0001;
const FLAG_NEXT_CABINET: u16 = 0x0002;
const FLAG_RESERVE_PRESENT: u16 = 0x0004;
/// CFFILE.iFolder special values: the file is continued from or to another cabinet.
const IFOLD_CONTINUED_FROM_PREV: u16 = 0xFFFD;
/// CFFILE.attribs: the name is UTF-8.
const ATTR_NAME_IS_UTF: u16 = 0x80;
/// An MSZIP block holds at most 32 KiB of uncompressed data ([MS-MCI] 2).
const MSZIP_BLOCK_MAX: usize = 32 * 1024;

/// One unpacked file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CabEntry {
    /// The sanitized path with `/` separators (no leading slash, no `..`).
    pub path: String,
    pub data: Vec<u8>,
}

/// CSUMCompute of the Cabinet Format documentation, "Checksum Method".
pub fn csum_compute(data: &[u8], seed: u32) -> u32 {
    let mut csum = seed;
    let mut chunks = data.chunks_exact(4);
    for c in &mut chunks {
        csum ^= le_uint(c) as u32;
    }
    let rem = chunks.remainder();
    // The documentation's switch puts the first remaining byte highest: 3 bytes b0 b1 b2 give
    // (b0 << 16) | (b1 << 8) | b2.
    let mut ul: u32 = 0;
    for b in rem {
        ul = (ul << 8) | u32::from(*b);
    }
    csum ^ ul
}

/// Check one entry name against traversal and odd names (docs/onenote-import.md section 4.3):
/// `\` becomes `/`; absolute names, drive letters, `..` components, NUL and control characters
/// are rejected; `.` components and repeated separators are dropped.
pub fn sanitize_path(name: &str) -> Option<String> {
    let n = name.replace('\\', "/");
    if n.starts_with('/') {
        return None;
    }
    let mut chars = n.chars();
    let first = chars.next();
    if matches!(chars.next(), Some(':')) && first.is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    if n.chars().any(|c| c.is_control()) {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for p in n.split('/') {
        match p {
            "" | "." => {}
            ".." => return None,
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

struct Folder {
    start: u32,
    blocks: u16,
    method: u16,
}

struct FileRec {
    size: u32,
    offset: u32,
    folder: u16,
    name: String,
    offset_in_file: u64,
}

/// Unpack a cabinet in memory.
pub fn read_cab(data: &[u8], limits: &Limits, warnings: &mut Warnings) -> Result<Vec<CabEntry>> {
    if data.len() > limits.max_package {
        return Err(ReadError::new(
            ReadErrorKind::LimitExceeded(Limit::PackageSize),
            0,
            "package",
        ));
    }
    let mut c = Cur::new(data, 0, "CFHEADER");
    if c.take(4)? != b"MSCF" {
        return Err(ReadError::new(
            ReadErrorKind::BadMagic,
            0,
            "CFHEADER.signature",
        ));
    }
    let _reserved1 = c.u32()?;
    let cb_cabinet = c.u32()?;
    let _reserved2 = c.u32()?;
    let coff_files = c.u32()?;
    let _reserved3 = c.u32()?;
    let _version_minor = c.u8()?;
    let _version_major = c.u8()?;
    let c_folders = usize::from(c.u16()?);
    let c_files = usize::from(c.u16()?);
    let flags = c.u16()?;
    let _set_id = c.u16()?;
    let _i_cabinet = c.u16()?;
    if u64::from(cb_cabinet) != data.len() as u64 {
        warnings.push(
            WarnKind::TruncatedFile,
            8,
            format!(
                "cbCabinet is {cb_cabinet}, the input has {} bytes",
                data.len()
            ),
        );
    }
    if flags & (FLAG_PREV_CABINET | FLAG_NEXT_CABINET) != 0 {
        // A set of cabinets: a .onepkg is expected to be one cabinet (docs section 4.3).
        return Err(c.err(ReadErrorKind::Unsupported));
    }
    let (mut cb_folder, mut cb_data) = (0usize, 0usize);
    if flags & FLAG_RESERVE_PRESENT != 0 {
        let cb_header = usize::from(c.u16()?);
        cb_folder = usize::from(c.u8()?);
        cb_data = usize::from(c.u8()?);
        c.skip(cb_header)?;
    }
    if c_files > limits.max_entries {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Entries)));
    }
    let mut folders = Vec::with_capacity(c_folders);
    for _ in 0..c_folders {
        let start = c.u32()?;
        let blocks = c.u16()?;
        let method = c.u16()?;
        c.skip(cb_folder)?;
        folders.push(Folder {
            start,
            blocks,
            method,
        });
    }
    // CFFILE entries start at coffFiles.
    let mut fc = Cur::new(
        data.get(coff_files as usize..).ok_or_else(|| {
            ReadError::new(ReadErrorKind::BadReference, 0x10, "CFHEADER.coffFiles")
        })?,
        u64::from(coff_files),
        "CFFILE",
    );
    let mut files: Vec<FileRec> = Vec::with_capacity(c_files.min(1024));
    let mut declared_total: u64 = 0;
    for _ in 0..c_files {
        let at = fc.offset();
        let size = fc.u32()?;
        let offset = fc.u32()?;
        let folder = fc.u16()?;
        let _date = fc.u16()?;
        let _time = fc.u16()?;
        let attribs = fc.u16()?;
        let mut name_bytes = Vec::new();
        loop {
            let b = fc.u8()?;
            if b == 0 {
                break;
            }
            if name_bytes.len() >= 1024 {
                return Err(fc.err(ReadErrorKind::LimitExceeded(Limit::StringLength)));
            }
            name_bytes.push(b);
        }
        let name = if attribs & ATTR_NAME_IS_UTF != 0 {
            String::from_utf8_lossy(&name_bytes).into_owned()
        } else {
            // The locale code page is unknown; Latin-1 keeps ASCII names exact.
            name_bytes.iter().map(|b| char::from(*b)).collect()
        };
        declared_total = declared_total.saturating_add(u64::from(size));
        files.push(FileRec {
            size,
            offset,
            folder,
            name,
            offset_in_file: at,
        });
    }
    if declared_total > limits.max_package_total as u64 {
        return Err(ReadError::new(
            ReadErrorKind::LimitExceeded(Limit::PackageSize),
            u64::from(coff_files),
            "CFFILE",
        )
        .clamp_to(data.len()));
    }
    let mut folder_data: Vec<Option<Vec<u8>>> = Vec::with_capacity(folders.len());
    let mut total_out: usize = 0;
    for (fi, f) in folders.iter().enumerate() {
        let needed = files
            .iter()
            .any(|r| usize::from(r.folder) == fi && r.folder < IFOLD_CONTINUED_FROM_PREV);
        if !needed {
            folder_data.push(None);
            continue;
        }
        let remaining = limits.max_package_total.saturating_sub(total_out);
        let v = read_folder(data, f, cb_data, remaining, limits, warnings)?;
        total_out += v.len();
        folder_data.push(Some(v));
    }
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for r in &files {
        if r.folder >= IFOLD_CONTINUED_FROM_PREV {
            return Err(ReadError::new(
                ReadErrorKind::Unsupported,
                r.offset_in_file,
                "CFFILE.iFolder continued from another cabinet",
            ));
        }
        let Some(path) = sanitize_path(&r.name) else {
            warnings.push(
                WarnKind::UnsafePath,
                r.offset_in_file,
                format!("entry name {:?} skipped", r.name),
            );
            continue;
        };
        if !seen.insert(path.to_lowercase()) {
            warnings.push(
                WarnKind::UnsafePath,
                r.offset_in_file,
                format!("duplicate entry {path} skipped"),
            );
            continue;
        }
        if r.size as usize > limits.max_entry_size {
            warnings.push(
                WarnKind::LimitReached,
                r.offset_in_file,
                format!("entry {path} is larger than the entry cap, skipped"),
            );
            continue;
        }
        let Some(Some(fd)) = folder_data.get(usize::from(r.folder)) else {
            continue;
        };
        let start = r.offset as usize;
        let Some(bytes) = start
            .checked_add(r.size as usize)
            .and_then(|end| fd.get(start..end))
        else {
            warnings.push(
                WarnKind::TruncatedFile,
                r.offset_in_file,
                format!("entry {path} lies outside its folder, skipped"),
            );
            continue;
        };
        out.push(CabEntry {
            path,
            data: bytes.to_vec(),
        });
    }
    Ok(out)
}

/// Decompress one folder: its CFDATA blocks, in order.
fn read_folder(
    data: &[u8],
    f: &Folder,
    cb_data: usize,
    cap: usize,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<Vec<u8>> {
    let method = f.method & 0x000F;
    let window_bits = u32::from((f.method >> 8) & 0x1F);
    let mut lzx = match method {
        0 | 1 => None,
        // LZX: the window size is in bits 8 to 12 of typeCompress (Cabinet Format, CFFOLDER).
        3 => Some(Lzx::new(window_bits).map_err(|_| {
            ReadError::new(
                ReadErrorKind::BadCab,
                u64::from(f.start),
                "CFFOLDER.typeCompress window size",
            )
            .clamp_to(data.len())
        })?),
        _ => None,
    };
    if method == 2 || method > 3 {
        return Err(ReadError::new(
            ReadErrorKind::Unsupported,
            u64::from(f.start),
            "CFFOLDER.typeCompress",
        )
        .clamp_to(data.len()));
    }
    let mut c = Cur::new(
        data.get(f.start as usize..).ok_or_else(|| {
            ReadError::new(ReadErrorKind::BadReference, 0, "CFFOLDER.coffCabStart")
                .clamp_to(data.len())
        })?,
        u64::from(f.start),
        "CFDATA",
    );
    let mut out: Vec<u8> = Vec::new();
    let mut compressed_total: usize = 0;
    for _ in 0..f.blocks {
        let at = c.offset();
        let csum = c.u32()?;
        let cb = usize::from(c.u16()?);
        let cb_uncomp = usize::from(c.u16()?);
        c.skip(cb_data)?;
        let body = c.take(cb)?;
        compressed_total += cb;
        if csum != 0 {
            // The checksum covers the data, then cbData and cbUncomp (4 bytes).
            let hdr_off = at as usize + 4;
            let hdr = data.get(hdr_off..hdr_off + 4).unwrap_or(&[]);
            let want = csum_compute(hdr, csum_compute(body, 0));
            if want != csum {
                warnings.push(WarnKind::SpecMismatch, at, "CFDATA checksum does not match");
            }
        }
        let before = out.len();
        if let Some(lzx) = lzx.as_mut() {
            // LZX: one frame per block, the window kept across blocks ([MS-PATCH] 2.2).
            if before + cb_uncomp > cap {
                return Err(ReadError::new(
                    ReadErrorKind::LimitExceeded(Limit::PackageSize),
                    at,
                    "CFDATA",
                ));
            }
            lzx.decode_frame(body, cb_uncomp, &mut out)
                .map_err(|_| ReadError::new(ReadErrorKind::BadCab, at, "LZX data"))?;
        } else if method == 0 {
            if before + body.len() > cap {
                return Err(ReadError::new(
                    ReadErrorKind::LimitExceeded(Limit::PackageSize),
                    at,
                    "CFDATA",
                ));
            }
            out.extend_from_slice(body);
        } else {
            // MSZIP: the signature 'C' 'K', then a deflate stream ([MS-MCI] 2).
            if body.get(..2) != Some(b"CK") {
                return Err(ReadError::new(
                    ReadErrorKind::BadCab,
                    at + 8,
                    "MSZIP signature",
                ));
            }
            let stream = body.get(2..).unwrap_or(&[]);
            inflate_append(stream, &mut out, cap).map_err(|e| {
                let kind = if matches!(e, crate::inflate::InflateError::TooLarge) {
                    ReadErrorKind::LimitExceeded(Limit::PackageSize)
                } else {
                    ReadErrorKind::BadCab
                };
                ReadError::new(kind, at, "MSZIP data")
            })?;
            let produced = out.len() - before;
            if produced != cb_uncomp || produced > MSZIP_BLOCK_MAX {
                warnings.push(
                    WarnKind::SpecMismatch,
                    at,
                    format!("MSZIP block produced {produced} bytes, header says {cb_uncomp}"),
                );
            }
        }
    }
    if out.len() > 64 * 1024 * 1024 && out.len() / compressed_total.max(1) > limits.max_ratio {
        return Err(ReadError::new(
            ReadErrorKind::LimitExceeded(Limit::CompressionRatio),
            u64::from(f.start),
            "CFFOLDER",
        )
        .clamp_to(data.len()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_checks() {
        assert_eq!(sanitize_path("a/b.one").as_deref(), Some("a/b.one"));
        assert_eq!(sanitize_path("a\\b\\c.one").as_deref(), Some("a/b/c.one"));
        assert_eq!(sanitize_path("./a//b").as_deref(), Some("a/b"));
        for bad in [
            "/etc/passwd",
            "\\windows\\x",
            "C:\\x",
            "c:x",
            "../x",
            "a/../../x",
            "a\0b",
            "a\nb",
            "",
            "./",
            "//",
        ] {
            assert_eq!(sanitize_path(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn checksum_of_the_documentation_sample() {
        // The sample cabinet of the Cabinet Format documentation has CFDATA csum 0x30A65ABD for
        // 151 data bytes with cbData = cbUncomp = 0x0097. The data bytes are not reproduced
        // exactly in the documentation text, so check the method on a small known case: the
        // XOR of little endian words, and a remainder of 1 to 3 bytes taken big endian.
        assert_eq!(csum_compute(&[1, 0, 0, 0, 2, 0, 0, 0], 0), 3);
        assert_eq!(csum_compute(&[1, 2, 3], 0), 0x0001_0203);
        assert_eq!(csum_compute(&[], 7), 7);
    }
}
