//! The packaged layout: FSSHTTPB data elements inside a packaging structure.
//!
//! [MS-ONESTORE] 2.8 and 2.8.1 Packaging Structure, 2.7.1 to 2.7.8 (storage manifest, cells,
//! revisions, object groups, objects, the mapping table), 3.5 Reading a File Encoded Using the
//! File Synchronization via SOAP Over HTTP Protocol; [MS-FSSHTTPB] 2.2.1.1 Compact Unsigned
//! 64-bit Integer, 2.2.1.5 Stream Object Header, 2.2.1.7 Extended GUID, 2.2.1.9 Serial Number,
//! 2.2.1.10 Cell ID, 2.2.1.12 Data Element Package and 2.2.1.12.1 to 2.2.1.12.8 (the data
//! elements). docs/onenote-import.md sections 2.3 and 4.2.
//!
//! Waits for the corpus: the specifications give no byte level example of this layout, so the
//! tests build one from the structure definitions and the real files decide the open points
//! listed in the design doc (packaging header type, mapping of object space references).

use crate::cursor::{le_uint, Cur};
use crate::error::{Limit, Limits, ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::guid::{ExGuid, Guid};
use crate::header::{
    GUID_FILE_FORMAT_PACKAGED, GUID_FILE_TYPE_ONE, GUID_SCHEMA_ONE, GUID_SCHEMA_ONETOC2,
};
use crate::store::{
    Blob, DeclBody, MappedRefs, ObjDecl, ObjectSpace, RefMap, Revision, Store, StoreKind,
    JCID_IS_FILE_DATA, ROLE_ACTIVE,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The packaging structure ends with a 16-bit stream object header end of type 0x7A
/// ([MS-ONESTORE] 2.8.1).
pub const PACKAGING_END: u16 = 0x01EB;
/// Stream object type of the packaging start and end ([MS-ONESTORE] 2.8.1).
pub const PACKAGING_TYPE: u32 = 0x7A;

/// Root Extended GUID of the revision manifest roots ([MS-ONESTORE] 2.7.4); n is the root role.
pub const GUID_ROOT_ROLES: Guid = Guid::from_fields(
    0x4A3717F8,
    0x1C14,
    0x49E7,
    [0x95, 0x26, 0x81, 0xD9, 0x42, 0xDE, 0x17, 0x41],
);
/// The default context as transmitted ([MS-ONESTORE] 2.7.3).
pub const GUID_DEFAULT_CONTEXT: Guid = Guid::from_fields(
    0x84DEFAB9,
    0xAAA3,
    0x4A0D,
    [0xA3, 0xA8, 0x52, 0x0C, 0x77, 0xAC, 0x70, 0x73],
);
/// The object space of the header cell ([MS-ONESTORE] 2.7.1, Cell ID EXGUID2).
pub const GUID_HEADER_CELL_SPACE: Guid = Guid::from_fields(
    0x111E4CF3,
    0x7FEF,
    0x4087,
    [0xAF, 0x6A, 0xB9, 0x54, 0x4A, 0xCD, 0x33, 0x4D],
);

/// Data element types ([MS-FSSHTTPB] 2.2.1.12.1).
const DE_STORAGE_INDEX: u64 = 0x01;
const DE_STORAGE_MANIFEST: u64 = 0x02;
const DE_CELL_MANIFEST: u64 = 0x03;
const DE_REVISION_MANIFEST: u64 = 0x04;
const DE_OBJECT_GROUP: u64 = 0x05;
const DE_FRAGMENT: u64 = 0x06;
const DE_OBJECT_BLOB: u64 = 0x0A;

/// Stream object types ([MS-FSSHTTPB] 2.2.1.5.1 table).
mod st {
    pub const DATA_ELEMENT: u32 = 0x01;
    pub const OBJECT_DATA_BLOB: u32 = 0x02;
    pub const OBJECT_EXCLUDED_DATA: u32 = 0x03;
    pub const OBJECT_BLOB_DECL: u32 = 0x05;
    pub const DATA_ELEMENT_HASH: u32 = 0x06;
    pub const STORAGE_ROOT_DECLARE: u32 = 0x07;
    pub const REVISION_ROOT_DECLARE: u32 = 0x0A;
    pub const CELL_CURRENT_REVISION: u32 = 0x0B;
    pub const STORAGE_SCHEMA_GUID: u32 = 0x0C;
    pub const INDEX_REVISION_MAPPING: u32 = 0x0D;
    pub const INDEX_CELL_MAPPING: u32 = 0x0E;
    pub const INDEX_MANIFEST_MAPPING: u32 = 0x11;
    pub const DATA_ELEMENT_PACKAGE: u32 = 0x15;
    pub const OBJECT_DATA: u32 = 0x16;
    pub const OBJECT_DECLARE: u32 = 0x18;
    pub const REVISION_GROUP_REF: u32 = 0x19;
    pub const REVISION_MANIFEST: u32 = 0x1A;
    pub const OBJECT_BLOB_REF: u32 = 0x1C;
    pub const GROUP_DECLARATIONS: u32 = 0x1D;
    pub const GROUP_DATA: u32 = 0x1E;
    pub const METADATA_DECLARATIONS: u32 = 0x79;
}

/// A decoded Stream Object Header ([MS-FSSHTTPB] 2.2.1.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Header {
    /// 16-bit or 32-bit start: compound flag, type, length of the data that follows.
    Start {
        compound: bool,
        ty: u32,
        len: u64,
        wide: bool,
    },
    /// 8-bit or 16-bit end of a compound object.
    End { ty: u32 },
}

/// Compact Unsigned 64-bit Integer ([MS-FSSHTTPB] 2.2.1.1): the number of trailing zero bits of
/// the first byte selects the width.
pub fn read_compact_uint(c: &mut Cur<'_>) -> Result<u64> {
    let first = c.u8()?;
    if first == 0 {
        return Ok(0);
    }
    if first & 0x01 != 0 {
        return Ok(u64::from(first >> 1));
    }
    if first == 0x80 {
        return c.u64();
    }
    // 2 to 7 bytes: the type is a single set bit at position (width - 1).
    let tz = first.trailing_zeros() as usize; // 1..=6
    let width = tz + 1;
    let mut raw = u64::from(first);
    for i in 1..width {
        raw |= u64::from(c.u8()?) << (8 * i);
    }
    Ok(raw >> width)
}

/// Extended GUID ([MS-FSSHTTPB] 2.2.1.7), in its variable width encoding.
pub fn read_exguid(c: &mut Cur<'_>) -> Result<ExGuid> {
    let first = c.u8()?;
    if first == 0 {
        return Ok(ExGuid::NULL);
    }
    let n = if first & 0x07 == 0x04 {
        // 5 bit value in the top bits of the first byte.
        u32::from(first >> 3)
    } else if first & 0x3F == 0x20 {
        // 10 bit value: 6 type bits then 10 value bits across two bytes.
        let b = c.u8()?;
        (u32::from(first >> 6) | (u32::from(b) << 2)) & 0x3FF
    } else if first & 0x7F == 0x40 {
        // 17 bit value across three bytes.
        let b1 = c.u8()?;
        let b2 = c.u8()?;
        (u32::from(first >> 7) | (u32::from(b1) << 1) | (u32::from(b2) << 9)) & 0x1_FFFF
    } else if first == 0x80 {
        c.u32()?
    } else {
        return Err(c.err(ReadErrorKind::BadProperty));
    };
    let guid = c.guid()?;
    Ok(ExGuid { guid, n })
}

/// Serial Number ([MS-FSSHTTPB] 2.2.1.9): null (one zero byte) or 0x80, a GUID, and 8 bytes.
pub fn read_serial(c: &mut Cur<'_>) -> Result<()> {
    let first = c.u8()?;
    if first == 0 {
        return Ok(());
    }
    if first != 0x80 {
        return Err(c.err(ReadErrorKind::BadProperty));
    }
    c.skip(16 + 8)
}

/// Read one Stream Object Header ([MS-FSSHTTPB] 2.2.1.5.1 to 2.2.1.5.4). The two low bits of the
/// first byte are the header type: 0 16-bit start, 1 8-bit end, 2 32-bit start, 3 16-bit end.
pub fn read_header(c: &mut Cur<'_>) -> Result<Header> {
    let first = *c.peek(1)?.first().unwrap_or(&0);
    match first & 0x03 {
        0 => {
            let v = c.u16()?;
            Ok(Header::Start {
                compound: v & 0x04 != 0,
                ty: u32::from((v >> 3) & 0x3F),
                len: u64::from(v >> 9),
                wide: false,
            })
        }
        1 => {
            let v = c.u8()?;
            Ok(Header::End {
                ty: u32::from(v >> 2),
            })
        }
        2 => {
            let v = c.u32()?;
            let mut len = u64::from(v >> 17);
            if len == 0x7FFF {
                len = read_compact_uint(c)?;
            }
            Ok(Header::Start {
                compound: v & 0x04 != 0,
                ty: (v >> 3) & 0x3FFF,
                len,
                wide: true,
            })
        }
        _ => {
            let v = c.u16()?;
            Ok(Header::End {
                ty: u32::from(v >> 2),
            })
        }
    }
}

/// A Cell ID: two extended GUIDs ([MS-FSSHTTPB] 2.2.1.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellId(pub ExGuid, pub ExGuid);

fn read_cell_id(c: &mut Cur<'_>) -> Result<CellId> {
    let a = read_exguid(c)?;
    let b = read_exguid(c)?;
    Ok(CellId(a, b))
}

fn read_exguid_array(c: &mut Cur<'_>, limits: &Limits) -> Result<Vec<ExGuid>> {
    let n = read_compact_uint(c)? as usize;
    if n > limits.max_array_len {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::ArrayLength)));
    }
    let mut v = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        v.push(read_exguid(c)?);
    }
    Ok(v)
}

fn read_cell_id_array(c: &mut Cur<'_>, limits: &Limits) -> Result<Vec<CellId>> {
    let n = read_compact_uint(c)? as usize;
    if n > limits.max_array_len {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::ArrayLength)));
    }
    let mut v = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        v.push(read_cell_id(c)?);
    }
    Ok(v)
}

/// Binary Item ([MS-FSSHTTPB] 2.2.1.3): compact length and bytes.
fn read_binary_item<'a>(c: &mut Cur<'a>, limits: &Limits) -> Result<&'a [u8]> {
    let n = read_compact_uint(c)?;
    if n > limits.max_blob as u64 {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Blob)));
    }
    c.take(n as usize)
}

#[derive(Debug)]
enum GroupDecl {
    Object { oid: ExGuid, partition: u64 },
    Blob { oid: ExGuid, blob: ExGuid },
}

#[derive(Debug)]
enum GroupData<'a> {
    Data {
        oids: Vec<ExGuid>,
        cells: Vec<CellId>,
        bytes: &'a [u8],
    },
    Excluded,
    BlobRef {
        blob: ExGuid,
    },
}

#[derive(Debug, Default)]
struct StorageIndex {
    cells: Vec<(CellId, ExGuid)>,
    revisions: Vec<(ExGuid, ExGuid)>,
}

#[derive(Debug)]
struct RevisionManifest {
    rid: ExGuid,
    base: ExGuid,
    roots: Vec<(ExGuid, ExGuid)>,
    groups: Vec<ExGuid>,
}

#[derive(Debug)]
struct ObjectGroup<'a> {
    decls: Vec<GroupDecl>,
    datas: Vec<GroupData<'a>>,
}

#[derive(Default)]
struct Elements<'a> {
    index: StorageIndex,
    storage_roots: Vec<(ExGuid, CellId)>,
    cell_current: HashMap<ExGuid, ExGuid>,
    manifests: HashMap<ExGuid, RevisionManifest>,
    groups: HashMap<ExGuid, ObjectGroup<'a>>,
    blobs: HashMap<ExGuid, &'a [u8]>,
}

fn expect_end(c: &mut Cur<'_>, ty: u32) -> Result<()> {
    match read_header(c)? {
        Header::End { ty: t } if t == ty => Ok(()),
        _ => Err(c.err(ReadErrorKind::BadMagic)),
    }
}

/// Sniff the schema, file identity, and the data element package of a packaged file.
pub fn read_packaged<'a>(
    data: &'a [u8],
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<Store<'a>> {
    if data.len() > limits.max_input {
        return Err(ReadError::new(
            ReadErrorKind::LimitExceeded(Limit::InputSize),
            0,
            "input",
        ));
    }
    let mut c = Cur::new(data, 0, "Packaging");
    let file_type = c.guid()?;
    let guid_file = c.guid()?;
    let _legacy = c.guid()?;
    let format_off = c.offset();
    let format = c.guid()?;
    if format != GUID_FILE_FORMAT_PACKAGED {
        return Err(ReadError::new(
            ReadErrorKind::NotARevisionStore,
            format_off,
            "Packaging.guidFileFormat",
        ));
    }
    if file_type != GUID_FILE_TYPE_ONE {
        // 2.8.1: MUST be the .one value, even for a table of contents file.
        warnings.push(
            WarnKind::SpecMismatch,
            0,
            "packaging guidFileType is not the .one value",
        );
    }
    c.skip(4)?; // rgbReserved
    let start_off = c.offset();
    // The field is 4 bytes; [MS-ONESTORE] 2.8.1 says header type 0x00 and [MS-FSSHTTPB]
    // 2.2.1.5.2 says a 32-bit start has header type 0x2 (docs section 0.1). Read it as a 32-bit
    // header, let the type field decide, and accept either header type value.
    let start = c.u32()?;
    if (start >> 3) & 0x3FFF != PACKAGING_TYPE {
        warnings.push(
            WarnKind::SpecMismatch,
            start_off,
            "Packaging Start is not a stream object header of type 0x7A",
        );
    }
    let _storage_index_id = read_exguid(&mut c)?;
    let schema = c.guid()?;
    let kind = if schema == GUID_SCHEMA_ONE {
        StoreKind::Section
    } else if schema == GUID_SCHEMA_ONETOC2 {
        StoreKind::TableOfContents
    } else {
        return Err(ReadError::new(
            ReadErrorKind::UnknownFileType,
            c.offset() - 16,
            "Packaging.guidCellSchemaId",
        ));
    };
    // Data Element Package: 16-bit start (type 0x15), 1 reserved byte, data elements, 8-bit end.
    match read_header(&mut c)? {
        Header::Start { ty, .. } if ty == st::DATA_ELEMENT_PACKAGE => {}
        _ => return Err(c.err(ReadErrorKind::BadMagic)),
    }
    c.skip(1)?;
    let mut el = Elements::default();
    let mut count = 0usize;
    loop {
        let save = c.clone();
        match read_header(&mut c)? {
            Header::End { ty } if ty == st::DATA_ELEMENT_PACKAGE => break,
            Header::Start { ty, .. } if ty == st::DATA_ELEMENT => {
                count += 1;
                if count > limits.max_nodes_per_space {
                    return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Objects)));
                }
                read_data_element(&mut c, &mut el, limits, warnings)?;
            }
            _ => {
                let _ = save;
                return Err(c.err(ReadErrorKind::BadMagic));
            }
        }
    }
    match c.u16() {
        Ok(v) if v == PACKAGING_END => {}
        _ => warnings.push(
            WarnKind::SpecMismatch,
            c.offset(),
            "Packaging End is not 0x01EB",
        ),
    }
    assemble(data, el, kind, guid_file, limits, warnings)
}

fn read_data_element<'a>(
    c: &mut Cur<'a>,
    el: &mut Elements<'a>,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<()> {
    let id = read_exguid(c)?;
    read_serial(c)?;
    let ty = read_compact_uint(c)?;
    match ty {
        DE_STORAGE_INDEX => read_storage_index(c, el)?,
        DE_STORAGE_MANIFEST => read_storage_manifest(c, el)?,
        DE_CELL_MANIFEST => {
            match read_header(c)? {
                Header::Start { ty, .. } if ty == st::CELL_CURRENT_REVISION => {}
                _ => return Err(c.err(ReadErrorKind::BadMagic)),
            }
            let rev = read_exguid(c)?;
            el.cell_current.insert(id, rev);
        }
        DE_REVISION_MANIFEST => {
            let m = read_revision_manifest(c)?;
            el.manifests.insert(id, m);
        }
        DE_OBJECT_GROUP => {
            let g = read_object_group(c, limits, warnings)?;
            el.groups.insert(id, g);
        }
        DE_OBJECT_BLOB => {
            let len = match read_header(c)? {
                Header::Start { ty, len, .. } if ty == st::OBJECT_DATA_BLOB => len,
                _ => return Err(c.err(ReadErrorKind::BadMagic)),
            };
            if len > limits.max_blob as u64 {
                return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Blob)));
            }
            let b = c.take(len as usize)?;
            el.blobs.insert(id, b);
        }
        DE_FRAGMENT => {
            return Err(c.err(ReadErrorKind::Unsupported));
        }
        _ => return Err(c.err(ReadErrorKind::BadProperty)),
    }
    expect_end(c, st::DATA_ELEMENT)
}

fn read_storage_index(c: &mut Cur<'_>, el: &mut Elements<'_>) -> Result<()> {
    loop {
        let save = c.clone();
        match read_header(c)? {
            Header::End { .. } => {
                *c = save;
                return Ok(());
            }
            Header::Start { ty, .. } if ty == st::INDEX_MANIFEST_MAPPING => {
                read_exguid(c)?;
                read_serial(c)?;
            }
            Header::Start { ty, .. } if ty == st::INDEX_CELL_MAPPING => {
                let cell = read_cell_id(c)?;
                let map = read_exguid(c)?;
                read_serial(c)?;
                el.index.cells.push((cell, map));
            }
            Header::Start { ty, .. } if ty == st::INDEX_REVISION_MAPPING => {
                let rev = read_exguid(c)?;
                let map = read_exguid(c)?;
                read_serial(c)?;
                el.index.revisions.push((rev, map));
            }
            _ => return Err(c.err(ReadErrorKind::BadMagic)),
        }
    }
}

fn read_storage_manifest(c: &mut Cur<'_>, el: &mut Elements<'_>) -> Result<()> {
    match read_header(c)? {
        Header::Start { ty, .. } if ty == st::STORAGE_SCHEMA_GUID => {}
        _ => return Err(c.err(ReadErrorKind::BadMagic)),
    }
    let _schema = c.guid()?;
    loop {
        let save = c.clone();
        match read_header(c)? {
            Header::End { .. } => {
                *c = save;
                return Ok(());
            }
            Header::Start { ty, .. } if ty == st::STORAGE_ROOT_DECLARE => {
                let root = read_exguid(c)?;
                let cell = read_cell_id(c)?;
                el.storage_roots.push((root, cell));
            }
            _ => return Err(c.err(ReadErrorKind::BadMagic)),
        }
    }
}

fn read_revision_manifest(c: &mut Cur<'_>) -> Result<RevisionManifest> {
    match read_header(c)? {
        Header::Start { ty, .. } if ty == st::REVISION_MANIFEST => {}
        _ => return Err(c.err(ReadErrorKind::BadMagic)),
    }
    let rid = read_exguid(c)?;
    let base = read_exguid(c)?;
    let mut m = RevisionManifest {
        rid,
        base,
        roots: Vec::new(),
        groups: Vec::new(),
    };
    loop {
        let save = c.clone();
        match read_header(c)? {
            Header::End { .. } => {
                *c = save;
                return Ok(m);
            }
            Header::Start { ty, .. } if ty == st::REVISION_ROOT_DECLARE => {
                let root = read_exguid(c)?;
                let obj = read_exguid(c)?;
                m.roots.push((root, obj));
            }
            Header::Start { ty, .. } if ty == st::REVISION_GROUP_REF => {
                m.groups.push(read_exguid(c)?);
            }
            _ => return Err(c.err(ReadErrorKind::BadMagic)),
        }
    }
}

fn read_object_group<'a>(
    c: &mut Cur<'a>,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<ObjectGroup<'a>> {
    let mut g = ObjectGroup {
        decls: Vec::new(),
        datas: Vec::new(),
    };
    // Optional Data Element Hash (2.2.1.12.6.6).
    let mut hdr = read_header(c)?;
    if matches!(hdr, Header::Start { ty, .. } if ty == st::DATA_ELEMENT_HASH) {
        let _scheme = read_compact_uint(c)?;
        let _hash = read_binary_item(c, limits)?;
        hdr = read_header(c)?;
    }
    match hdr {
        Header::Start { ty, .. } if ty == st::GROUP_DECLARATIONS => {}
        _ => return Err(c.err(ReadErrorKind::BadMagic)),
    }
    loop {
        match read_header(c)? {
            Header::End { ty } if ty == st::GROUP_DECLARATIONS => break,
            Header::Start { ty, .. } if ty == st::OBJECT_DECLARE => {
                let oid = read_exguid(c)?;
                let partition = read_compact_uint(c)?;
                let _size = read_compact_uint(c)?;
                let _obj_refs = read_compact_uint(c)?;
                let _cell_refs = read_compact_uint(c)?;
                g.decls.push(GroupDecl::Object { oid, partition });
            }
            Header::Start { ty, .. } if ty == st::OBJECT_BLOB_DECL => {
                let oid = read_exguid(c)?;
                let blob = read_exguid(c)?;
                let _partition = read_compact_uint(c)?;
                let _obj_refs = read_compact_uint(c)?;
                let _cell_refs = read_compact_uint(c)?;
                g.decls.push(GroupDecl::Blob { oid, blob });
            }
            _ => return Err(c.err(ReadErrorKind::BadMagic)),
        }
        if g.decls.len() > limits.max_objects_per_revision {
            return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Objects)));
        }
    }
    // Optional Object Metadata Declaration (2.2.1.12.6.3): skipped.
    let mut hdr = read_header(c)?;
    if matches!(hdr, Header::Start { ty, .. } if ty == st::METADATA_DECLARATIONS) {
        loop {
            match read_header(c)? {
                Header::End { ty } if ty == st::METADATA_DECLARATIONS => break,
                Header::Start { .. } => {
                    let _freq = read_compact_uint(c)?;
                }
                _ => return Err(c.err(ReadErrorKind::BadMagic)),
            }
        }
        hdr = read_header(c)?;
    }
    match hdr {
        Header::Start { ty, .. } if ty == st::GROUP_DATA => {}
        _ => return Err(c.err(ReadErrorKind::BadMagic)),
    }
    loop {
        match read_header(c)? {
            Header::End { ty } if ty == st::GROUP_DATA => break,
            Header::Start { ty, .. } if ty == st::OBJECT_DATA => {
                let oids = read_exguid_array(c, limits)?;
                let cells = read_cell_id_array(c, limits)?;
                let bytes = read_binary_item(c, limits)?;
                g.datas.push(GroupData::Data { oids, cells, bytes });
            }
            Header::Start { ty, .. } if ty == st::OBJECT_EXCLUDED_DATA => {
                let _ = read_exguid_array(c, limits)?;
                let _ = read_cell_id_array(c, limits)?;
                let _size = read_compact_uint(c)?;
                g.datas.push(GroupData::Excluded);
            }
            Header::Start { ty, .. } if ty == st::OBJECT_BLOB_REF => {
                let _ = read_exguid_array(c, limits)?;
                let _ = read_cell_id_array(c, limits)?;
                let blob = read_exguid(c)?;
                g.datas.push(GroupData::BlobRef { blob });
            }
            _ => return Err(c.err(ReadErrorKind::BadMagic)),
        }
        if g.datas.len() > limits.max_objects_per_revision {
            return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Objects)));
        }
    }
    if g.decls.len() != g.datas.len() {
        warnings.push(
            WarnKind::SpecMismatch,
            c.offset(),
            "object group declarations and data differ in count",
        );
    }
    Ok(g)
}

/// The default context is sent as {84DEFAB9-...},1 and stands for the null context
/// ([MS-ONESTORE] 2.7.3).
fn normalize_context(g: ExGuid) -> ExGuid {
    if g.guid == GUID_DEFAULT_CONTEXT && g.n == 1 {
        ExGuid::NULL
    } else {
        g
    }
}

/// Follow 3.5: storage index, cells, current revisions, revision mapping, revision manifests,
/// object groups, objects.
fn assemble<'a>(
    data: &'a [u8],
    el: Elements<'a>,
    kind: StoreKind,
    guid_file: Guid,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<Store<'a>> {
    // The data root is the storage manifest root declare whose root is not the header root; the
    // object space it names is the root object space (2.7.1).
    let mut root_space = ExGuid::NULL;
    for (_, cell) in &el.storage_roots {
        if cell.1.guid != GUID_HEADER_CELL_SPACE {
            root_space = cell.1;
        }
    }
    let rev_map: HashMap<ExGuid, ExGuid> = el.index.revisions.iter().copied().collect();
    let mut spaces: Vec<ObjectSpace> = Vec::new();
    let mut by_space: HashMap<ExGuid, usize> = HashMap::new();
    for (cell, mapping) in &el.index.cells {
        let CellId(ctx, osid) = *cell;
        if osid.guid == GUID_HEADER_CELL_SPACE {
            continue;
        }
        if spaces.len() >= limits.max_object_spaces && !by_space.contains_key(&osid) {
            return Err(ReadError::new(
                ReadErrorKind::LimitExceeded(Limit::ObjectSpaces),
                0,
                "storage index",
            ));
        }
        let idx = *by_space.entry(osid).or_insert_with(|| {
            spaces.push(ObjectSpace {
                id: osid,
                revisions: Vec::new(),
                labels: Vec::new(),
                error: None,
            });
            spaces.len() - 1
        });
        let context = normalize_context(ctx);
        let Some(current) = el.cell_current.get(mapping) else {
            warnings.push(
                WarnKind::DanglingObjectReference,
                0,
                format!("cell {osid} has no cell manifest"),
            );
            continue;
        };
        // Walk the current revision and its bases.
        let mut seen: HashSet<ExGuid> = HashSet::new();
        let mut want = *current;
        let mut first = true;
        while !want.is_null() && seen.insert(want) {
            let Some(manifest) = rev_map.get(&want).and_then(|m| el.manifests.get(m)) else {
                warnings.push(
                    WarnKind::DanglingObjectReference,
                    0,
                    format!("revision {want} has no manifest"),
                );
                break;
            };
            let Some(space) = spaces.get_mut(idx) else {
                break;
            };
            if first {
                space.labels.push((context, ROLE_ACTIVE, manifest.rid));
                first = false;
            }
            if !space.revisions.iter().any(|r| r.rid == manifest.rid) {
                let rev = build_revision(data, &el, manifest, osid, context, limits, warnings)?;
                space.revisions.push(rev);
            }
            if space.revisions.len() > limits.max_revisions_per_space {
                break;
            }
            want = manifest.base;
        }
    }
    Ok(Store {
        kind,
        header: None,
        guid_file,
        guid_ancestor: Guid::ZERO,
        root_space,
        spaces,
        data,
        file_data_store: HashMap::new(),
    })
}

fn build_revision(
    _data: &[u8],
    el: &Elements<'_>,
    m: &RevisionManifest,
    osid: ExGuid,
    context: ExGuid,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<Revision> {
    let mut roots = Vec::new();
    let mut encrypted = false;
    for (root, obj) in &m.roots {
        if root.guid == GUID_ROOT_ROLES {
            // 2.7.4: n is the RootRole (1 content, 2 metadata, 3 encryption key, 4 versions).
            if root.n == 3 {
                encrypted = true;
            }
            roots.push((root.n, *obj));
        }
    }
    let mut objects: Vec<ObjDecl> = Vec::new();
    for gid in &m.groups {
        let Some(g) = el.groups.get(gid) else {
            warnings.push(
                WarnKind::DanglingObjectReference,
                0,
                format!("object group {gid} not found"),
            );
            continue;
        };
        group_objects(el, g, osid, &mut objects, limits, warnings);
        if objects.len() > limits.max_objects_per_revision {
            return Err(ReadError::new(
                ReadErrorKind::LimitExceeded(Limit::Objects),
                0,
                "revision manifest",
            ));
        }
    }
    Ok(Revision {
        rid: m.rid,
        dependent: m.base,
        role: ROLE_ACTIVE,
        context,
        encrypted,
        roots,
        objects,
    })
}

#[derive(Default)]
struct Pending<'a> {
    jcid: Option<u32>,
    prop: Option<(&'a [u8], Vec<ExGuid>, Vec<CellId>)>,
    blob: Option<ExGuid>,
}

/// Pair declarations with data in order and fold them into object declarations
/// ([MS-ONESTORE] 2.7.6): partition 4 carries the JCID, partition 1 the property set, partition 2
/// the BLOB of a file data object.
fn group_objects(
    el: &Elements<'_>,
    g: &ObjectGroup<'_>,
    osid: ExGuid,
    out: &mut Vec<ObjDecl>,
    limits: &Limits,
    warnings: &mut Warnings,
) {
    let mut order: Vec<ExGuid> = Vec::new();
    let mut map: HashMap<ExGuid, Pending<'_>> = HashMap::new();
    for (decl, data) in g.decls.iter().zip(g.datas.iter()) {
        let (oid, partition) = match decl {
            GroupDecl::Object { oid, partition } => (*oid, *partition),
            GroupDecl::Blob { oid, blob } => {
                if let Some(p) = map.get_mut(oid) {
                    p.blob = Some(*blob);
                } else {
                    order.push(*oid);
                    map.insert(
                        *oid,
                        Pending {
                            blob: Some(*blob),
                            ..Pending::default()
                        },
                    );
                }
                continue;
            }
        };
        let p = map.entry(oid).or_insert_with(|| {
            order.push(oid);
            Pending::default()
        });
        match (partition, data) {
            (4, GroupData::Data { bytes, .. }) => {
                p.jcid = bytes.get(..4).map(|b| le_uint(b) as u32);
            }
            (1, GroupData::Data { oids, cells, bytes }) => {
                p.prop = Some((bytes, oids.clone(), cells.clone()));
            }
            (_, GroupData::BlobRef { blob }) => p.blob = Some(*blob),
            _ => {}
        }
    }
    for oid in order {
        let Some(p) = map.remove(&oid) else {
            continue;
        };
        let Some(jcid) = p.jcid else {
            warnings.push(
                WarnKind::DanglingObjectReference,
                0,
                format!("object {oid} has no JCID"),
            );
            continue;
        };
        let (bytes, oids, cells) = p.prop.unwrap_or((&[], Vec::new(), Vec::new()));
        // 2.7.8: object references come from the extended GUID array; cells in the object's own
        // object space are contexts, cells in other spaces are object spaces.
        let mut mapped = MappedRefs {
            oids: oids.into_iter().filter(|o| !o.is_null()).collect(),
            ..MappedRefs::default()
        };
        for CellId(ctx, space) in cells {
            if space == osid {
                mapped.contexts.push(normalize_context(ctx));
            } else {
                mapped.osids.push(space);
            }
        }
        let body = if jcid & JCID_IS_FILE_DATA != 0 {
            let file_bytes = p
                .blob
                .and_then(|b| el.blobs.get(&b))
                .map(|b| Arc::<[u8]>::from(*b));
            if file_bytes.is_none() {
                warnings.push(
                    WarnKind::MissingFileData,
                    0,
                    format!("file data object {oid} has no BLOB"),
                );
            }
            // 2.7.6 properties FileDataObject_GUID (0x1C00343E) and FileDataObject_Extension
            // (0x1C003424) are not needed to read the bytes; the extension is kept when it parses.
            let ext = file_extension(bytes, &mapped, limits, warnings);
            DeclBody::File {
                reference: String::new(),
                extension: ext,
                bytes: file_bytes,
            }
        } else {
            DeclBody::Prop {
                blob: Blob::Owned(Arc::<[u8]>::from(bytes)),
                refs: RefMap::Mapped(Arc::new(mapped)),
            }
        };
        out.push(ObjDecl {
            oid,
            jcid: Some(jcid),
            body,
            offset: 0,
        });
    }
}

/// FileDataObject_Extension, property 0x1C003424 ([MS-ONESTORE] 2.7.6).
fn file_extension(
    bytes: &[u8],
    mapped: &MappedRefs,
    limits: &Limits,
    warnings: &mut Warnings,
) -> String {
    let refs = RefMap::Mapped(Arc::new(mapped.clone()));
    match crate::propset::parse_object_propset(bytes, 0, &refs, limits, warnings) {
        Ok(ps) => ps.wz(0x0000_3424, limits, warnings).unwrap_or_default(),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_uint_widths() {
        let cases: [(&[u8], u64); 6] = [
            (&[0x00], 0),
            (&[0x03], 1),
            (&[0xFF], 127),
            (&[0x02 | (5 << 2), 0x00], 5),
            // 14 bit: value 0x100 = (0x100 << 2) | 0b10 = 0x402
            (&[0x02, 0x04], 0x100),
            // 21 bit: type 100, value 0x4000: (0x4000 << 3) | 4 = 0x20004
            (&[0x04, 0x00, 0x02], 0x4000),
        ];
        for (bytes, want) in cases {
            let mut c = Cur::new(bytes, 0, "t");
            assert_eq!(read_compact_uint(&mut c).unwrap(), want, "{bytes:?}");
        }
        let mut c = Cur::new(&[0x80, 1, 0, 0, 0, 0, 0, 0, 0], 0, "t");
        assert_eq!(read_compact_uint(&mut c).unwrap(), 1);
    }

    #[test]
    fn exguid_forms() {
        let g = [9u8; 16];
        // 5 bit value 3: type 100 in the low 3 bits.
        let mut b = vec![0x04 | (3 << 3)];
        b.extend_from_slice(&g);
        let mut c = Cur::new(&b, 0, "t");
        assert_eq!(read_exguid(&mut c).unwrap().n, 3);
        // 10 bit value 0x1FF: low 6 bits 100000.
        let v: u16 = 0x20 | (0x1FF << 6);
        let mut b = v.to_le_bytes().to_vec();
        b.extend_from_slice(&g);
        let mut c = Cur::new(&b, 0, "t");
        assert_eq!(read_exguid(&mut c).unwrap().n, 0x1FF);
        // 32 bit value.
        let mut b = vec![0x80];
        b.extend_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        b.extend_from_slice(&g);
        let mut c = Cur::new(&b, 0, "t");
        assert_eq!(read_exguid(&mut c).unwrap().n, 0xDEAD_BEEF);
        let mut c = Cur::new(&[0], 0, "t");
        assert!(read_exguid(&mut c).unwrap().is_null());
        let mut c = Cur::new(&[0x02], 0, "t");
        assert!(read_exguid(&mut c).is_err());
    }

    #[test]
    fn packaging_end_is_a_16_bit_end_of_type_7a() {
        let b = PACKAGING_END.to_le_bytes();
        let mut c = Cur::new(&b, 0, "t");
        assert_eq!(
            read_header(&mut c).unwrap(),
            Header::End { ty: PACKAGING_TYPE }
        );
    }

    #[test]
    fn header_forms() {
        // 8-bit end of type 1.
        let mut c = Cur::new(&[0x05], 0, "t");
        assert_eq!(read_header(&mut c).unwrap(), Header::End { ty: 1 });
        // 16-bit start, compound, type 1, length 0.
        let v: u16 = 0x04 | (1 << 3);
        let b = v.to_le_bytes();
        let mut c = Cur::new(&b, 0, "t");
        assert_eq!(
            read_header(&mut c).unwrap(),
            Header::Start {
                compound: true,
                ty: 1,
                len: 0,
                wide: false
            }
        );
        // 32-bit start, type 0x7A, compound, length 20.
        let v: u32 = 0x02 | 0x04 | (0x7A << 3) | (20 << 17);
        let b = v.to_le_bytes();
        let mut c = Cur::new(&b, 0, "t");
        assert_eq!(
            read_header(&mut c).unwrap(),
            Header::Start {
                compound: true,
                ty: 0x7A,
                len: 20,
                wide: true
            }
        );
    }
}
