//! The revision store file layout writer (desktop layout): header, file node lists, transaction
//! log, object spaces, revisions, object groups, property sets, and the file data store.
//!
//! [MS-ONESTORE] 2.3 (header, transaction log), 2.4 (file node lists), 2.1 (object spaces,
//! revisions, object groups), 2.5 (file node types), 2.6 (property sets, file data objects).
//! One call writes one whole file with exactly one committed transaction.
//! docs/onenote-write.md section 1.

use super::crc::CrcKind;
use super::ids::IdSource;
use super::md5::md5;
use super::{WriteError, WriteResult};
use crate::guid::{ExGuid, Guid};
use crate::header::{
    FFV_ONE, FFV_ONETOC2, GUID_FILE_FORMAT, GUID_FILE_TYPE_ONE, GUID_FILE_TYPE_ONETOC2,
};
use crate::nodelist::{fid, FRAGMENT_FOOTER, FRAGMENT_MAGIC};
use crate::pid::jcid;
use crate::propset::{Prop, PropSet, PropValue};
use crate::store::{GUID_FDSO_FOOTER, GUID_FDSO_HEADER};
use std::collections::HashMap;
use std::sync::Arc;

/// Largest file the writer produces (a safety bound, not a format limit).
pub const MAX_FILE: usize = 1 << 31;
/// Largest property set the writer encodes.
const MAX_PROPSET: usize = 1 << 28;
/// The build number OneNote stores in `bnCreated` and the three other build number fields
/// (observed: the same value in every sample).
const BUILD_NUMBER: u32 = 0x3AB9_0916;
/// Where OneNote puts the root file node list and the transaction log, and how much room it
/// reserves for them and for the other lists (observed in every sample).
const ROOT_AT: u64 = 1024;
const ROOT_SIZE: usize = 1024;
const TXLOG_AT: u64 = 2048;
const TXLOG_MIN: usize = 2408;
const CONT_FRAGMENT: usize = 1024;
const MANIFEST_LIST_SIZE: usize = 288;
const HASHED_LIST_SIZE: usize = 1024;
/// JCID.IsReadOnly ([MS-ONESTORE] 2.6.14): such objects use the 0x0C4 and 0x0C5 declarations.
const JCID_READ_ONLY: u32 = 0x0010_0000;

/// Which file layout is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Section,
    Toc,
}

/// What an object holds.
#[derive(Debug, Clone)]
pub enum ObjBody {
    Props(PropSet),
    /// A file data object: bytes in the file data store ([MS-ONESTORE] 2.6.13, 2.5.27).
    File {
        guid: Guid,
        extension: String,
        data: Arc<Vec<u8>>,
    },
}

#[derive(Debug, Clone)]
pub struct ObjOut {
    pub oid: ExGuid,
    /// JCID with its flag bits ([MS-ONESTORE] 2.6.14), as in `pid::jcid`.
    pub jcid: u32,
    pub body: ObjBody,
}

/// One object space with its single revision.
#[derive(Debug, Clone)]
pub struct SpaceOut {
    pub gosid: ExGuid,
    pub rid: ExGuid,
    /// (role, root object).
    pub roots: Vec<(u32, ExGuid)>,
    pub objects: Vec<ObjOut>,
}

#[derive(Debug, Clone)]
pub struct FileOut {
    pub kind: Kind,
    pub guid_file: Guid,
    pub root_space: ExGuid,
    pub spaces: Vec<SpaceOut>,
}

// ----- byte helpers -----

#[derive(Default)]
pub(crate) struct Bw(pub Vec<u8>);

impl Bw {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn bytes(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }
    pub fn guid(&mut self, g: Guid) {
        self.0.extend_from_slice(&g.0);
    }
    pub fn exguid(&mut self, e: ExGuid) {
        self.guid(e.guid);
        self.u32(e.n);
    }
    pub fn zeros(&mut self, n: usize) {
        self.0.resize(self.0.len() + n, 0);
    }
    pub fn pad_to(&mut self, multiple: usize) {
        let r = self.0.len() % multiple;
        if r != 0 {
            self.zeros(multiple - r);
        }
    }
}

// ----- file nodes -----

/// How a node's FileNodeChunkReference is written.
#[derive(Debug, Clone, Copy)]
enum Ref {
    None,
    Nil,
    At(u64, u64),
}

struct Node {
    id: u16,
    base: u8,
    r: Ref,
    data: Vec<u8>,
}

impl Node {
    fn plain(id: u16, data: Vec<u8>) -> Node {
        Node {
            id,
            base: 0,
            r: Ref::None,
            data,
        }
    }
    fn data_ref(id: u16, stp: u64, cb: u64, data: Vec<u8>) -> Node {
        Node {
            id,
            base: 1,
            r: Ref::At(stp, cb),
            data,
        }
    }
    fn list_ref(id: u16, stp: u64, cb: u64, data: Vec<u8>) -> Node {
        Node {
            id,
            base: 2,
            r: Ref::At(stp, cb),
            data,
        }
    }

    /// [MS-ONESTORE] 2.4.3 (header bits) and 2.2.4.2 (compressed references).
    fn encode(&self) -> WriteResult<Vec<u8>> {
        let mut refb = Bw::default();
        let (sf, cf) = match self.r {
            // Observed: OneNote writes StpFormat 1 in nodes without a reference (the spec says
            // the field is ignored there), and 0 in the chunk terminator.
            Ref::None => (u32::from(self.id != fid::CHUNK_TERMINATOR), 0u32),
            Ref::Nil => {
                refb.u64(u64::MAX);
                refb.u8(0);
                (0, 2)
            }
            Ref::At(stp, cb) => {
                let sf = if stp % 8 == 0 && stp / 8 <= 0xFFFF {
                    refb.u16((stp / 8) as u16);
                    2
                } else if stp % 8 == 0 && stp / 8 <= u64::from(u32::MAX) {
                    refb.u32((stp / 8) as u32);
                    3
                } else if stp <= u64::from(u32::MAX) {
                    refb.u32(stp as u32);
                    1
                } else {
                    refb.u64(stp);
                    0
                };
                let cf = if cb % 8 == 0 && cb / 8 <= 0xFF {
                    refb.u8((cb / 8) as u8);
                    2
                } else if cb % 8 == 0 && cb / 8 <= 0xFFFF {
                    refb.u16((cb / 8) as u16);
                    3
                } else if cb <= u64::from(u32::MAX) {
                    refb.u32(cb as u32);
                    0
                } else {
                    refb.u64(cb);
                    1
                };
                (sf, cf)
            }
        };
        let size = 4 + refb.0.len() + self.data.len();
        if size > 0x1FFF {
            return Err(WriteError::TooLarge("file node"));
        }
        let header: u32 = u32::from(self.id)
            | ((size as u32) << 10)
            | (sf << 23)
            | (cf << 25)
            | (u32::from(self.base) << 27)
            | (1 << 31);
        let mut w = Bw::default();
        w.u32(header);
        w.bytes(&refb.0);
        w.bytes(&self.data);
        Ok(w.0)
    }
}

// ----- the file builder -----

struct Builder {
    buf: Vec<u8>,
    txn: Vec<(u32, u32)>,
    next_list: u32,
}

impl Builder {
    fn align(&mut self) {
        let r = self.buf.len() % 8;
        if r != 0 {
            self.buf.resize(self.buf.len() + 8 - r, 0);
        }
    }

    fn check(&self) -> WriteResult<()> {
        if self.buf.len() > MAX_FILE {
            return Err(WriteError::TooLarge("file"));
        }
        Ok(())
    }

    /// Append a block at an 8 byte boundary and return its reference.
    fn chunk(&mut self, data: &[u8]) -> WriteResult<(u64, u64)> {
        self.align();
        let stp = self.buf.len() as u64;
        self.buf.extend_from_slice(data);
        self.check()?;
        Ok((stp, data.len() as u64))
    }

    fn new_list_id(&mut self) -> u32 {
        let id = self.next_list;
        self.next_list += 1;
        id
    }

    /// One file node list ([MS-ONESTORE] 2.4.1, 2.4.2).
    ///
    /// `min_first` is the size OneNote reserves for the first fragment (observed: 1024 for the
    /// root list and the hashed chunk list, 288 for object space and revision manifest lists);
    /// zero means "exactly as big as the nodes need". When the nodes do not fit, the fragment
    /// ends with a chunk terminator and a reference to the next fragment (observed: 1024 bytes
    /// each). `at` places the first fragment at a reserved offset. The body of every fragment
    /// is padded with zeros to its size.
    fn list_with(
        &mut self,
        id: u32,
        nodes: &[Node],
        min_first: usize,
        at: Option<u64>,
    ) -> WriteResult<(u64, u64)> {
        let enc: Vec<Vec<u8>> = nodes
            .iter()
            .map(Node::encode)
            .collect::<WriteResult<Vec<_>>>()?;
        let round8 = |n: usize| n.div_ceil(8) * 8;
        let total: usize = enc.iter().map(Vec::len).sum();
        let largest = enc.iter().map(Vec::len).max().unwrap_or(0);
        let exact = round8(36 + total);
        // Plan the fragments: (size, node range).
        let mut plan: Vec<(usize, usize, usize)> = Vec::new();
        let mut i = 0usize;
        loop {
            let first = plan.is_empty();
            let mut size = if first {
                if min_first == 0 {
                    exact
                } else {
                    min_first
                }
            } else {
                CONT_FRAGMENT
            };
            let rest: usize = enc.get(i..).unwrap_or(&[]).iter().map(Vec::len).sum();
            if rest + 36 <= size {
                plan.push((size, i, enc.len()));
                break;
            }
            if min_first == 0 && first {
                size = exact;
                plan.push((size, i, enc.len()));
                break;
            }
            // Room for the nodes plus a chunk terminator (4 bytes).
            size = size.max(round8(36 + 4 + largest));
            let cap = size - 36 - 4;
            let mut used = 0usize;
            let mut j = i;
            while let Some(n) = enc.get(j) {
                if used + n.len() > cap {
                    break;
                }
                used += n.len();
                j += 1;
            }
            plan.push((size, i, j));
            i = j;
            if plan.len() > 100_000 {
                return Err(WriteError::TooLarge("file node list"));
            }
        }
        // Positions: the first fragment at `at` or appended, the others after it.
        let first_pos = match at {
            Some(a) => a,
            None => {
                self.align();
                self.buf.len() as u64
            }
        };
        let mut pos: Vec<u64> = Vec::with_capacity(plan.len());
        let mut next_free = if at.is_some() {
            self.align();
            self.buf.len() as u64
        } else {
            first_pos + plan.first().map_or(0, |p| p.0) as u64
        };
        for (k, (size, _, _)) in plan.iter().enumerate() {
            if k == 0 {
                pos.push(first_pos);
            } else {
                pos.push(next_free);
                next_free += *size as u64;
            }
        }
        let end = pos
            .iter()
            .zip(plan.iter())
            .map(|(p, (s, _, _))| p + *s as u64)
            .max()
            .unwrap_or(0) as usize;
        if self.buf.len() < end {
            self.buf.resize(end, 0);
        }
        self.check()?;
        for (k, (size, from, to)) in plan.iter().enumerate() {
            let mut f = Bw::default();
            f.u64(FRAGMENT_MAGIC);
            f.u32(id);
            f.u32(k as u32);
            for n in enc.get(*from..*to).unwrap_or(&[]) {
                f.bytes(n);
            }
            let last = k + 1 == plan.len();
            if !last {
                // The chunk terminator closes a fragment that continues.
                let t = Node::plain(fid::CHUNK_TERMINATOR, Vec::new()).encode()?;
                f.bytes(&t);
            }
            let body_end = size - 20;
            if f.0.len() > body_end {
                return Err(WriteError::Invalid(
                    "file node list fragment overflow".into(),
                ));
            }
            f.zeros(body_end - f.0.len());
            if last {
                f.u64(u64::MAX);
                f.u32(0);
            } else {
                let np = pos.get(k + 1).copied().unwrap_or(0);
                let ns = plan.get(k + 1).map_or(0, |p| p.0);
                f.u64(np);
                f.u32(ns as u32);
            }
            f.u64(FRAGMENT_FOOTER);
            let at = pos.get(k).copied().unwrap_or(0) as usize;
            let dst = self
                .buf
                .get_mut(at..at + f.0.len())
                .ok_or_else(|| WriteError::Invalid("fragment position".into()))?;
            dst.copy_from_slice(&f.0);
        }
        self.txn.push((id, nodes.len() as u32));
        Ok((first_pos, plan.first().map_or(0, |p| p.0) as u64))
    }

    fn list(&mut self, id: u32, nodes: &[Node]) -> WriteResult<(u64, u64)> {
        self.list_with(id, nodes, 0, None)
    }
}

// ----- property sets -----

fn ty_of(v: &PropValue) -> u32 {
    match v {
        PropValue::NoData => 0x1,
        PropValue::Bool(_) => 0x2,
        PropValue::U8(_) => 0x3,
        PropValue::U16(_) => 0x4,
        PropValue::U32(_) => 0x5,
        PropValue::U64(_) => 0x6,
        PropValue::Bytes(_) => 0x7,
        PropValue::Oid(_) => 0x8,
        PropValue::Oids(_) => 0x9,
        PropValue::Osid(_) => 0xA,
        PropValue::Osids(_) => 0xB,
        PropValue::Context(_) => 0xC,
        PropValue::Contexts(_) => 0xD,
        PropValue::Array(_) => 0x10,
        PropValue::Set(_) => 0x11,
    }
}

#[derive(Default)]
struct Streams {
    oids: Vec<ExGuid>,
    osids: Vec<ExGuid>,
    ctxs: Vec<ExGuid>,
}

/// The references of a property set in the order the reader consumes them
/// ([MS-ONESTORE] 2.6.1).
fn collect(ps: &PropSet, s: &mut Streams) {
    for p in &ps.props {
        match &p.value {
            PropValue::Oid(o) => s.oids.push(*o),
            PropValue::Oids(v) => s.oids.extend(v.iter().copied()),
            PropValue::Osid(o) => s.osids.push(*o),
            PropValue::Osids(v) => s.osids.extend(v.iter().copied()),
            PropValue::Context(o) => s.ctxs.push(*o),
            PropValue::Contexts(v) => s.ctxs.extend(v.iter().copied()),
            PropValue::Array(sets) => sets.iter().for_each(|c| collect(c, s)),
            PropValue::Set(c) => collect(c, s),
            _ => {}
        }
    }
}

fn write_set(ps: &PropSet, w: &mut Bw) -> WriteResult<()> {
    if ps.props.len() > 0xFFFF {
        return Err(WriteError::TooLarge("property count"));
    }
    w.u16(ps.props.len() as u16);
    for p in &ps.props {
        let ty = ty_of(&p.value);
        let mut prid = (p.id & 0x03FF_FFFF) | (ty << 26);
        if let PropValue::Bool(true) = p.value {
            prid |= 1 << 31;
        }
        w.u32(prid);
    }
    for p in &ps.props {
        match &p.value {
            PropValue::NoData | PropValue::Bool(_) => {}
            PropValue::U8(v) => w.u8(*v),
            PropValue::U16(v) => w.u16(*v),
            PropValue::U32(v) => w.u32(*v),
            PropValue::U64(v) => w.u64(*v),
            PropValue::Bytes(b) => {
                if b.len() >= 0x4000_0000 {
                    return Err(WriteError::TooLarge("property data"));
                }
                w.u32(b.len() as u32);
                w.bytes(b);
            }
            PropValue::Oid(_) | PropValue::Osid(_) | PropValue::Context(_) => {}
            PropValue::Oids(v) | PropValue::Osids(v) | PropValue::Contexts(v) => {
                w.u32(v.len() as u32);
            }
            PropValue::Array(sets) => {
                w.u32(sets.len() as u32);
                if !sets.is_empty() {
                    w.u32(0x11 << 26);
                    for s in sets {
                        write_set(s, w)?;
                    }
                }
            }
            PropValue::Set(s) => write_set(s, w)?,
        }
        if w.0.len() > MAX_PROPSET {
            return Err(WriteError::TooLarge("property set"));
        }
    }
    Ok(())
}

/// ObjectSpaceObjectPropSet ([MS-ONESTORE] 2.6.1): the reference streams, the property set, and
/// padding to 8 bytes. `compact` turns an object id into a CompactID of the group's table.
pub fn encode_propset(
    ps: &PropSet,
    compact: &mut dyn FnMut(ExGuid) -> u32,
) -> WriteResult<Vec<u8>> {
    let mut s = Streams::default();
    collect(ps, &mut s);
    let mut w = Bw::default();
    let has_ctx = !s.ctxs.is_empty();
    let has_osid = !s.osids.is_empty() || has_ctx;
    let mut h = s.oids.len() as u32 & 0x00FF_FFFF;
    if has_ctx {
        h |= 1 << 30;
    }
    if !has_osid {
        h |= 1 << 31;
    }
    w.u32(h);
    for o in &s.oids {
        w.u32(compact(*o));
    }
    if has_osid {
        let mut h = s.osids.len() as u32 & 0x00FF_FFFF;
        if has_ctx {
            h |= 1 << 30;
        }
        w.u32(h);
        for o in &s.osids {
            w.u32(compact(*o));
        }
        if has_ctx {
            w.u32(s.ctxs.len() as u32 & 0x00FF_FFFF);
            for o in &s.ctxs {
                w.u32(compact(*o));
            }
        }
    }
    write_set(ps, &mut w)?;
    w.pad_to(8);
    Ok(w.0)
}

/// The CompactID table of one object group ([MS-ONESTORE] 2.1.3, 2.2.2).
#[derive(Default)]
struct Gid {
    index: HashMap<Guid, u32>,
    order: Vec<Guid>,
}

impl Gid {
    fn compact(&mut self, o: ExGuid) -> u32 {
        if o.is_null() {
            return 0;
        }
        let next = self.order.len() as u32;
        let idx = *self.index.entry(o.guid).or_insert_with(|| next);
        if idx == next {
            self.order.push(o.guid);
        }
        (idx << 8) | (o.n & 0xFF)
    }
}

fn count_refs(objects: &[ObjOut], roots: &[(u32, ExGuid)]) -> HashMap<ExGuid, u32> {
    fn walk(ps: &PropSet, m: &mut HashMap<ExGuid, u32>) {
        for p in &ps.props {
            match &p.value {
                PropValue::Oid(o) => *m.entry(*o).or_default() += 1,
                PropValue::Oids(v) => v.iter().for_each(|o| *m.entry(*o).or_default() += 1),
                PropValue::Array(sets) => sets.iter().for_each(|s| walk(s, m)),
                PropValue::Set(s) => walk(s, m),
                _ => {}
            }
        }
    }
    let mut m: HashMap<ExGuid, u32> = HashMap::new();
    for o in objects {
        if let ObjBody::Props(ps) = &o.body {
            walk(ps, &mut m);
        }
    }
    for (_, r) in roots {
        *m.entry(*r).or_default() += 1;
    }
    m
}

fn has_refs(ps: &PropSet) -> (bool, bool) {
    let mut s = Streams::default();
    collect(ps, &mut s);
    (
        !s.oids.is_empty(),
        !s.osids.is_empty() || !s.ctxs.is_empty(),
    )
}

fn storage_string(w: &mut Bw, s: &str) {
    let units: Vec<u16> = s.encode_utf16().collect();
    w.u32(units.len() as u32);
    for u in units {
        w.u16(u);
    }
}

// ----- the whole file -----

/// Write a whole file: one transaction, all lists committed.
pub fn build(file: &FileOut, ids: &mut IdSource) -> WriteResult<Vec<u8>> {
    let crc = match file.kind {
        Kind::Section => CrcKind::Zlib,
        Kind::Toc => CrcKind::Mso,
    };
    // The lists of the file: the root list, three per object space, the file data store list
    // and the hashed chunk list. The transaction log is reserved at its observed place with
    // the observed size (more when the lists need more entries).
    let has_file_data = file.spaces.iter().any(|s| {
        s.objects
            .iter()
            .any(|o| matches!(o.body, ObjBody::File { .. }))
    });
    let has_read_only = file.kind == Kind::Section
        && file.spaces.iter().any(|s| {
            s.objects
                .iter()
                .any(|o| matches!(o.body, ObjBody::Props(_)) && o.jcid & JCID_READ_ONLY != 0)
        });
    let n_lists =
        1 + 3 * file.spaces.len() + usize::from(has_file_data) + usize::from(has_read_only);
    let txlog_size = (8 * (n_lists + 1) + 12).max(TXLOG_MIN).div_ceil(8) * 8;
    let reserved = TXLOG_AT as usize + txlog_size;
    let mut b = Builder {
        buf: vec![0u8; reserved],
        txn: Vec::new(),
        next_list: 0x11,
    };
    let mut space_refs: Vec<(ExGuid, (u64, u64))> = Vec::new();
    let mut fds: Vec<(Guid, (u64, u64))> = Vec::new();
    let mut hashed: Vec<(u64, u64, [u8; 16])> = Vec::new();
    for sp in &file.spaces {
        let r = match file.kind {
            Kind::Section => write_space_one(&mut b, sp, ids, &mut fds, &mut hashed)?,
            Kind::Toc => write_space_toc(&mut b, sp, ids, crc)?,
        };
        space_refs.push((sp.gosid, r));
    }
    // The hashed chunk list: one descriptor per read-only object chunk ([MS-ONESTORE] 2.3.4).
    let mut hashed_ref: Option<(u64, u64)> = None;
    if !hashed.is_empty() {
        let nodes: Vec<Node> = hashed
            .iter()
            .map(|(stp, cb, h)| {
                Node::data_ref(fid::HASHED_CHUNK_DESCRIPTOR2, *stp, *cb, h.to_vec())
            })
            .collect();
        let id = b.new_list_id();
        hashed_ref = Some(b.list_with(id, &nodes, HASHED_LIST_SIZE, None)?);
    }
    // The file data store list.
    let mut fds_ref = None;
    if !fds.is_empty() {
        let mut nodes = Vec::new();
        for (g, (stp, cb)) in &fds {
            nodes.push(Node::data_ref(
                fid::FILE_DATA_STORE_OBJECT_REF,
                *stp,
                *cb,
                g.0.to_vec(),
            ));
        }
        let id = b.new_list_id();
        fds_ref = Some(b.list(id, &nodes)?);
    }
    // The root list (id 0x10): the root object space first, as OneNote lays it out.
    let mut nodes = Vec::new();
    let Some((rg, (rstp, rcb))) = space_refs.iter().find(|(g, _)| *g == file.root_space) else {
        return Err(WriteError::Invalid(
            "the root object space is not among the spaces".into(),
        ));
    };
    let mut d = Bw::default();
    d.exguid(*rg);
    nodes.push(Node::list_ref(
        fid::OBJECT_SPACE_MANIFEST_LIST_REF,
        *rstp,
        *rcb,
        d.0.clone(),
    ));
    nodes.push(Node::plain(fid::OBJECT_SPACE_MANIFEST_ROOT, d.0));
    for (g, (stp, cb)) in space_refs.iter().filter(|(g, _)| *g != file.root_space) {
        let mut d = Bw::default();
        d.exguid(*g);
        nodes.push(Node::list_ref(
            fid::OBJECT_SPACE_MANIFEST_LIST_REF,
            *stp,
            *cb,
            d.0,
        ));
    }
    if let Some((stp, cb)) = fds_ref {
        nodes.push(Node::list_ref(
            fid::FILE_DATA_STORE_LIST_REF,
            stp,
            cb,
            Vec::new(),
        ));
    }
    let root = b.list_with(0x10, &nodes, ROOT_SIZE, Some(ROOT_AT))?;
    // The transaction log: one transaction (2.3.3).
    let mut entries = Bw::default();
    let mut txn = b.txn.clone();
    txn.sort_unstable();
    for (id, n) in &txn {
        entries.u32(*id);
        entries.u32(*n);
    }
    let sentinel = crc.compute(&entries.0);
    entries.u32(1);
    entries.u32(sentinel);
    let mut log = entries.0;
    if log.len() + 12 > txlog_size {
        return Err(WriteError::Invalid("transaction log overflow".into()));
    }
    log.resize(txlog_size, 0);
    b.buf
        .get_mut(TXLOG_AT as usize..TXLOG_AT as usize + txlog_size)
        .ok_or_else(|| WriteError::Invalid("transaction log position".into()))?
        .copy_from_slice(&log);
    let log_ref = (TXLOG_AT, txlog_size as u64);
    b.align();
    let total = b.buf.len() as u64;
    // The header (2.3.1).
    let mut h = Bw::default();
    let (ft, ffv) = match file.kind {
        Kind::Section => (GUID_FILE_TYPE_ONE, FFV_ONE),
        Kind::Toc => (GUID_FILE_TYPE_ONETOC2, FFV_ONETOC2),
    };
    h.guid(ft);
    h.guid(file.guid_file);
    h.zeros(16); // guidLegacyFileVersion
    h.guid(GUID_FILE_FORMAT);
    for _ in 0..4 {
        h.u32(ffv);
    }
    h.u32(0); // fcrLegacyFreeChunkList: fcrZero
    h.u32(0);
    h.u32(u32::MAX); // fcrLegacyTransactionLog: fcrNil
    h.u32(0);
    h.u32(1); // cTransactionsInLog
    h.u32(0); // cbLegacyExpectedFileLength
    h.zeros(8); // rgbPlaceholder
    h.u32(u32::MAX); // fcrLegacyFileNodeListRoot: fcrNil
    h.u32(0);
    h.u32(0); // cbLegacyFreeSpaceInFreeChunkList
    h.u32(0); // flags
    h.zeros(16); // guidAncestor
    h.u32(0); // crcName
              // fcrHashedChunkList: the list, or fcrNil when there is none (observed in a table of contents).
    match hashed_ref {
        Some((stp, cb)) => {
            h.u64(stp);
            h.u32(cb as u32);
        }
        None => {
            h.u64(u64::MAX);
            h.u32(0);
        }
    }
    h.u64(log_ref.0);
    h.u32(log_ref.1 as u32);
    h.u64(root.0);
    h.u32(root.1 as u32);
    h.u64(u64::MAX); // fcrFreeChunkList: fcrNil
    h.u32(0);
    h.u64(total);
    h.u64(0); // cbFreeSpaceInFreeChunkList
    h.guid(ids.guid()); // guidFileVersion
    h.u64(1); // nFileVersionGeneration
    h.guid(ids.guid()); // guidDenyReadFileVersion
    h.u32(0); // grfDebugLogFlags
    h.u64(0);
    h.u32(0); // fcrDebugLogReference
    h.u64(0);
    h.u32(0); // fcrAllocVerificationFreeChunkList
    for _ in 0..4 {
        h.u32(BUILD_NUMBER);
    }
    let hl = h.0.len();
    if hl > 1024 {
        return Err(WriteError::Invalid("header too large".into()));
    }
    b.buf
        .get_mut(..hl)
        .ok_or_else(|| WriteError::Invalid("header".into()))?
        .copy_from_slice(&h.0);
    Ok(b.buf)
}

/// Write the object space manifest list of a section object space and everything under it.
/// Returns the reference of the manifest list.
fn write_space_one(
    b: &mut Builder,
    sp: &SpaceOut,
    ids: &mut IdSource,
    fds: &mut Vec<(Guid, (u64, u64))>,
    hashed: &mut Vec<(u64, u64, [u8; 16])>,
) -> WriteResult<(u64, u64)> {
    // The object group: one group holds every object of the revision.
    let group_id = ExGuid::new(ids.guid(), 1);
    let sig = ExGuid::new(ids.guid(), 1);
    let refs = count_refs(&sp.objects, &sp.roots);
    let mut gid = Gid::default();
    let mut decls: Vec<Node> = Vec::new();
    let mut crc_data = Bw::default();
    for o in &sp.objects {
        let oc = gid.compact(o.oid);
        let cref = refs.get(&o.oid).copied().unwrap_or(0).max(1);
        match &o.body {
            ObjBody::Props(ps) => {
                let bytes = {
                    let mut f = |e: ExGuid| gid.compact(e);
                    encode_propset(ps, &mut f)?
                };
                let (stp, cb) = b.chunk(&bytes)?;
                let (ho, hs) = has_refs(ps);
                let flags = u8::from(ho) | (u8::from(hs) << 1);
                let mut d = Bw::default();
                d.u32(oc);
                d.u32(o.jcid);
                d.u8(flags);
                // JCID.IsReadOnly objects MUST use the read-only declarations, which carry the MD5
                // of the chunk ([MS-ONESTORE] 2.5.23, 2.5.29, 2.5.30); the hashed chunk list
                // lists the same chunks (observed).
                let ro = o.jcid & JCID_READ_ONLY != 0;
                let small = cref <= 0xFF;
                if small {
                    d.u8(cref as u8);
                } else {
                    d.u32(cref);
                }
                if ro {
                    let h = md5(&bytes);
                    d.bytes(&h);
                    hashed.push((stp, cb, h));
                }
                let id = match (ro, small) {
                    (false, true) => fid::OBJECT_DECL2_REF_COUNT,
                    (false, false) => fid::OBJECT_DECL2_LARGE_REF_COUNT,
                    (true, true) => fid::READ_ONLY_OBJECT_DECL2,
                    (true, false) => fid::READ_ONLY_OBJECT_DECL2_LARGE,
                };
                decls.push(Node::data_ref(id, stp, cb, d.0));
                crc_data.u32(cref);
            }
            ObjBody::File {
                guid,
                extension,
                data,
            } => {
                let loc = fds_store(b, *guid, data)?;
                fds.push((*guid, loc));
                let mut d = Bw::default();
                d.u32(oc);
                d.u32(o.jcid);
                d.u8(cref.min(255) as u8);
                storage_string(&mut d, &format!("<ifndf>{guid}"));
                storage_string(&mut d, extension);
                decls.push(Node::plain(fid::OBJECT_DECL_FILE_DATA3, d.0));
                crc_data.u32(cref.min(255));
            }
        }
    }
    let mut nodes: Vec<Node> = Vec::new();
    let mut d = Bw::default();
    d.exguid(group_id);
    nodes.push(Node::plain(fid::OBJECT_GROUP_START, d.0));
    nodes.push(Node::plain(fid::GLOBAL_ID_TABLE_START2, Vec::new()));
    for (i, g) in gid.order.iter().enumerate() {
        let mut d = Bw::default();
        d.u32(i as u32);
        d.guid(*g);
        nodes.push(Node::plain(fid::GLOBAL_ID_TABLE_ENTRY, d.0));
    }
    nodes.push(Node::plain(fid::GLOBAL_ID_TABLE_END, Vec::new()));
    let mut d = Bw::default();
    d.exguid(sig);
    nodes.push(Node::plain(fid::DATA_SIGNATURE_GROUP_DEF, d.0));
    nodes.extend(decls);
    nodes.push(Node::plain(fid::OBJECT_GROUP_END, Vec::new()));
    let gl_id = b.new_list_id();
    let (gstp, gcb) = b.list(gl_id, &nodes)?;

    // The revision manifest list.
    let mut rn: Vec<Node> = Vec::new();
    let mut d = Bw::default();
    d.exguid(sp.gosid);
    d.u32(0);
    rn.push(Node::plain(fid::REVISION_MANIFEST_LIST_START, d.0));
    let mut d = Bw::default();
    d.exguid(sp.rid);
    d.zeros(20); // ridDependent: none
    d.u32(1); // revision role: the default
    d.u16(0); // odcsDefault: not encrypted
    rn.push(Node::plain(fid::REVISION_MANIFEST_START6, d.0));
    let mut d = Bw::default();
    d.exguid(group_id);
    rn.push(Node::list_ref(fid::OBJECT_GROUP_LIST_REF, gstp, gcb, d.0));
    let mut d = Bw::default();
    d.u32(0); // c8BitOverrides
    d.u32(0); // c32BitOverrides
    d.u32(CrcKind::Zlib.compute(&crc_data.0));
    rn.push(Node {
        id: fid::OBJECT_INFO_DEPENDENCY_OVERRIDES,
        base: 1,
        r: Ref::Nil,
        data: d.0,
    });
    for (role, root) in &sp.roots {
        let mut d = Bw::default();
        d.exguid(*root);
        d.u32(*role);
        rn.push(Node::plain(fid::ROOT_OBJECT_REF3, d.0));
    }
    rn.push(Node::plain(fid::REVISION_MANIFEST_END, Vec::new()));
    let rl_id = b.new_list_id();
    let (rstp, rcb) = b.list_with(rl_id, &rn, MANIFEST_LIST_SIZE, None)?;

    // The object space manifest list.
    let mut sn: Vec<Node> = Vec::new();
    let mut d = Bw::default();
    d.exguid(sp.gosid);
    sn.push(Node::plain(fid::OBJECT_SPACE_MANIFEST_LIST_START, d.0));
    sn.push(Node::list_ref(
        fid::REVISION_MANIFEST_LIST_REF,
        rstp,
        rcb,
        Vec::new(),
    ));
    let sl_id = b.new_list_id();
    b.list_with(sl_id, &sn, MANIFEST_LIST_SIZE, None)
}

/// A FileDataStoreObject ([MS-ONESTORE] 2.6.13): the whole object is a multiple of 8 bytes.
fn fds_store(b: &mut Builder, _guid: Guid, data: &[u8]) -> WriteResult<(u64, u64)> {
    let mut w = Bw::default();
    w.guid(GUID_FDSO_HEADER);
    w.u64(data.len() as u64);
    w.u32(0);
    w.u64(0);
    w.bytes(data);
    while (w.0.len() + 16) % 8 != 0 {
        w.u8(0);
    }
    w.guid(GUID_FDSO_FOOTER);
    b.chunk(&w.0)
}

/// A `.onetoc2` object space: the revision carries its own global identification table and the
/// object declarations directly ([MS-ONESTORE] 2.1.9, 2.5.6, 2.5.23).
fn write_space_toc(
    b: &mut Builder,
    sp: &SpaceOut,
    ids: &mut IdSource,
    crc: CrcKind,
) -> WriteResult<(u64, u64)> {
    let sig = ExGuid::new(ids.guid(), 1);
    let refs = count_refs(&sp.objects, &sp.roots);
    let mut gid = Gid::default();
    let mut decls: Vec<Node> = Vec::new();
    let mut crc_data = Bw::default();
    for o in &sp.objects {
        let oc = gid.compact(o.oid);
        let cref = refs.get(&o.oid).copied().unwrap_or(0).clamp(1, 255);
        let ObjBody::Props(ps) = &o.body else {
            return Err(WriteError::Invalid(
                "a table of contents holds no file data".into(),
            ));
        };
        let bytes = {
            let mut f = |e: ExGuid| gid.compact(e);
            encode_propset(ps, &mut f)?
        };
        let (stp, cb) = b.chunk(&bytes)?;
        let (ho, _) = has_refs(ps);
        let mut d = Bw::default();
        d.u32(oc);
        // ObjectDeclarationWithRefCountBody: jci (10 bits), odcs, reserved, fHasOidReferences.
        d.u16((o.jcid & jcid::MASK & 0x3FF) as u16);
        d.u8(u8::from(ho));
        d.zeros(3);
        d.u8(cref as u8);
        decls.push(Node::data_ref(
            fid::OBJECT_DECL_WITH_REF_COUNT,
            stp,
            cb,
            d.0,
        ));
        crc_data.u32(cref);
    }
    let mut rn: Vec<Node> = Vec::new();
    let mut d = Bw::default();
    d.exguid(sp.gosid);
    d.u32(0);
    rn.push(Node::plain(fid::REVISION_MANIFEST_LIST_START, d.0));
    let mut d = Bw::default();
    d.exguid(sp.rid);
    d.zeros(20);
    // timeCreation (FILETIME of 2026-01-01; observed: OneNote writes a real time here).
    d.u64(134_116_992_000_000_000);
    d.u32(1);
    d.u16(0);
    rn.push(Node::plain(fid::REVISION_MANIFEST_START4, d.0));
    rn.push(Node::plain(fid::GLOBAL_ID_TABLE_START, vec![0]));
    for (i, g) in gid.order.iter().enumerate() {
        let mut d = Bw::default();
        d.u32(i as u32);
        d.guid(*g);
        rn.push(Node::plain(fid::GLOBAL_ID_TABLE_ENTRY, d.0));
    }
    rn.push(Node::plain(fid::GLOBAL_ID_TABLE_END, Vec::new()));
    let mut d = Bw::default();
    d.exguid(sig);
    rn.push(Node::plain(fid::DATA_SIGNATURE_GROUP_DEF, d.0));
    rn.extend(decls);
    let mut d = Bw::default();
    d.u32(0);
    d.u32(0);
    d.u32(crc.compute(&crc_data.0));
    rn.push(Node {
        id: fid::OBJECT_INFO_DEPENDENCY_OVERRIDES,
        base: 1,
        r: Ref::Nil,
        data: d.0,
    });
    for (role, root) in &sp.roots {
        let mut d = Bw::default();
        d.u32(gid.compact(*root));
        d.u32(*role);
        rn.push(Node::plain(fid::ROOT_OBJECT_REF2, d.0));
    }
    rn.push(Node::plain(fid::REVISION_MANIFEST_END, Vec::new()));
    let rl_id = b.new_list_id();
    let (rstp, rcb) = b.list_with(rl_id, &rn, MANIFEST_LIST_SIZE, None)?;
    let mut sn: Vec<Node> = Vec::new();
    let mut d = Bw::default();
    d.exguid(sp.gosid);
    sn.push(Node::plain(fid::OBJECT_SPACE_MANIFEST_LIST_START, d.0));
    sn.push(Node::list_ref(
        fid::REVISION_MANIFEST_LIST_REF,
        rstp,
        rcb,
        Vec::new(),
    ));
    let sl_id = b.new_list_id();
    b.list_with(sl_id, &sn, MANIFEST_LIST_SIZE, None)
}

/// Build a `PropSet` value for a property (used by the emitters).
pub fn prop(id: u32, value: PropValue) -> Prop {
    let ty = ty_of(&value) as u8;
    Prop { id, ty, value }
}
