//! The revision store: object spaces, revisions, object groups, and object declarations.
//!
//! [MS-ONESTORE] 2.1.3 Global Identification Table, 2.1.4 Object Space, 2.1.5 Object Space
//! Object, 2.1.6 to 2.1.14 (manifest lists, revisions, contexts, roles, object groups, the root
//! file node list), 2.2.2 CompactID, 2.2.3 StringInStorageBuffer, 2.5.x FileNode types, 2.6.13
//! FileDataStoreObject, 2.6.14 JCID, 2.6.15 and 2.6.16 object declaration bodies;
//! docs/onenote-import.md sections 3.1, 3.2, and 4.2 (layers 3 to 5).

use crate::cursor::Cur;
use crate::error::{Limit, Limits, ReadError, ReadErrorKind, Result, WarnKind, Warnings};
use crate::guid::{ExGuid, Guid};
use crate::header::{parse_header, Fcr, Header};
use crate::nodelist::{fid, read_list, FileNode};
use crate::propset::{decode_units, parse_object_propset, PropSet, Resolver, Stream};
use crate::txlog::{read_tx_log, TxLog};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// guidHeader of a FileDataStoreObject ([MS-ONESTORE] 2.6.13).
pub const GUID_FDSO_HEADER: Guid = Guid::from_fields(
    0xBDE316E7,
    0x2665,
    0x4511,
    [0xA4, 0xC4, 0x8D, 0x4D, 0x0B, 0x7A, 0x9E, 0xAC],
);
/// guidFooter of a FileDataStoreObject ([MS-ONESTORE] 2.6.13).
pub const GUID_FDSO_FOOTER: Guid = Guid::from_fields(
    0x71FBA722,
    0x0F79,
    0x4A0B,
    [0xBB, 0x13, 0x89, 0x92, 0x56, 0x42, 0x6B, 0x24],
);
/// Header of the encryption data of an object space ([MS-ONESTORE] 2.5.19).
pub const ENCRYPTION_HEADER: u64 = 0xFB6B_A385_DAD1_A067;

/// Revision role of the active view ([MS-ONESTORE] 2.1.12).
pub const ROLE_ACTIVE: u32 = 1;

/// JCID flag bits ([MS-ONESTORE] 2.6.14): index is the low 16 bits.
pub const JCID_IS_PROPERTY_SET: u32 = 0x0002_0000;
pub const JCID_IS_FILE_DATA: u32 = 0x0008_0000;

/// Which kind of file a store came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreKind {
    Section,
    TableOfContents,
}

/// The global identification table ([MS-ONESTORE] 2.1.3): index to GUID.
#[derive(Debug, Default, Clone)]
pub struct GidTable {
    map: HashMap<u32, Guid>,
}

impl GidTable {
    pub fn insert(&mut self, index: u32, guid: Guid) {
        self.map.insert(index, guid);
    }

    pub fn get(&self, index: u32) -> Option<Guid> {
        self.map.get(&index).copied()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Resolve a CompactID ([MS-ONESTORE] 2.2.2): n is the low 8 bits, guidIndex the high 24.
    /// Zero is always the null object. OneNote's tables and NoteCraft's start at index 0
    /// (observed), but no object is ever declared with n = 0 (none in the samples, and the
    /// writer starts n at 1), while OneNote writes 0 for a null reference: reading 0 as the
    /// object `{guid at index 0, 0}` gave "object ... is not declared" warnings on a page
    /// OneNote edited (hand check on 662690f, docs/onenote-write.md section 29). The packaged
    /// layout reads 0 as null too ([MS-ONESTORE] 2.7.8).
    pub fn resolve(&self, compact: u32) -> ExGuid {
        if compact == 0 {
            return ExGuid::NULL;
        }
        let n = compact & 0xFF;
        let index = compact >> 8;
        match self.get(index) {
            Some(g) => ExGuid::new(g, n),
            None => ExGuid::NULL,
        }
    }
}

/// Extended GUIDs for the three reference streams of one object in the packaged layout, already
/// matched to the stream order ([MS-ONESTORE] 2.7.8).
#[derive(Debug, Default, Clone)]
pub struct MappedRefs {
    pub oids: Vec<ExGuid>,
    pub osids: Vec<ExGuid>,
    pub contexts: Vec<ExGuid>,
}

/// How to turn the CompactIDs of an object's streams into extended GUIDs.
#[derive(Debug, Clone)]
pub enum RefMap {
    Table(Arc<GidTable>),
    Mapped(Arc<MappedRefs>),
}

impl Resolver for RefMap {
    fn resolve_all(&self, stream: Stream, raw: &[u32]) -> Vec<ExGuid> {
        match self {
            RefMap::Table(t) => raw.iter().map(|r| t.resolve(*r)).collect(),
            RefMap::Mapped(m) => {
                let list = match stream {
                    Stream::Oids => &m.oids,
                    Stream::Osids => &m.osids,
                    Stream::Contexts => &m.contexts,
                };
                let mut it = list.iter();
                raw.iter()
                    .map(|r| {
                        if *r == 0 {
                            ExGuid::NULL
                        } else {
                            it.next().copied().unwrap_or(ExGuid::NULL)
                        }
                    })
                    .collect()
            }
        }
    }
}

/// Where the bytes of a property set live.
#[derive(Debug, Clone)]
pub enum Blob {
    /// A range of the input file.
    Range(Fcr),
    /// Bytes copied out of the packaged layout.
    Owned(Arc<[u8]>),
}

/// What an object declaration carries.
#[derive(Debug, Clone)]
pub enum DeclBody {
    /// An ObjectSpaceObjectPropSet.
    Prop { blob: Blob, refs: RefMap },
    /// A file data object ([MS-ONESTORE] 2.5.27): a reference string and an extension, plus the
    /// bytes when the packaged layout carried them.
    File {
        reference: String,
        extension: String,
        bytes: Option<Arc<[u8]>>,
    },
}

/// One declaration of an object (one FileNode).
#[derive(Debug, Clone)]
pub struct ObjDecl {
    pub oid: ExGuid,
    /// The JCID, or `None` for a pure revision (0x041, 0x042) that keeps the earlier one.
    pub jcid: Option<u32>,
    pub body: DeclBody,
    /// Offset of the FileNode in the input.
    pub offset: u64,
}

/// A revision ([MS-ONESTORE] 2.1.8, 2.1.9).
#[derive(Debug, Clone)]
pub struct Revision {
    pub rid: ExGuid,
    pub dependent: ExGuid,
    pub role: u32,
    pub context: ExGuid,
    pub encrypted: bool,
    pub roots: Vec<(u32, ExGuid)>,
    pub objects: Vec<ObjDecl>,
}

/// An object space ([MS-ONESTORE] 2.1.4).
#[derive(Debug, Clone)]
pub struct ObjectSpace {
    pub id: ExGuid,
    pub revisions: Vec<Revision>,
    /// (context, role) to revision id, in file order: later entries override earlier ones
    /// ([MS-ONESTORE] 2.1.11, 2.1.12).
    pub labels: Vec<(ExGuid, u32, ExGuid)>,
    /// Set when this space could not be read; the other spaces are still usable.
    pub error: Option<ReadError>,
}

/// An object as seen in one view, with its JCID resolved.
#[derive(Debug, Clone, Copy)]
pub struct ViewObj<'s> {
    pub decl: &'s ObjDecl,
    pub jcid: u32,
}

/// The objects and roots of one (context, role) revision, with dependencies applied
/// ([MS-ONESTORE] 2.1.9).
#[derive(Debug)]
pub struct View<'s> {
    pub space: ExGuid,
    pub rid: ExGuid,
    pub encrypted: bool,
    pub objects: HashMap<ExGuid, ViewObj<'s>>,
    pub roots: HashMap<u32, ExGuid>,
}

impl ObjectSpace {
    /// The revision labeled with (`context`, `role`), if any.
    pub fn labeled(&self, context: ExGuid, role: u32) -> Option<ExGuid> {
        self.labels
            .iter()
            .rev()
            .find(|(c, r, _)| *c == context && *r == role)
            .map(|(_, _, rid)| *rid)
    }

    /// Build the view of the revision labeled (`context`, `role`).
    pub fn view(
        &self,
        context: ExGuid,
        role: u32,
        limits: &Limits,
        warnings: &mut Warnings,
    ) -> Option<View<'_>> {
        let rid = self.labeled(context, role)?;
        let mut chain: Vec<&Revision> = Vec::new();
        let mut seen: HashSet<ExGuid> = HashSet::new();
        let mut cur = rid;
        while !cur.is_null() && seen.insert(cur) {
            let Some(rev) = self.revisions.iter().rev().find(|r| r.rid == cur) else {
                warnings.push(
                    WarnKind::DanglingObjectReference,
                    0,
                    format!("dependency revision {cur} not found"),
                );
                break;
            };
            chain.push(rev);
            if chain.len() > limits.max_revisions_per_space {
                warnings.push(
                    WarnKind::LimitReached,
                    0,
                    "revision dependency chain too long",
                );
                break;
            }
            cur = rev.dependent;
        }
        let mut objects: HashMap<ExGuid, ViewObj<'_>> = HashMap::new();
        let mut roots: HashMap<u32, ExGuid> = HashMap::new();
        let mut encrypted = false;
        for rev in chain.iter().rev() {
            encrypted |= rev.encrypted;
            for d in &rev.objects {
                let jcid = d.jcid.or_else(|| objects.get(&d.oid).map(|o| o.jcid));
                match jcid {
                    Some(jcid) => {
                        objects.insert(d.oid, ViewObj { decl: d, jcid });
                    }
                    None => warnings.push(
                        WarnKind::DanglingObjectReference,
                        d.offset,
                        format!("revision of unknown object {}", d.oid),
                    ),
                }
            }
            for (role, o) in &rev.roots {
                roots.insert(*role, *o);
            }
        }
        Some(View {
            space: self.id,
            rid,
            encrypted,
            objects,
            roots,
        })
    }

    /// Whether the space has revisions, but every label names a context other than the
    /// default one (for example only the version history context, docs/onenote-import.md
    /// section 5, Versions row), so there is no active view.
    pub fn has_other_contexts_only(&self) -> bool {
        !self.labels.is_empty() && self.labels.iter().all(|(c, _, _)| !c.is_null())
    }

    /// The view of the active revision in the default context (the one object space references
    /// mean, [MS-ONESTORE] 2.1.5).
    pub fn active_view(&self, limits: &Limits, warnings: &mut Warnings) -> Option<View<'_>> {
        self.view(ExGuid::NULL, ROLE_ACTIVE, limits, warnings)
    }
}

/// A parsed revision store, from either layout.
#[derive(Debug)]
pub struct Store<'a> {
    pub kind: StoreKind,
    /// The Header of the desktop layout (`None` for the packaged layout).
    pub header: Option<Header>,
    /// guidFile of the file (both layouts carry it).
    pub guid_file: Guid,
    pub guid_ancestor: Guid,
    pub root_space: ExGuid,
    pub spaces: Vec<ObjectSpace>,
    pub data: &'a [u8],
    /// FileDataStoreObject references by GUID ([MS-ONESTORE] 2.5.22).
    pub file_data_store: HashMap<Guid, Fcr>,
}

impl<'a> Store<'a> {
    pub fn space(&self, id: ExGuid) -> Option<&ObjectSpace> {
        self.spaces.iter().find(|s| s.id == id)
    }

    /// Decode the property set of an object.
    pub fn propset(
        &self,
        obj: &ViewObj<'_>,
        limits: &Limits,
        warnings: &mut Warnings,
    ) -> Result<PropSet> {
        match &obj.decl.body {
            DeclBody::Prop { blob, refs } => {
                let (bytes, base): (&[u8], u64) = match blob {
                    Blob::Range(f) => (
                        f.slice(self.data).ok_or_else(|| {
                            f.bad("ObjectSpaceObjectPropSet").clamp_to(self.data.len())
                        })?,
                        f.stp,
                    ),
                    Blob::Owned(b) => (b, obj.decl.offset),
                };
                parse_object_propset(bytes, base, refs, limits, warnings)
            }
            DeclBody::File { .. } => Err(ReadError::new(
                ReadErrorKind::BadProperty,
                obj.decl.offset,
                "file data object has no property set",
            )),
        }
    }

    /// The bytes of a FileDataStoreObject by GUID ([MS-ONESTORE] 2.6.13).
    pub fn file_data_store_object(&self, guid: Guid, limits: &Limits) -> Option<&'a [u8]> {
        let fcr = self.file_data_store.get(&guid)?;
        read_fdso(self.data, *fcr, limits).ok()
    }
}

/// Read a FileDataStoreObject: header GUID, cbLength, 4 unused, 8 reserved, data, padding so the
/// whole object is a multiple of 8 bytes, footer GUID ([MS-ONESTORE] 2.6.13).
pub fn read_fdso<'a>(file: &'a [u8], fcr: Fcr, limits: &Limits) -> Result<&'a [u8]> {
    let bytes = fcr
        .slice(file)
        .ok_or_else(|| fcr.bad("FileDataStoreObject").clamp_to(file.len()))?;
    let mut c = Cur::new(bytes, fcr.stp, "FileDataStoreObject");
    if c.guid()? != GUID_FDSO_HEADER {
        return Err(c.err(ReadErrorKind::BadGuid));
    }
    let len = c.u64()?;
    if len > limits.max_blob as u64 {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::Blob)));
    }
    c.skip(4 + 8)?;
    let data = c.take(len as usize)?;
    // The padding makes the whole object a multiple of 8 bytes, the 36 byte header counted: the
    // data and its padding together are 4 more than a multiple of 8. A real file has it so
    // (the first reading, padding the data alone to 8 bytes, put the footer in the wrong
    // place and lost every picture). A writer that pads the data alone is still accepted.
    let header = 36u64;
    for pad in [(8 - ((header + len) % 8)) % 8, (8 - (len % 8)) % 8] {
        let mut probe = c.clone();
        if probe.skip(pad as usize).is_ok() && probe.guid().is_ok_and(|g| g == GUID_FDSO_FOOTER) {
            return Ok(data);
        }
    }
    c.skip(((8 - ((header + len) % 8)) % 8) as usize)?;
    Err(c.err(ReadErrorKind::BadGuid))
}

/// Parse the revision store file layout (docs/onenote-import.md section 4.2, layers 2 to 5).
pub fn read_store<'a>(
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
    let header = parse_header(data, warnings)?;
    let log = read_tx_log(data, &header, limits, warnings)?;
    let root = read_list(data, header.fcr_file_node_list_root, &log, limits, warnings)?;
    let mut space_refs: Vec<(ExGuid, Fcr, u64)> = Vec::new();
    let mut root_space: Option<ExGuid> = None;
    let mut fds_list: Option<Fcr> = None;
    for n in &root {
        match n.id {
            fid::OBJECT_SPACE_MANIFEST_LIST_REF => {
                let (Some(r), mut c) =
                    (n.reference, n.cursor("ObjectSpaceManifestListReferenceFND"))
                else {
                    continue;
                };
                let gosid = c.exguid()?;
                // A later reference to the same object space replaces the earlier one (the
                // rule 2.1.6 gives for revision manifest list references), so a space is never
                // read twice.
                space_refs.retain(|(g, _, _)| *g != gosid);
                space_refs.push((gosid, r, n.offset));
            }
            fid::OBJECT_SPACE_MANIFEST_ROOT => {
                root_space = Some(n.cursor("ObjectSpaceManifestRootFND").exguid()?);
            }
            fid::FILE_DATA_STORE_LIST_REF => fds_list = n.reference,
            other => warnings.push(
                WarnKind::SpecMismatch,
                n.offset,
                format!("FileNodeID {other:#x} in the root file node list"),
            ),
        }
    }
    let root_space = root_space.ok_or_else(|| {
        ReadError::new(
            ReadErrorKind::BadReference,
            header.fcr_file_node_list_root.stp,
            "root file node list has no ObjectSpaceManifestRootFND",
        )
        .clamp_to(data.len())
    })?;
    if space_refs.len() > limits.max_object_spaces {
        return Err(ReadError::new(
            ReadErrorKind::LimitExceeded(Limit::ObjectSpaces),
            header.fcr_file_node_list_root.stp,
            "root file node list",
        )
        .clamp_to(data.len()));
    }
    let mut file_data_store = HashMap::new();
    if let Some(f) = fds_list {
        match read_list(data, f, &log, limits, warnings) {
            Ok(nodes) => {
                for n in nodes {
                    if n.id != fid::FILE_DATA_STORE_OBJECT_REF {
                        continue;
                    }
                    if let (Some(r), Ok(g)) = (
                        n.reference,
                        n.cursor("FileDataStoreObjectReferenceFND").guid(),
                    ) {
                        file_data_store.insert(g, r);
                    }
                }
            }
            Err(e) => warnings.push(
                WarnKind::MissingFileData,
                e.offset,
                format!("file data store list unreadable: {e}"),
            ),
        }
    }
    let kind = if header.is_toc {
        StoreKind::TableOfContents
    } else {
        StoreKind::Section
    };
    let mut spaces = Vec::with_capacity(space_refs.len());
    let mut total_objects = 0usize;
    for (gosid, r, off) in space_refs {
        let mut sp = ObjectSpace {
            id: gosid,
            revisions: Vec::new(),
            labels: Vec::new(),
            error: None,
        };
        match read_space(data, &log, r, gosid, kind, limits, warnings) {
            Ok((revs, labels)) => {
                total_objects += revs.iter().map(|r| r.objects.len()).sum::<usize>();
                sp.revisions = revs;
                sp.labels = labels;
            }
            Err(e) => {
                warnings.push(
                    WarnKind::UnreadablePage,
                    e.offset,
                    format!("object space {gosid} at {off}: {e}"),
                );
                sp.error = Some(e);
            }
        }
        if total_objects > limits.max_total_objects {
            return Err(ReadError::new(
                ReadErrorKind::LimitExceeded(Limit::TotalObjects),
                off,
                "object spaces",
            )
            .clamp_to(data.len()));
        }
        spaces.push(sp);
    }
    Ok(Store {
        kind,
        guid_file: header.guid_file,
        guid_ancestor: header.guid_ancestor,
        header: Some(header),
        root_space,
        spaces,
        data,
        file_data_store,
    })
}

type Labels = Vec<(ExGuid, u32, ExGuid)>;

/// Object space manifest list, then its (last) revision manifest list ([MS-ONESTORE] 2.1.6,
/// 2.1.10).
fn read_space(
    data: &[u8],
    log: &TxLog,
    r: Fcr,
    gosid: ExGuid,
    kind: StoreKind,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<(Vec<Revision>, Labels)> {
    let nodes = read_list(data, r, log, limits, warnings)?;
    let mut last_ref: Option<Fcr> = None;
    for n in &nodes {
        match n.id {
            fid::OBJECT_SPACE_MANIFEST_LIST_START => {
                if let Ok(g) = n.cursor("ObjectSpaceManifestListStartFND").exguid() {
                    if g != gosid {
                        warnings.push(
                            WarnKind::SpecMismatch,
                            n.offset,
                            "ObjectSpaceManifestListStartFND.gosid differs from the reference",
                        );
                    }
                }
            }
            // 2.1.6: if more than one, all but the last MUST be ignored.
            fid::REVISION_MANIFEST_LIST_REF => last_ref = n.reference,
            _ => {}
        }
    }
    let Some(rml) = last_ref else {
        return Ok((Vec::new(), Vec::new()));
    };
    let rnodes = read_list(data, rml, log, limits, warnings)?;
    parse_revision_list(data, log, &rnodes, kind, limits, warnings)
}

struct RevBuilder {
    rev: Revision,
    table: Arc<GidTable>,
    building: Option<GidTable>,
    raw_roots: Vec<(u32, u32)>,
}

fn finish(b: RevBuilder, tables: &mut HashMap<ExGuid, Arc<GidTable>>, out: &mut Vec<Revision>) {
    let RevBuilder {
        mut rev,
        table,
        raw_roots,
        ..
    } = b;
    for (role, compact) in raw_roots {
        let o = table.resolve(compact);
        if !o.is_null() {
            rev.roots.push((role, o));
        }
    }
    tables.insert(rev.rid, table);
    out.push(rev);
}

/// Revision manifest list: revisions with their object groups, global identification tables,
/// root references, and label declarations ([MS-ONESTORE] 2.1.9, 2.1.10, 2.1.3).
fn parse_revision_list(
    data: &[u8],
    log: &TxLog,
    nodes: &[FileNode<'_>],
    kind: StoreKind,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<(Vec<Revision>, Labels)> {
    let mut revisions: Vec<Revision> = Vec::new();
    let mut labels: Labels = Vec::new();
    let mut tables: HashMap<ExGuid, Arc<GidTable>> = HashMap::new();
    let mut cur: Option<RevBuilder> = None;
    for n in nodes {
        if revisions.len() > limits.max_revisions_per_space {
            return Err(ReadError::new(
                ReadErrorKind::LimitExceeded(Limit::Revisions),
                n.offset,
                "revision manifest list",
            )
            .clamp_to(data.len()));
        }
        match n.id {
            fid::REVISION_MANIFEST_LIST_START => {}
            fid::REVISION_MANIFEST_START4
            | fid::REVISION_MANIFEST_START6
            | fid::REVISION_MANIFEST_START7 => {
                if let Some(b) = cur.take() {
                    warnings.push(
                        WarnKind::SpecMismatch,
                        n.offset,
                        "revision manifest without RevisionManifestEndFND",
                    );
                    finish(b, &mut tables, &mut revisions);
                }
                let mut c = n.cursor("RevisionManifestStart");
                let rid = c.exguid()?;
                let dependent = c.exguid()?;
                let mut context = ExGuid::NULL;
                let (role, odcs);
                if n.id == fid::REVISION_MANIFEST_START4 {
                    c.skip(8)?; // timeCreation: undefined, ignored (2.5.6)
                    role = c.u32()?;
                    odcs = c.u16()?;
                } else {
                    role = c.u32()?;
                    odcs = c.u16()?;
                    if n.id == fid::REVISION_MANIFEST_START7 {
                        context = c.exguid()?; // gctxid (2.5.8)
                    }
                }
                labels.push((context, role, rid));
                cur = Some(RevBuilder {
                    rev: Revision {
                        rid,
                        dependent,
                        role,
                        context,
                        encrypted: odcs == 0x0002,
                        roots: Vec::new(),
                        objects: Vec::new(),
                    },
                    table: Arc::new(GidTable::default()),
                    building: None,
                    raw_roots: Vec::new(),
                });
            }
            fid::REVISION_MANIFEST_END => {
                if let Some(b) = cur.take() {
                    finish(b, &mut tables, &mut revisions);
                }
            }
            fid::REVISION_ROLE_DECL => {
                let mut c = n.cursor("RevisionRoleDeclarationFND");
                let rid = c.exguid()?;
                let role = c.u32()?;
                labels.push((ExGuid::NULL, role, rid));
            }
            fid::REVISION_ROLE_AND_CONTEXT_DECL => {
                let mut c = n.cursor("RevisionRoleAndContextDeclarationFND");
                let rid = c.exguid()?;
                let role = c.u32()?;
                let ctx = c.exguid()?;
                labels.push((ctx, role, rid));
            }
            _ => {
                if let Some(b) = cur.as_mut() {
                    revision_node(data, log, n, b, &tables, kind, limits, warnings)?;
                } else {
                    warnings.push(
                        WarnKind::SpecMismatch,
                        n.offset,
                        format!("FileNodeID {:#x} outside a revision manifest", n.id),
                    );
                }
            }
        }
    }
    if let Some(b) = cur.take() {
        warnings.push(
            WarnKind::TruncatedFile,
            0,
            "last revision manifest has no RevisionManifestEndFND",
        );
        finish(b, &mut tables, &mut revisions);
    }
    Ok((revisions, labels))
}

#[allow(clippy::too_many_arguments)]
fn revision_node(
    data: &[u8],
    log: &TxLog,
    n: &FileNode<'_>,
    b: &mut RevBuilder,
    tables: &HashMap<ExGuid, Arc<GidTable>>,
    kind: StoreKind,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<()> {
    match n.id {
        fid::OBJECT_DATA_ENCRYPTION_KEY_V2 => b.rev.encrypted = true,
        fid::GLOBAL_ID_TABLE_START | fid::GLOBAL_ID_TABLE_START2 => {
            b.building = Some(GidTable::default());
        }
        fid::GLOBAL_ID_TABLE_ENTRY | fid::GLOBAL_ID_TABLE_ENTRY2 | fid::GLOBAL_ID_TABLE_ENTRY3 => {
            let dep = tables.get(&b.rev.dependent).cloned();
            if let Some(t) = b.building.as_mut() {
                global_id_entry(n, t, dep.as_deref(), warnings)?;
            }
        }
        fid::GLOBAL_ID_TABLE_END => {
            if let Some(t) = b.building.take() {
                b.table = Arc::new(t);
            }
        }
        fid::ROOT_OBJECT_REF3 => {
            let mut c = n.cursor("RootObjectReference3FND");
            let o = c.exguid()?;
            let role = c.u32()?;
            b.rev.roots.push((role, o));
        }
        fid::ROOT_OBJECT_REF2 => {
            // The CompactID resolves through the table that follows; keep it raw until then.
            let mut c = n.cursor("RootObjectReference2FNDX");
            let compact = c.u32()?;
            let role = c.u32()?;
            b.raw_roots.push((role, compact));
        }
        fid::OBJECT_GROUP_LIST_REF => {
            let Some(r) = n.reference else {
                return Ok(());
            };
            let nodes = read_list(data, r, log, limits, warnings)?;
            let mut table = Arc::new(GidTable::default());
            let mut building: Option<GidTable> = None;
            let dep = tables.get(&b.rev.dependent).cloned();
            for gn in &nodes {
                match gn.id {
                    fid::OBJECT_GROUP_START | fid::OBJECT_GROUP_END => {}
                    fid::GLOBAL_ID_TABLE_START | fid::GLOBAL_ID_TABLE_START2 => {
                        building = Some(GidTable::default());
                    }
                    fid::GLOBAL_ID_TABLE_ENTRY
                    | fid::GLOBAL_ID_TABLE_ENTRY2
                    | fid::GLOBAL_ID_TABLE_ENTRY3 => {
                        if let Some(t) = building.as_mut() {
                            global_id_entry(gn, t, dep.as_deref(), warnings)?;
                        }
                    }
                    fid::GLOBAL_ID_TABLE_END => {
                        if let Some(t) = building.take() {
                            table = Arc::new(t);
                        }
                    }
                    _ => {
                        if let Some(d) = object_decl(gn, &table, kind, limits, warnings)? {
                            b.rev.objects.push(d);
                        }
                    }
                }
                check_object_count(b, limits, data.len(), gn.offset)?;
            }
        }
        fid::OBJECT_INFO_DEPENDENCY_OVERRIDES | fid::DATA_SIGNATURE_GROUP_DEF => {}
        _ => {
            let table = b.table.clone();
            if let Some(d) = object_decl(n, &table, kind, limits, warnings)? {
                b.rev.objects.push(d);
                check_object_count(b, limits, data.len(), n.offset)?;
            }
        }
    }
    Ok(())
}

fn check_object_count(b: &RevBuilder, limits: &Limits, len: usize, off: u64) -> Result<()> {
    if b.rev.objects.len() > limits.max_objects_per_revision {
        return Err(ReadError::new(
            ReadErrorKind::LimitExceeded(Limit::Objects),
            off,
            "object group",
        )
        .clamp_to(len));
    }
    Ok(())
}

/// GlobalIdTableEntryFNDX, GlobalIdTableEntry2FNDX, GlobalIdTableEntry3FNDX ([MS-ONESTORE]
/// 2.5.10 to 2.5.12). The last two copy entries from the dependency revision's table.
fn global_id_entry(
    n: &FileNode<'_>,
    t: &mut GidTable,
    dep: Option<&GidTable>,
    warnings: &mut Warnings,
) -> Result<()> {
    let mut c = n.cursor("GlobalIdTableEntry");
    match n.id {
        fid::GLOBAL_ID_TABLE_ENTRY => {
            let index = c.u32()?;
            let guid = c.guid()?;
            t.insert(index, guid);
        }
        fid::GLOBAL_ID_TABLE_ENTRY2 => {
            let from = c.u32()?;
            let to = c.u32()?;
            match dep.and_then(|d| d.get(from)) {
                Some(g) => t.insert(to, g),
                None => warnings.push(
                    WarnKind::DanglingObjectReference,
                    n.offset,
                    "GlobalIdTableEntry2FNDX refers to a missing entry",
                ),
            }
        }
        _ => {
            let from = c.u32()?;
            let count = c.u32()?;
            let to = c.u32()?;
            for i in 0..count.min(0x00FF_FFFF) {
                match dep.and_then(|d| d.get(from.wrapping_add(i))) {
                    Some(g) => t.insert(to.wrapping_add(i), g),
                    None => {
                        warnings.push(
                            WarnKind::DanglingObjectReference,
                            n.offset,
                            "GlobalIdTableEntry3FNDX refers to a missing entry",
                        );
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

/// StringInStorageBuffer ([MS-ONESTORE] 2.2.3): a character count and UTF-16 characters.
fn read_storage_string(
    c: &mut Cur<'_>,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<String> {
    let cch = c.u32()? as usize;
    if cch > limits.max_string_chars {
        return Err(c.err(ReadErrorKind::LimitExceeded(Limit::StringLength)));
    }
    let bytes = c.take(cch.checked_mul(2).ok_or_else(|| c.eof())?)?;
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|b| crate::cursor::le_uint(b) as u16)
        .collect();
    Ok(decode_units(&units, warnings))
}

/// Decode an object declaration FileNode, or `None` for other node types.
fn object_decl(
    n: &FileNode<'_>,
    table: &Arc<GidTable>,
    kind: StoreKind,
    limits: &Limits,
    warnings: &mut Warnings,
) -> Result<Option<ObjDecl>> {
    let refs = RefMap::Table(table.clone());
    let prop = |blob: Fcr, oid: ExGuid, jcid: Option<u32>| ObjDecl {
        oid,
        jcid,
        body: DeclBody::Prop {
            blob: Blob::Range(blob),
            refs: refs.clone(),
        },
        offset: n.offset,
    };
    let mut c = n.cursor("ObjectDeclaration");
    let d = match n.id {
        fid::OBJECT_DECL2_REF_COUNT
        | fid::OBJECT_DECL2_LARGE_REF_COUNT
        | fid::READ_ONLY_OBJECT_DECL2
        | fid::READ_ONLY_OBJECT_DECL2_LARGE => {
            let Some(r) = n.reference else {
                return Ok(None);
            };
            let oid = table.resolve(c.u32()?);
            let jcid = c.u32()?; // ObjectDeclaration2Body (2.6.16)
            prop(r, oid, Some(jcid))
        }
        fid::OBJECT_DECL_WITH_REF_COUNT | fid::OBJECT_DECL_WITH_REF_COUNT2 => {
            let Some(r) = n.reference else {
                return Ok(None);
            };
            let oid = table.resolve(c.u32()?);
            // ObjectDeclarationWithRefCountBody (2.6.15): jci is the low 10 bits; the other
            // JCID fields are implied (2.1.5): a property set.
            let jci = u32::from(c.u16()?) & 0x3FF;
            prop(r, oid, Some(jci | JCID_IS_PROPERTY_SET))
        }
        fid::OBJECT_REVISION_WITH_REF_COUNT | fid::OBJECT_REVISION_WITH_REF_COUNT2 => {
            let Some(r) = n.reference else {
                return Ok(None);
            };
            let oid = table.resolve(c.u32()?);
            // A revision keeps the JCID of the object (2.1.5).
            prop(r, oid, None)
        }
        fid::OBJECT_DECL_FILE_DATA3 | fid::OBJECT_DECL_FILE_DATA3_LARGE => {
            let oid = table.resolve(c.u32()?);
            let jcid = c.u32()?;
            if n.id == fid::OBJECT_DECL_FILE_DATA3 {
                c.skip(1)?;
            } else {
                c.skip(4)?;
            }
            let reference = read_storage_string(&mut c, limits, warnings)?;
            let extension = read_storage_string(&mut c, limits, warnings)?;
            ObjDecl {
                oid,
                jcid: Some(jcid),
                body: DeclBody::File {
                    reference,
                    extension,
                    bytes: None,
                },
                offset: n.offset,
            }
        }
        _ => {
            let _ = kind;
            return Ok(None);
        }
    };
    Ok(Some(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fdso_bytes(data: &[u8], pad: usize) -> Vec<u8> {
        let mut obj = GUID_FDSO_HEADER.0.to_vec();
        obj.extend_from_slice(&(data.len() as u64).to_le_bytes());
        obj.extend_from_slice(&[0u8; 12]);
        obj.extend_from_slice(data);
        obj.extend(std::iter::repeat_n(0u8, pad));
        obj.extend_from_slice(&GUID_FDSO_FOOTER.0);
        obj
    }

    #[test]
    fn file_data_store_object_padding_counts_the_header() {
        // Observed in a real file: 36 header bytes, the data, and padding that makes the whole
        // object a multiple of 8 bytes, then the footer. A length of 761473 (1 mod 8) has 3
        // bytes of padding, not 7.
        let limits = Limits::default();
        for len in 0..40usize {
            let data: Vec<u8> = (0..len).map(|i| i as u8).collect();
            let whole = (8 - (36 + len) % 8) % 8;
            for (pad, ok) in [(whole, true), ((8 - len % 8) % 8, true)] {
                let obj = fdso_bytes(&data, pad);
                let fcr = Fcr {
                    stp: 0,
                    cb: obj.len() as u64,
                };
                let got = read_fdso(&obj, fcr, &limits);
                assert_eq!(got.is_ok(), ok, "len {len} pad {pad}");
                assert_eq!(got.unwrap_or_default(), &data[..]);
            }
        }
        // A footer that is not there is an error.
        let mut obj = fdso_bytes(b"abc", 1);
        let n = obj.len();
        obj[n - 1] ^= 0xFF;
        let fcr = Fcr {
            stp: 0,
            cb: n as u64,
        };
        assert!(read_fdso(&obj, fcr, &limits).is_err());
    }

    #[test]
    fn compact_id_resolution() {
        let mut t = GidTable::default();
        let g = Guid([7; 16]);
        t.insert(5, g);
        assert_eq!(t.resolve(0), ExGuid::NULL);
        // n = 3 in the low byte, guidIndex 5 in the high 24 bits.
        let e = t.resolve((5 << 8) | 3);
        assert_eq!(e, ExGuid::new(g, 3));
        assert_eq!(t.resolve((9 << 8) | 1), ExGuid::NULL);
        // An entry at index 0 is a real entry, but CompactID 0 is still the null object.
        t.insert(0, Guid([3; 16]));
        assert_eq!(t.resolve(0), ExGuid::NULL);
        assert_eq!(t.resolve(1), ExGuid::new(Guid([3; 16]), 1));
    }

    #[test]
    fn mapped_refs_skip_nulls() {
        let m = MappedRefs {
            oids: vec![ExGuid::new(Guid([1; 16]), 1), ExGuid::new(Guid([2; 16]), 2)],
            ..MappedRefs::default()
        };
        let r = RefMap::Mapped(Arc::new(m));
        let out = r.resolve_all(Stream::Oids, &[9, 0, 8]);
        assert_eq!(out[0].n, 1);
        assert!(out[1].is_null());
        assert_eq!(out[2].n, 2);
    }
}
