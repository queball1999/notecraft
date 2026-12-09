//! The revision store Header, file chunk references, and file type sniffing.
//!
//! [MS-ONESTORE] 2.3.1 Header, 2.2.4 File Chunk Reference (and 2.2.4.1 to 2.2.4.4), 2.8.1
//! Packaging Structure; docs/onenote-import.md sections 2.2, 2.3, and 2.5.

use crate::cursor::{sub, Cur};
use crate::error::{ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::guid::Guid;

/// Size of the Header: it is the first 1024 bytes of the file ([MS-ONESTORE] 2.3.1 and 1.3.1).
pub const HEADER_SIZE: usize = 1024;

/// guidFileType of a `.one` section ([MS-ONESTORE] 2.3.1).
pub const GUID_FILE_TYPE_ONE: Guid = Guid::from_fields(
    0x7B5C52E4,
    0xD88C,
    0x4DA7,
    [0xAE, 0xB1, 0x53, 0x78, 0xD0, 0x29, 0x96, 0xD3],
);
/// guidFileType of a `.onetoc2` table of contents ([MS-ONESTORE] 2.3.1).
pub const GUID_FILE_TYPE_ONETOC2: Guid = Guid::from_fields(
    0x43FF2FA1,
    0xEFD9,
    0x4C76,
    [0x9E, 0xE2, 0x10, 0xEA, 0x57, 0x22, 0x76, 0x5F],
);
/// guidFileFormat of a revision store file ([MS-ONESTORE] 2.3.1).
pub const GUID_FILE_FORMAT: Guid = Guid::from_fields(
    0x109ADD3F,
    0x911B,
    0x49F5,
    [0xA5, 0xD0, 0x17, 0x91, 0xED, 0xC8, 0xAE, 0xD8],
);
/// guidFileFormat of the packaged layout ([MS-ONESTORE] 2.8.1).
pub const GUID_FILE_FORMAT_PACKAGED: Guid = Guid::from_fields(
    0x638DE92F,
    0xA6D4,
    0x4BC1,
    [0x9A, 0x36, 0xB3, 0xFC, 0x25, 0x11, 0xA5, 0xB7],
);
/// Storage manifest schema GUID and guidCellSchemaId of a `.one` ([MS-ONESTORE] 2.7.1, 2.8.1).
pub const GUID_SCHEMA_ONE: Guid = Guid::from_fields(
    0x1F937CB4,
    0xB26F,
    0x445F,
    [0xB9, 0xF8, 0x17, 0xE2, 0x01, 0x60, 0xE4, 0x61],
);
/// The same for a `.onetoc2`.
pub const GUID_SCHEMA_ONETOC2: Guid = Guid::from_fields(
    0xE4DBFD38,
    0xE5C7,
    0x408B,
    [0xA8, 0xA1, 0x0E, 0x7B, 0x42, 0x1E, 0x1F, 0x5F],
);

/// `ffv` value for a `.one` ([MS-ONESTORE] 2.3.1) and the limit of 1.6.
pub const FFV_ONE: u32 = 0x0000_002A;
/// `ffv` value for a `.onetoc2` ([MS-ONESTORE] 2.3.1).
pub const FFV_ONETOC2: u32 = 0x0000_001B;

const HINT_OLD: &str =
    "this may be a file from an older OneNote version or another kind of file; open it in OneNote and save it in the current format";

/// What the first bytes of an input look like (docs/onenote-import.md section 2.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// A `.one` section, desktop layout.
    Section,
    /// A `.onetoc2` table of contents, desktop layout.
    TableOfContents,
    /// A `.one` section in the packaged layout ([MS-ONESTORE] 2.8).
    PackagedSection,
    /// A `.onetoc2` in the packaged layout.
    PackagedTableOfContents,
    /// A Cabinet file (`.onepkg`).
    Cab,
    Unknown,
}

/// A file chunk reference ([MS-ONESTORE] 2.2.4): offset and size of a block in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fcr {
    pub stp: u64,
    pub cb: u64,
}

impl Fcr {
    /// fcrNil: all bits of stp set, cb zero ([MS-ONESTORE] 2.2.4). For the 32-bit form, stp is
    /// 0xFFFFFFFF.
    pub fn is_nil(&self) -> bool {
        (self.stp == u64::MAX || self.stp == u64::from(u32::MAX)) && self.cb == 0
    }

    pub fn is_zero(&self) -> bool {
        self.stp == 0 && self.cb == 0
    }

    /// The referenced bytes, or `None` when the range is not inside `data`.
    pub fn slice<'a>(&self, data: &'a [u8]) -> Option<&'a [u8]> {
        sub(data, self.stp, self.cb)
    }

    pub fn bad(&self, context: &'static str) -> ReadError {
        ReadError::new(ReadErrorKind::BadReference, self.stp, context)
    }
}

/// FileChunkReference64x32: stp 8 bytes, cb 4 bytes ([MS-ONESTORE] 2.2.4.4).
pub fn read_fcr64x32(c: &mut Cur<'_>) -> Result<Fcr> {
    let stp = c.u64()?;
    let cb = c.u32()?;
    Ok(Fcr {
        stp,
        cb: u64::from(cb),
    })
}

/// FileChunkReference32: stp 4 bytes, cb 4 bytes ([MS-ONESTORE] 2.2.4.1).
pub fn read_fcr32(c: &mut Cur<'_>) -> Result<Fcr> {
    let stp = c.u32()?;
    let cb = c.u32()?;
    Ok(Fcr {
        stp: u64::from(stp),
        cb: u64::from(cb),
    })
}

/// The parts of the Header the reader uses ([MS-ONESTORE] 2.3.1).
#[derive(Debug, Clone)]
pub struct Header {
    pub file_type: Guid,
    pub is_toc: bool,
    pub guid_file: Guid,
    pub guid_ancestor: Guid,
    pub crc_name: u32,
    pub ffv_last: u32,
    pub ffv_may_read: u32,
    pub transactions_in_log: u32,
    pub fcr_hashed_chunk_list: Fcr,
    pub fcr_transaction_log: Fcr,
    pub fcr_file_node_list_root: Fcr,
    pub fcr_free_chunk_list: Fcr,
    pub expected_file_length: u64,
}

/// Parse and check the Header (docs/onenote-import.md section 2.2). Mismatches in fields the
/// specification says to ignore, and the `NewerWriter` case, are warnings.
pub fn parse_header(data: &[u8], warnings: &mut Warnings) -> Result<Header> {
    if data.len() < 64 {
        return Err(
            ReadError::new(ReadErrorKind::NotARevisionStore, 0, "Header")
                .with_hint(HINT_OLD)
                .clamp_to(data.len()),
        );
    }
    let mut c = Cur::new(data, 0, "Header");
    let file_type = c.guid()?;
    let guid_file = c.guid()?;
    let _legacy_version = c.guid()?; // guidLegacyFileVersion: MUST be zero, ignored (2.3.1)
    let format_off = c.offset();
    let format = c.guid()?;
    if format != GUID_FILE_FORMAT {
        return Err(
            ReadError::new(ReadErrorKind::NotARevisionStore, format_off, "Header")
                .with_hint(HINT_OLD)
                .clamp_to(data.len()),
        );
    }
    let is_toc = if file_type == GUID_FILE_TYPE_ONE {
        false
    } else if file_type == GUID_FILE_TYPE_ONETOC2 {
        true
    } else {
        return Err(ReadError::new(ReadErrorKind::UnknownFileType, 0, "Header"));
    };
    if data.len() < HEADER_SIZE {
        return Err(ReadError::new(
            ReadErrorKind::Eof,
            data.len() as u64,
            "Header",
        ));
    }
    let ffv_last = c.u32()?;
    let ffv_oldest_written = c.u32()?;
    let ffv_newest_written = c.u32()?;
    let ffv_may_read = c.u32()?;
    let expect = if is_toc { FFV_ONETOC2 } else { FFV_ONE };
    // 1.6: a file whose ffvOldestCodeThatMayReadThisFile is greater than 0x2A is to be ignored.
    // The specification states the rule for 0x2A; the per-kind value is our reading (section 2.2).
    if ffv_may_read > expect {
        return Err(ReadError::new(
            ReadErrorKind::UnsupportedVersion,
            0x4C,
            "Header.ffvOldestCodeThatMayReadThisFile",
        ));
    }
    if ffv_last != expect || ffv_oldest_written != expect || ffv_newest_written != expect {
        warnings.push(
            WarnKind::NewerWriter,
            0x40,
            format!(
                "writer versions {ffv_last:#x}, {ffv_oldest_written:#x}, {ffv_newest_written:#x}; expected {expect:#x}"
            ),
        );
    }
    let fcr_legacy_free = read_fcr32(&mut c)?; // fcrLegacyFreeChunkList: fcrZero
    let fcr_legacy_log = read_fcr32(&mut c)?; // fcrLegacyTransactionLog: fcrNil
    let transactions_in_log = c.u32()?;
    let _cb_legacy_len = c.u32()?; // MUST be zero, ignored
    c.skip(8)?; // rgbPlaceholder
    let fcr_legacy_root = read_fcr32(&mut c)?; // fcrLegacyFileNodeListRoot: fcrNil
    if !fcr_legacy_free.is_zero() || !fcr_legacy_log.is_nil() || !fcr_legacy_root.is_nil() {
        warnings.push(
            WarnKind::SpecMismatch,
            0x50,
            "legacy chunk references differ from the specification",
        );
    }
    c.skip(4)?; // cbLegacyFreeSpaceInFreeChunkList
    c.skip(4)?; // fNeedsDefrag, fRepairedFile, fNeedsGarbageCollect, fHasNoEmbeddedFileObjects
    let guid_ancestor = c.guid()?;
    let crc_name = c.u32()?;
    let fcr_hashed_chunk_list = read_fcr64x32(&mut c)?;
    let fcr_transaction_log = read_fcr64x32(&mut c)?;
    let fcr_file_node_list_root = read_fcr64x32(&mut c)?;
    let fcr_free_chunk_list = read_fcr64x32(&mut c)?;
    let expected_file_length = c.u64()?;
    if transactions_in_log == 0 {
        return Err(ReadError::new(
            ReadErrorKind::BadReference,
            0x60,
            "Header.cTransactionsInLog",
        ));
    }
    for (name, fcr, off) in [
        ("Header.fcrTransactionLog", fcr_transaction_log, 0xA0u64),
        ("Header.fcrFileNodeListRoot", fcr_file_node_list_root, 0xAC),
    ] {
        if fcr.is_zero() || fcr.is_nil() {
            return Err(ReadError::new(ReadErrorKind::BadReference, off, name));
        }
    }
    if expected_file_length < data.len() as u64 {
        // The length is not used to limit the reading: every reference is checked against the
        // real input, and the transaction log says which nodes are committed. OneNote leaves
        // the file longer than the length its header records: with zeros only after it (space
        // OneNote reserved, observed on a file OneNote had closed, docs/onenote-write.md
        // section 30) there is nothing to say; with data after it, the note says so without
        // guessing why (section 27).
        let tail = data
            .get(expected_file_length as usize..)
            .unwrap_or_default();
        if tail.iter().any(|b| *b != 0) {
            warnings.push(
                WarnKind::Other,
                0xC4,
                format!(
                    "cbExpectedFileLength is {expected_file_length}, the input has {} bytes: the header does not count the last {} bytes; what the transaction log commits there is read",
                    data.len(),
                    tail.len()
                ),
            );
        }
    } else if expected_file_length != data.len() as u64 {
        warnings.push(
            WarnKind::TruncatedFile,
            0xC4,
            format!(
                "cbExpectedFileLength is {expected_file_length}, the input has {} bytes",
                data.len()
            ),
        );
    }
    Ok(Header {
        file_type,
        is_toc,
        guid_file,
        guid_ancestor,
        crc_name,
        ffv_last,
        ffv_may_read,
        transactions_in_log,
        fcr_hashed_chunk_list,
        fcr_transaction_log,
        fcr_file_node_list_root,
        fcr_free_chunk_list,
        expected_file_length,
    })
}

/// Decide what `data` is from its first bytes (docs/onenote-import.md section 2.5). Never fails:
/// anything unrecognized is `Unknown`.
pub fn sniff(data: &[u8]) -> FileKind {
    if data.get(..4) == Some(b"MSCF") {
        return FileKind::Cab;
    }
    let guid_at = |off: usize| -> Option<Guid> {
        let b = data.get(off..off + 16)?;
        let mut a = [0u8; 16];
        a.copy_from_slice(b);
        Some(Guid(a))
    };
    let Some(format) = guid_at(48) else {
        return FileKind::Unknown;
    };
    if format == GUID_FILE_FORMAT {
        return match guid_at(0) {
            Some(t) if t == GUID_FILE_TYPE_ONE => FileKind::Section,
            Some(t) if t == GUID_FILE_TYPE_ONETOC2 => FileKind::TableOfContents,
            _ => FileKind::Unknown,
        };
    }
    if format == GUID_FILE_FORMAT_PACKAGED {
        return match packaged_schema(data) {
            Some(s) if s == GUID_SCHEMA_ONE => FileKind::PackagedSection,
            Some(s) if s == GUID_SCHEMA_ONETOC2 => FileKind::PackagedTableOfContents,
            _ => FileKind::Unknown,
        };
    }
    FileKind::Unknown
}

/// The guidCellSchemaId of a packaging structure ([MS-ONESTORE] 2.8.1): after the 64 byte GUID
/// block, 4 reserved bytes, the 4 byte Packaging Start, and the variable Storage Index
/// Extended GUID.
pub fn packaged_schema(data: &[u8]) -> Option<Guid> {
    let mut c = Cur::new(data, 0, "Packaging");
    c.skip(64 + 4 + 4).ok()?;
    crate::fsshttpb::read_exguid(&mut c).ok()?;
    c.guid().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_spec_text() {
        assert_eq!(
            GUID_FILE_TYPE_ONE.to_string(),
            "{7B5C52E4-D88C-4DA7-AEB1-5378D02996D3}"
        );
        assert_eq!(
            GUID_FILE_TYPE_ONETOC2.to_string(),
            "{43FF2FA1-EFD9-4C76-9EE2-10EA5722765F}"
        );
        assert_eq!(
            GUID_FILE_FORMAT.to_string(),
            "{109ADD3F-911B-49F5-A5D0-1791EDC8AED8}"
        );
        assert_eq!(
            GUID_FILE_FORMAT_PACKAGED.to_string(),
            "{638DE92F-A6D4-4BC1-9A36-B3FC2511A5B7}"
        );
        assert_eq!(
            GUID_SCHEMA_ONE.to_string(),
            "{1F937CB4-B26F-445F-B9F8-17E20160E461}"
        );
        assert_eq!(
            GUID_SCHEMA_ONETOC2.to_string(),
            "{E4DBFD38-E5C7-408B-A8A1-0E7B421E1F5F}"
        );
    }

    #[test]
    fn short_and_foreign_input_is_not_a_store() {
        let mut w = Warnings::new(10);
        let e = parse_header(&[0u8; 10], &mut w).unwrap_err();
        assert_eq!(e.kind, ReadErrorKind::NotARevisionStore);
        assert!(e.hint.is_some());
        assert_eq!(sniff(&[0u8; 100]), FileKind::Unknown);
        assert_eq!(sniff(b"MSCF"), FileKind::Cab);
        assert_eq!(sniff(&[]), FileKind::Unknown);
    }

    #[test]
    fn nil_and_zero_references() {
        let nil = Fcr {
            stp: u64::MAX,
            cb: 0,
        };
        assert!(nil.is_nil());
        assert!(Fcr::default().is_zero());
        assert!(Fcr { stp: 0, cb: 1 }.slice(&[1, 2]).is_some());
        assert!(Fcr { stp: 1, cb: 5 }.slice(&[1, 2]).is_none());
    }
}
