//! File node lists, fragments, and file nodes.
//!
//! [MS-ONESTORE] 2.4 File Node List, 2.4.1 FileNodeListFragment, 2.4.2 FileNodeListHeader,
//! 2.4.3 FileNode, 2.2.4.2 FileNodeChunkReference; docs/onenote-import.md sections 3.1, 3.2,
//! and 4.2 (layers 3 and 4).

use crate::cursor::{le_uint, Cur};
use crate::error::{Limit, Limits, ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::header::{read_fcr64x32, Fcr};
use crate::txlog::TxLog;
use std::collections::HashSet;

/// uintMagic of a fragment header ([MS-ONESTORE] 2.4.2).
pub const FRAGMENT_MAGIC: u64 = 0xA456_7AB1_F5F7_F4C4;
/// Footer of a fragment ([MS-ONESTORE] 2.4.1).
pub const FRAGMENT_FOOTER: u64 = 0x8BC2_15C3_8233_BA4B;
/// Smallest valid FileNodeListID ([MS-ONESTORE] 2.4.2).
pub const MIN_LIST_ID: u32 = 0x10;

/// FileNodeIDs ([MS-ONESTORE] 2.4.3 table; docs/onenote-import.md section 3.2).
pub mod fid {
    pub const OBJECT_SPACE_MANIFEST_ROOT: u16 = 0x004;
    pub const OBJECT_SPACE_MANIFEST_LIST_REF: u16 = 0x008;
    pub const OBJECT_SPACE_MANIFEST_LIST_START: u16 = 0x00C;
    pub const REVISION_MANIFEST_LIST_REF: u16 = 0x010;
    pub const REVISION_MANIFEST_LIST_START: u16 = 0x014;
    pub const REVISION_MANIFEST_START4: u16 = 0x01B;
    pub const REVISION_MANIFEST_END: u16 = 0x01C;
    pub const REVISION_MANIFEST_START6: u16 = 0x01E;
    pub const REVISION_MANIFEST_START7: u16 = 0x01F;
    pub const GLOBAL_ID_TABLE_START: u16 = 0x021;
    pub const GLOBAL_ID_TABLE_START2: u16 = 0x022;
    pub const GLOBAL_ID_TABLE_ENTRY: u16 = 0x024;
    pub const GLOBAL_ID_TABLE_ENTRY2: u16 = 0x025;
    pub const GLOBAL_ID_TABLE_ENTRY3: u16 = 0x026;
    pub const GLOBAL_ID_TABLE_END: u16 = 0x028;
    pub const OBJECT_DECL_WITH_REF_COUNT: u16 = 0x02D;
    pub const OBJECT_DECL_WITH_REF_COUNT2: u16 = 0x02E;
    pub const OBJECT_REVISION_WITH_REF_COUNT: u16 = 0x041;
    pub const OBJECT_REVISION_WITH_REF_COUNT2: u16 = 0x042;
    pub const ROOT_OBJECT_REF2: u16 = 0x059;
    pub const ROOT_OBJECT_REF3: u16 = 0x05A;
    pub const REVISION_ROLE_DECL: u16 = 0x05C;
    pub const REVISION_ROLE_AND_CONTEXT_DECL: u16 = 0x05D;
    pub const OBJECT_DECL_FILE_DATA3: u16 = 0x072;
    pub const OBJECT_DECL_FILE_DATA3_LARGE: u16 = 0x073;
    pub const OBJECT_DATA_ENCRYPTION_KEY_V2: u16 = 0x07C;
    pub const OBJECT_INFO_DEPENDENCY_OVERRIDES: u16 = 0x084;
    pub const DATA_SIGNATURE_GROUP_DEF: u16 = 0x08C;
    pub const FILE_DATA_STORE_LIST_REF: u16 = 0x090;
    pub const FILE_DATA_STORE_OBJECT_REF: u16 = 0x094;
    pub const OBJECT_DECL2_REF_COUNT: u16 = 0x0A4;
    pub const OBJECT_DECL2_LARGE_REF_COUNT: u16 = 0x0A5;
    pub const OBJECT_GROUP_LIST_REF: u16 = 0x0B0;
    pub const OBJECT_GROUP_START: u16 = 0x0B4;
    pub const OBJECT_GROUP_END: u16 = 0x0B8;
    pub const HASHED_CHUNK_DESCRIPTOR2: u16 = 0x0C2;
    pub const READ_ONLY_OBJECT_DECL2: u16 = 0x0C4;
    pub const READ_ONLY_OBJECT_DECL2_LARGE: u16 = 0x0C5;
    pub const CHUNK_TERMINATOR: u16 = 0x0FF;

    /// Every id of the table, for the unknown-id check.
    pub fn is_known(id: u16) -> bool {
        matches!(
            id,
            0x004
                | 0x008
                | 0x00C
                | 0x010
                | 0x014
                | 0x01B
                | 0x01C
                | 0x01E
                | 0x01F
                | 0x021
                | 0x022
                | 0x024
                | 0x025
                | 0x026
                | 0x028
                | 0x02D
                | 0x02E
                | 0x041
                | 0x042
                | 0x059
                | 0x05A
                | 0x05C
                | 0x05D
                | 0x072
                | 0x073
                | 0x07C
                | 0x084
                | 0x08C
                | 0x090
                | 0x094
                | 0x0A4
                | 0x0A5
                | 0x0B0
                | 0x0B4
                | 0x0B8
                | 0x0C2
                | 0x0C4
                | 0x0C5
                | 0x0FF
        )
    }
}

/// One decoded FileNode ([MS-ONESTORE] 2.4.3).
#[derive(Debug, Clone)]
pub struct FileNode<'a> {
    /// FileNodeID (10 bits).
    pub id: u16,
    /// Absolute offset of the node header in the input.
    pub offset: u64,
    /// BaseType: 0 no reference, 1 reference to data, 2 reference to a file node list.
    pub base_type: u8,
    /// The decoded FileNodeChunkReference when `base_type` is 1 or 2.
    pub reference: Option<Fcr>,
    /// The fnd bytes after the reference (or all of fnd when there is no reference).
    pub data: &'a [u8],
    /// Absolute offset of `data` in the input.
    pub data_offset: u64,
}

impl<'a> FileNode<'a> {
    pub fn cursor(&self, context: &'static str) -> Cur<'a> {
        Cur::new(self.data, self.data_offset, context)
    }
}

/// Decode a FileNodeChunkReference with the node's StpFormat and CbFormat
/// ([MS-ONESTORE] 2.2.4.2, 2.4.3): stp is 8, 4, 2 (times 8), or 4 (times 8) bytes; cb is 4, 8,
/// 1 (times 8), or 2 (times 8) bytes.
fn read_node_ref(c: &mut Cur<'_>, stp_format: u32, cb_format: u32) -> Result<Fcr> {
    let stp = match stp_format {
        0 => c.u64()?,
        1 => u64::from(c.u32()?),
        2 => u64::from(c.u16()?).saturating_mul(8),
        _ => u64::from(c.u32()?).saturating_mul(8),
    };
    let cb = match cb_format {
        0 => u64::from(c.u32()?),
        1 => c.u64()?,
        2 => u64::from(c.u8()?).saturating_mul(8),
        _ => u64::from(c.u16()?).saturating_mul(8),
    };
    Ok(Fcr { stp, cb })
}

/// Parse one FileNode starting at the cursor. `end` is the offset (relative to the cursor's
/// data) past which the node must not extend.
fn read_node<'a>(c: &mut Cur<'a>, file: &'a [u8]) -> Result<FileNode<'a>> {
    let start = c.offset();
    let header = c.u32()?;
    let id = (header & 0x3FF) as u16;
    let size = ((header >> 10) & 0x1FFF) as usize;
    let stp_format = (header >> 23) & 0x3;
    let cb_format = (header >> 25) & 0x3;
    let base_type = ((header >> 27) & 0xF) as u8;
    if size < 4 {
        return Err(ReadError::new(
            ReadErrorKind::BadReference,
            start,
            "FileNode.Size",
        ));
    }
    let fnd_len = size - 4;
    let fnd_bytes = c.take(fnd_len)?;
    let data_offset = start.saturating_add(4);
    let _ = file;
    if base_type == 0 || base_type > 2 || id == fid::CHUNK_TERMINATOR {
        return Ok(FileNode {
            id,
            offset: start,
            base_type,
            reference: None,
            data: fnd_bytes,
            data_offset,
        });
    }
    let mut rc = Cur::new(fnd_bytes, data_offset, "FileNodeChunkReference");
    let reference = read_node_ref(&mut rc, stp_format, cb_format)?;
    let consumed = rc.position();
    let data = fnd_bytes.get(consumed..).unwrap_or(&[]);
    Ok(FileNode {
        id,
        offset: start,
        base_type,
        reference: Some(reference),
        data,
        data_offset: data_offset.saturating_add(consumed as u64),
    })
}

/// Read a whole file node list starting at `first`, following fragments.
///
/// `list_id_hint` is only used for the committed node count: the transaction log gives the
/// number of valid nodes per list ID, and the list ends there ([MS-ONESTORE] 2.4.1, 2.3.3).
/// Terminator nodes are not returned and do not count.
pub fn read_list<'a>(
    file: &'a [u8],
    first: Fcr,
    log: &TxLog,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<Vec<FileNode<'a>>> {
    let mut out: Vec<FileNode<'a>> = Vec::new();
    let mut visited: HashSet<u64> = HashSet::new();
    let mut frag = first;
    let mut sequence: u32 = 0;
    let mut list_id: Option<u32> = None;
    let mut committed: Option<usize> = None;
    let mut fragments = 0usize;
    loop {
        fragments += 1;
        if fragments > limits.max_fragments_per_list {
            return Err(ReadError::new(
                ReadErrorKind::LimitExceeded(Limit::Fragments),
                frag.stp,
                "FileNodeListFragment",
            )
            .clamp_to(file.len()));
        }
        if !visited.insert(frag.stp) {
            return Err(
                ReadError::new(ReadErrorKind::Cycle, frag.stp, "FileNodeListFragment")
                    .clamp_to(file.len()),
            );
        }
        let bytes = frag
            .slice(file)
            .ok_or_else(|| frag.bad("FileNodeListFragment").clamp_to(file.len()))?;
        // header (16) + nextFragment (12) + footer (8)
        if bytes.len() < 36 {
            return Err(
                ReadError::new(ReadErrorKind::Eof, frag.stp, "FileNodeListFragment")
                    .clamp_to(file.len()),
            );
        }
        let mut hc = Cur::new(bytes, frag.stp, "FileNodeListHeader");
        let magic = hc.u64()?;
        if magic != FRAGMENT_MAGIC {
            return Err(ReadError::new(
                ReadErrorKind::BadMagic,
                frag.stp,
                "FileNodeListHeader.uintMagic",
            ));
        }
        let this_id = hc.u32()?;
        let seq = hc.u32()?;
        if this_id < MIN_LIST_ID {
            warnings.push(
                WarnKind::SpecMismatch,
                frag.stp + 8,
                format!("FileNodeListID {this_id:#x} is below 0x10"),
            );
        }
        match list_id {
            None => {
                list_id = Some(this_id);
                committed = log.count_for(this_id);
            }
            Some(prev) if prev != this_id => {
                warnings.push(
                    WarnKind::SpecMismatch,
                    frag.stp + 8,
                    "FileNodeListID changed between fragments",
                );
            }
            _ => {}
        }
        if seq != sequence {
            warnings.push(
                WarnKind::SpecMismatch,
                frag.stp + 12,
                format!("nFragmentSequence is {seq}, expected {sequence}"),
            );
        }
        sequence = sequence.wrapping_add(1);
        let body_len = bytes.len() - 36;
        let body = bytes.get(16..16 + body_len).unwrap_or(&[]);
        let tail_off = bytes.len() - 20;
        let mut tc = Cur::new(
            bytes.get(tail_off..).unwrap_or(&[]),
            frag.stp + tail_off as u64,
            "FileNodeListFragment.nextFragment",
        );
        let next = read_fcr64x32(&mut tc)?;
        let footer = tc.u64()?;
        if footer != FRAGMENT_FOOTER {
            warnings.push(
                WarnKind::SpecMismatch,
                frag.stp + bytes.len() as u64 - 8,
                "fragment footer is not 0x8BC215C38233BA4B",
            );
        }
        let mut c = Cur::new(body, frag.stp + 16, "FileNode");
        let mut done = false;
        let mut hit_terminator = false;
        while c.remaining() >= 4 {
            if let Some(n) = committed {
                if out.len() >= n {
                    done = true;
                    break;
                }
            }
            if c.peek(4).map(|b| le_uint(b) == 0).unwrap_or(false) {
                // Zero padding: not a node.
                break;
            }
            let node = match read_node(&mut c, file) {
                Ok(n) => n,
                Err(e) => {
                    warnings.push(
                        WarnKind::TruncatedFile,
                        e.offset,
                        format!("file node list cut short: {e}"),
                    );
                    done = true;
                    break;
                }
            };
            if node.id == fid::CHUNK_TERMINATOR {
                hit_terminator = true;
                break;
            }
            if !fid::is_known(node.id) {
                warnings.push(
                    WarnKind::UnknownFileNode,
                    node.offset,
                    format!("FileNodeID {:#x}", node.id),
                );
            }
            out.push(node);
            if out.len() > limits.max_nodes_per_space {
                return Err(ReadError::new(
                    ReadErrorKind::LimitExceeded(Limit::FileNodes),
                    c.offset(),
                    "FileNode",
                )
                .clamp_to(file.len()));
            }
        }
        if let Some(n) = committed {
            if out.len() >= n {
                done = true;
            }
        }
        let _ = hit_terminator;
        if done || next.is_nil() || next.is_zero() {
            break;
        }
        frag = next;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_ref_formats() {
        // StpFormat 2 (2 bytes, times 8), CbFormat 2 (1 byte, times 8): the example of
        // [MS-ONESTORE] 3.2 reads stp 0x0180 as 0xC00 and cb 0x24 as 288.
        let d = [0x80u8, 0x01, 0x24];
        let mut c = Cur::new(&d, 0, "t");
        let f = read_node_ref(&mut c, 2, 2).unwrap();
        assert_eq!(f.stp, 0xC00);
        assert_eq!(f.cb, 0x120);
    }

    #[test]
    fn header_bits_of_the_spec_example() {
        // [MS-ONESTORE] 3.2: ObjectSpaceManifestListReferenceFND, FileNodeID 0x008, node size
        // 0x1B (27 = 4 header + 3 reference + 20 ExtendedGUID), StpFormat 2, CbFormat 2,
        // BaseType 2, Reserved 1.
        let header: u32 = 0x008 | (0x1B << 10) | (2 << 23) | (2 << 25) | (2 << 27) | (1 << 31);
        let mut data = header.to_le_bytes().to_vec();
        data.extend_from_slice(&[0x80, 0x01, 0x24]);
        data.extend_from_slice(&[0u8; 20]);
        let mut c = Cur::new(&data, 0x410, "t");
        let n = read_node(&mut c, &data).unwrap();
        assert_eq!(n.id, 0x008);
        assert_eq!(n.base_type, 2);
        assert_eq!(
            n.reference,
            Some(Fcr {
                stp: 0xC00,
                cb: 0x120
            })
        );
        assert_eq!(n.data.len(), 20);
        assert_eq!(n.offset, 0x410);
        assert_eq!(n.data_offset, 0x410 + 7);
    }

    #[test]
    fn tiny_node_size_is_an_error() {
        let header: u32 = 0x008 | (2 << 10);
        let data = header.to_le_bytes();
        let mut c = Cur::new(&data, 0, "t");
        assert!(read_node(&mut c, &data).is_err());
    }
}
