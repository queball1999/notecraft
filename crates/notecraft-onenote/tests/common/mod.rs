//! Byte level builders for test inputs, written from the structure definitions of
//! [MS-ONESTORE] (header, file node lists, transaction log, file nodes, object property sets),
//! [MS-FSSHTTPB] (data elements), and the Microsoft Cabinet Format documentation.
//!
//! There is no real OneNote file in the repository yet (docs/onenote-import.md section 7). These
//! builders are the "spec made" inputs of tests/README.md.
#![allow(
    clippy::indexing_slicing,
    clippy::manual_is_multiple_of,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]
#![allow(dead_code)]

pub mod lzx;
pub mod observed;
pub mod samples;

use notecraft_onenote::guid::{ExGuid, Guid};
use notecraft_onenote::header::{
    GUID_FILE_FORMAT, GUID_FILE_FORMAT_PACKAGED, GUID_FILE_TYPE_ONE, GUID_FILE_TYPE_ONETOC2,
    GUID_SCHEMA_ONE, GUID_SCHEMA_ONETOC2,
};

pub fn guid(n: u8) -> Guid {
    Guid([n; 16])
}

pub fn eg(n: u8, k: u32) -> ExGuid {
    ExGuid::new(guid(n), k)
}

pub fn u16le(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

pub fn u32le(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

pub fn u64le(v: u64) -> [u8; 8] {
    v.to_le_bytes()
}

pub fn exguid_bytes(e: ExGuid) -> Vec<u8> {
    let mut v = e.guid.0.to_vec();
    v.extend_from_slice(&u32le(e.n));
    v
}

pub fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

/// A WzInAtom: null terminated UTF-16 ([MS-ONE] 2.2.9).
pub fn wz(s: &str) -> Vec<u8> {
    let mut v = utf16(s);
    v.extend_from_slice(&[0, 0]);
    v
}

// ---------------------------------------------------------------------------------------------
// File buffer, file nodes, file node lists, transaction log

pub struct Fb {
    pub buf: Vec<u8>,
}

impl Fb {
    pub fn new() -> Self {
        Self { buf: vec![0; 1024] }
    }

    /// Reserve `len` bytes at an 8 byte aligned offset.
    pub fn alloc(&mut self, len: usize) -> u64 {
        while self.buf.len() % 8 != 0 {
            self.buf.push(0);
        }
        let off = self.buf.len() as u64;
        self.buf.resize(self.buf.len() + len, 0);
        off
    }

    pub fn write_at(&mut self, off: u64, bytes: &[u8]) {
        let o = off as usize;
        self.buf[o..o + bytes.len()].copy_from_slice(bytes);
    }

    /// Store `bytes` padded to 8 bytes; returns (stp, cb).
    pub fn blob(&mut self, bytes: &[u8]) -> (u64, u64) {
        let padded = bytes.len().div_ceil(8) * 8;
        let off = self.alloc(padded);
        self.write_at(off, bytes);
        (off, bytes.len() as u64)
    }
}

#[derive(Clone)]
pub struct Node {
    pub id: u16,
    pub reference: Option<(u64, u64)>,
    pub data: Vec<u8>,
}

impl Node {
    pub fn plain(id: u16, data: Vec<u8>) -> Self {
        Self {
            id,
            reference: None,
            data,
        }
    }

    pub fn with_ref(id: u16, r: (u64, u64), data: Vec<u8>) -> Self {
        Self {
            id,
            reference: Some(r),
            data,
        }
    }
}

pub fn node_bytes(n: &Node) -> Vec<u8> {
    let (base, stp_f, cb_f, rbytes) = match n.reference {
        None => (0u32, 0u32, 0u32, Vec::new()),
        Some((stp, cb)) => {
            // Lists are referenced with BaseType 2, everything else with 1.
            let base = if matches!(n.id, 0x008 | 0x010 | 0x0B0 | 0x090) {
                2
            } else {
                1
            };
            let mut rb = Vec::new();
            let stp_f = if stp % 8 == 0 && stp / 8 <= 0xFFFF {
                rb.extend_from_slice(&u16le((stp / 8) as u16));
                2
            } else if stp % 8 == 0 && stp / 8 <= u64::from(u32::MAX) {
                rb.extend_from_slice(&u32le((stp / 8) as u32));
                3
            } else if stp <= u64::from(u32::MAX) {
                rb.extend_from_slice(&u32le(stp as u32));
                1
            } else {
                rb.extend_from_slice(&u64le(stp));
                0
            };
            let cb_f = if cb % 8 == 0 && cb / 8 <= 0xFF {
                rb.push((cb / 8) as u8);
                2
            } else if cb % 8 == 0 && cb / 8 <= 0xFFFF {
                rb.extend_from_slice(&u16le((cb / 8) as u16));
                3
            } else if cb <= u64::from(u32::MAX) {
                rb.extend_from_slice(&u32le(cb as u32));
                0
            } else {
                rb.extend_from_slice(&u64le(cb));
                1
            };
            (base, stp_f, cb_f, rb)
        }
    };
    let size = 4 + rbytes.len() + n.data.len();
    let header: u32 = u32::from(n.id)
        | ((size as u32) << 10)
        | (stp_f << 23)
        | (cb_f << 25)
        | (base << 27)
        | (1 << 31);
    let mut v = header.to_le_bytes().to_vec();
    v.extend_from_slice(&rbytes);
    v.extend_from_slice(&n.data);
    v
}

pub struct ListLog {
    /// (list id, committed node count) of everything written.
    pub entries: Vec<(u32, u32)>,
    pub next_id: u32,
}

impl ListLog {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_id: 0x10,
        }
    }
}

/// Write a file node list, split into fragments of at most `per_fragment` nodes; returns the
/// reference to the first fragment.
pub fn write_list(
    fb: &mut Fb,
    log: &mut ListLog,
    nodes: &[Node],
    per_fragment: usize,
) -> (u64, u64) {
    let id = log.next_id;
    log.next_id += 1;
    log.entries.push((id, nodes.len() as u32));
    let chunks: Vec<&[Node]> = if nodes.is_empty() {
        vec![&[]]
    } else {
        nodes.chunks(per_fragment.max(1)).collect()
    };
    let encoded: Vec<Vec<u8>> = chunks
        .iter()
        .map(|c| c.iter().flat_map(node_bytes).collect())
        .collect();
    let mut sizes = Vec::new();
    for (i, e) in encoded.iter().enumerate() {
        let last = i + 1 == encoded.len();
        let mut len = 16 + e.len() + if last { 0 } else { 4 };
        len = (len + 20).div_ceil(8) * 8;
        sizes.push(len);
    }
    let offsets: Vec<u64> = sizes.iter().map(|s| fb.alloc(*s)).collect();
    for (i, e) in encoded.iter().enumerate() {
        let last = i + 1 == encoded.len();
        let off = offsets[i];
        let size = sizes[i];
        let mut frag = Vec::new();
        frag.extend_from_slice(&0xA456_7AB1_F5F7_F4C4u64.to_le_bytes());
        frag.extend_from_slice(&u32le(id));
        frag.extend_from_slice(&u32le(i as u32));
        frag.extend_from_slice(e);
        if !last {
            frag.extend_from_slice(&node_bytes(&Node::plain(0xFF, Vec::new())));
        }
        frag.resize(size - 20, 0);
        if last {
            frag.extend_from_slice(&u64le(u64::MAX));
            frag.extend_from_slice(&u32le(0));
        } else {
            frag.extend_from_slice(&u64le(offsets[i + 1]));
            frag.extend_from_slice(&u32le(sizes[i + 1] as u32));
        }
        frag.extend_from_slice(&0x8BC2_15C3_8233_BA4Bu64.to_le_bytes());
        fb.write_at(off, &frag);
    }
    (offsets[0], sizes[0] as u64)
}

/// Write a transaction log with one transaction holding every list written, then the header.
pub struct HeaderSpec {
    pub is_toc: bool,
    pub guid_file: Guid,
    pub guid_ancestor: Guid,
    pub root_list: (u64, u64),
    pub log: (u64, u64),
    pub transactions: u32,
}

pub fn write_tx_log(fb: &mut Fb, entries: &[(u32, u32)]) -> (u64, u64) {
    let mut table = Vec::new();
    for (id, n) in entries {
        table.extend_from_slice(&u32le(*id));
        table.extend_from_slice(&u32le(*n));
    }
    table.extend_from_slice(&u32le(1)); // sentinel
    table.extend_from_slice(&u32le(0));
    table.extend_from_slice(&u64le(u64::MAX)); // nextFragment: fcrNil
    table.extend_from_slice(&u32le(0));
    fb.blob(&table)
}

pub fn write_header(fb: &mut Fb, h: &HeaderSpec) {
    let mut v = Vec::new();
    v.extend_from_slice(&if h.is_toc {
        GUID_FILE_TYPE_ONETOC2.0
    } else {
        GUID_FILE_TYPE_ONE.0
    });
    v.extend_from_slice(&h.guid_file.0);
    v.extend_from_slice(&[0u8; 16]);
    v.extend_from_slice(&GUID_FILE_FORMAT.0);
    let ffv: u32 = if h.is_toc { 0x1B } else { 0x2A };
    for _ in 0..4 {
        v.extend_from_slice(&u32le(ffv));
    }
    v.extend_from_slice(&[0u8; 8]); // fcrLegacyFreeChunkList: fcrZero
    v.extend_from_slice(&u32le(u32::MAX)); // fcrLegacyTransactionLog: fcrNil
    v.extend_from_slice(&u32le(0));
    v.extend_from_slice(&u32le(h.transactions));
    v.extend_from_slice(&u32le(0)); // cbLegacyExpectedFileLength
    v.extend_from_slice(&[0u8; 8]); // rgbPlaceholder
    v.extend_from_slice(&u32le(u32::MAX)); // fcrLegacyFileNodeListRoot: fcrNil
    v.extend_from_slice(&u32le(0));
    v.extend_from_slice(&u32le(0)); // cbLegacyFreeSpaceInFreeChunkList
    v.extend_from_slice(&[0u8; 4]); // flags
    v.extend_from_slice(&h.guid_ancestor.0);
    v.extend_from_slice(&u32le(0xCEBE_8422)); // crcName
    v.extend_from_slice(&u64le(0)); // fcrHashedChunkList: fcrZero
    v.extend_from_slice(&u32le(0));
    v.extend_from_slice(&u64le(h.log.0));
    v.extend_from_slice(&u32le(h.log.1 as u32));
    v.extend_from_slice(&u64le(h.root_list.0));
    v.extend_from_slice(&u32le(h.root_list.1 as u32));
    v.extend_from_slice(&u64le(u64::MAX)); // fcrFreeChunkList: fcrNil
    v.extend_from_slice(&u32le(0));
    v.extend_from_slice(&u64le(fb.buf.len() as u64)); // cbExpectedFileLength
    v.extend_from_slice(&u64le(0)); // cbFreeSpaceInFreeChunkList
    v.extend_from_slice(&guid(0xA9).0); // guidFileVersion
    v.extend_from_slice(&u64le(15));
    v.extend_from_slice(&guid(0xA8).0); // guidDenyReadFileVersion
    v.extend_from_slice(&u32le(0)); // grfDebugLogFlags
    v.extend_from_slice(&[0u8; 12]); // fcrDebugLog
    v.extend_from_slice(&[0u8; 12]); // fcrAllocVerificationFreeChunkList
    for _ in 0..4 {
        v.extend_from_slice(&u32le(0x0FA1_29B4)); // build numbers
    }
    assert_eq!(v.len(), 296, "Header up to rgbReserved");
    fb.write_at(0, &v);
}

// ---------------------------------------------------------------------------------------------
// Property sets

#[derive(Clone, Debug)]
pub enum V {
    NoData,
    Bool(bool),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    F32(f32),
    Bytes(Vec<u8>),
    Wz(String),
    Oid(ExGuid),
    Oids(Vec<ExGuid>),
    Osid(ExGuid),
    Osids(Vec<ExGuid>),
    Array(Vec<Vec<(u32, V)>>),
}

pub fn u32s(v: &[u32]) -> V {
    V::Bytes(v.iter().flat_map(|x| x.to_le_bytes()).collect())
}

#[derive(Default)]
pub struct Gid {
    pub guids: Vec<Guid>,
}

thread_local! {
    /// When set, the global identification tables the builder writes start at index 0, as
    /// OneNote's and NoteCraft's do (observed), instead of 1.
    static GID_FROM_ZERO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Build with global identification tables that start at index 0 (see [`GID_FROM_ZERO`]).
pub fn build_store_gid_from_zero(spec: &StoreSpec) -> Vec<u8> {
    GID_FROM_ZERO.with(|z| z.set(true));
    let out = build_store(spec);
    GID_FROM_ZERO.with(|z| z.set(false));
    out
}

fn gid_base() -> u32 {
    if GID_FROM_ZERO.with(|z| z.get()) {
        0
    } else {
        1
    }
}

impl Gid {
    /// Compact id of an extended GUID ([MS-ONESTORE] 2.2.2): n in the low byte, index above.
    pub fn compact(&mut self, e: ExGuid) -> u32 {
        if e.is_null() {
            return 0;
        }
        assert!(e.n <= 0xFF, "a CompactID holds n in 8 bits");
        let idx = match self.guids.iter().position(|g| *g == e.guid) {
            Some(i) => i,
            None => {
                self.guids.push(e.guid);
                self.guids.len() - 1
            }
        } as u32
            + gid_base();
        (idx << 8) | (e.n & 0xFF)
    }
}

#[derive(Default, Clone)]
pub struct Refs {
    pub oids: Vec<ExGuid>,
    pub osids: Vec<ExGuid>,
}

fn encode_set(
    props: &[(u32, V)],
    gid: &mut Gid,
    streams: &mut (Vec<u32>, Vec<u32>),
    refs: &mut Refs,
) -> Vec<u8> {
    let mut prids = Vec::new();
    let mut data = Vec::new();
    for (id, v) in props {
        let (ty, boolbit) = match v {
            V::NoData => (1u32, 0u32),
            V::Bool(b) => (2, u32::from(*b)),
            V::U8(_) => (3, 0),
            V::U16(_) => (4, 0),
            V::U32(_) | V::F32(_) => (5, 0),
            V::U64(_) => (6, 0),
            V::Bytes(_) | V::Wz(_) => (7, 0),
            V::Oid(_) => (8, 0),
            V::Oids(_) => (9, 0),
            V::Osid(_) => (0xA, 0),
            V::Osids(_) => (0xB, 0),
            V::Array(_) => (0x10, 0),
        };
        prids.extend_from_slice(&u32le(id | (ty << 26) | (boolbit << 31)));
        match v {
            V::NoData | V::Bool(_) => {}
            V::U8(x) => data.push(*x),
            V::U16(x) => data.extend_from_slice(&u16le(*x)),
            V::U32(x) => data.extend_from_slice(&u32le(*x)),
            V::F32(x) => data.extend_from_slice(&x.to_bits().to_le_bytes()),
            V::U64(x) => data.extend_from_slice(&u64le(*x)),
            V::Bytes(b) => {
                data.extend_from_slice(&u32le(b.len() as u32));
                data.extend_from_slice(b);
            }
            V::Wz(s) => {
                let b = wz(s);
                data.extend_from_slice(&u32le(b.len() as u32));
                data.extend_from_slice(&b);
            }
            V::Oid(o) => {
                streams.0.push(gid.compact(*o));
                refs.oids.push(*o);
            }
            V::Oids(list) => {
                data.extend_from_slice(&u32le(list.len() as u32));
                for o in list {
                    streams.0.push(gid.compact(*o));
                    refs.oids.push(*o);
                }
            }
            V::Osid(o) => {
                streams.1.push(gid.compact(*o));
                refs.osids.push(*o);
            }
            V::Osids(list) => {
                data.extend_from_slice(&u32le(list.len() as u32));
                for o in list {
                    streams.1.push(gid.compact(*o));
                    refs.osids.push(*o);
                }
            }
            V::Array(sets) => {
                data.extend_from_slice(&u32le(sets.len() as u32));
                if !sets.is_empty() {
                    data.extend_from_slice(&u32le(0x11 << 26));
                    for s in sets {
                        data.extend_from_slice(&encode_set(s, gid, streams, refs));
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(&u16le(props.len() as u16));
    out.extend_from_slice(&prids);
    out.extend_from_slice(&data);
    out
}

/// An ObjectSpaceObjectPropSet ([MS-ONESTORE] 2.6.1) and the references it makes.
pub fn encode_object(props: &[(u32, V)], gid: &mut Gid) -> (Vec<u8>, Refs) {
    let mut streams = (Vec::new(), Vec::new());
    let mut refs = Refs::default();
    let body = encode_set(props, gid, &mut streams, &mut refs);
    let mut out = Vec::new();
    let no_osid = streams.1.is_empty();
    let mut h = streams.0.len() as u32;
    if no_osid {
        h |= 0x8000_0000;
    }
    out.extend_from_slice(&u32le(h));
    for c in &streams.0 {
        out.extend_from_slice(&u32le(*c));
    }
    if !no_osid {
        out.extend_from_slice(&u32le(streams.1.len() as u32));
        for c in &streams.1 {
            out.extend_from_slice(&u32le(*c));
        }
    }
    out.extend_from_slice(&body);
    (out, refs)
}

// ---------------------------------------------------------------------------------------------
// Revision store specification and builder (desktop layout)

#[derive(Clone)]
pub enum Obj {
    Prop {
        oid: ExGuid,
        jcid: u32,
        props: Vec<(u32, V)>,
    },
    File {
        oid: ExGuid,
        jcid: u32,
        reference: String,
        extension: String,
        /// Bytes for the packaged layout.
        bytes: Option<Vec<u8>>,
    },
}

impl Obj {
    pub fn prop(oid: ExGuid, jcid: u32, props: Vec<(u32, V)>) -> Obj {
        Obj::Prop { oid, jcid, props }
    }

    pub fn oid(&self) -> ExGuid {
        match self {
            Obj::Prop { oid, .. } | Obj::File { oid, .. } => *oid,
        }
    }
}

#[derive(Clone)]
pub struct RevSpec {
    pub rid: ExGuid,
    pub dependent: ExGuid,
    pub role: u32,
    pub context: ExGuid,
    pub roots: Vec<(u32, ExGuid)>,
    pub objects: Vec<Obj>,
    pub encrypted: bool,
}

impl RevSpec {
    pub fn new(rid: ExGuid, roots: Vec<(u32, ExGuid)>, objects: Vec<Obj>) -> Self {
        Self {
            rid,
            dependent: ExGuid::NULL,
            role: 1,
            context: ExGuid::NULL,
            roots,
            objects,
            encrypted: false,
        }
    }
}

#[derive(Clone)]
pub struct SpaceSpec {
    pub id: ExGuid,
    pub revs: Vec<RevSpec>,
    /// Additional (context, role, revision) labels.
    pub labels: Vec<(ExGuid, u32, ExGuid)>,
}

impl SpaceSpec {
    pub fn single(id: ExGuid, rev: RevSpec) -> Self {
        Self {
            id,
            revs: vec![rev],
            labels: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct StoreSpec {
    pub is_toc: bool,
    pub spaces: Vec<SpaceSpec>,
    pub root: ExGuid,
    pub guid_file: Guid,
    pub guid_ancestor: Guid,
    /// FileDataStoreObjects: (guid, bytes).
    pub file_data: Vec<(Guid, Vec<u8>)>,
}

fn gid_nodes(gid: &Gid, toc: bool) -> Vec<Node> {
    let mut n = Vec::new();
    n.push(if toc {
        Node::plain(0x021, vec![0])
    } else {
        Node::plain(0x022, Vec::new())
    });
    for (i, g) in gid.guids.iter().enumerate() {
        let mut d = u32le(i as u32 + gid_base()).to_vec();
        d.extend_from_slice(&g.0);
        n.push(Node::plain(0x024, d));
    }
    n.push(Node::plain(0x028, Vec::new()));
    n
}

pub fn build_store(spec: &StoreSpec) -> Vec<u8> {
    let mut fb = Fb::new();
    let mut log = ListLog::new();
    let mut root_nodes = Vec::new();
    for sp in &spec.spaces {
        // Revisions of this space.
        let mut rml: Vec<Node> = Vec::new();
        let mut d = exguid_bytes(sp.id);
        d.extend_from_slice(&u32le(0));
        rml.push(Node::plain(0x014, d));
        for rev in &sp.revs {
            rml.extend(revision_nodes(&mut fb, &mut log, rev, spec.is_toc));
        }
        for (ctx, role, rid) in &sp.labels {
            if ctx.is_null() {
                let mut d = exguid_bytes(*rid);
                d.extend_from_slice(&u32le(*role));
                rml.push(Node::plain(0x05C, d));
            } else {
                let mut d = exguid_bytes(*rid);
                d.extend_from_slice(&u32le(*role));
                d.extend_from_slice(&exguid_bytes(*ctx));
                rml.push(Node::plain(0x05D, d));
            }
        }
        let rml_ref = write_list(&mut fb, &mut log, &rml, 40);
        let osml = vec![
            Node::plain(0x00C, exguid_bytes(sp.id)),
            Node::with_ref(0x010, rml_ref, Vec::new()),
        ];
        let osml_ref = write_list(&mut fb, &mut log, &osml, 40);
        root_nodes.push(Node::with_ref(0x008, osml_ref, exguid_bytes(sp.id)));
    }
    root_nodes.push(Node::plain(0x004, exguid_bytes(spec.root)));
    if !spec.file_data.is_empty() {
        let mut fds = Vec::new();
        for (g, bytes) in &spec.file_data {
            let mut obj = notecraft_onenote::store::GUID_FDSO_HEADER.0.to_vec();
            obj.extend_from_slice(&u64le(bytes.len() as u64));
            obj.extend_from_slice(&[0u8; 12]);
            obj.extend_from_slice(bytes);
            // The object is padded to a multiple of 8 bytes, the 36 byte header included
            // (observed in a real file, [MS-ONESTORE] 2.6.13).
            obj.resize(obj.len() + (8 - obj.len() % 8) % 8, 0);
            obj.extend_from_slice(&notecraft_onenote::store::GUID_FDSO_FOOTER.0);
            let r = fb.blob(&obj);
            fds.push(Node::with_ref(0x094, r, g.0.to_vec()));
        }
        let r = write_list(&mut fb, &mut log, &fds, 40);
        root_nodes.push(Node::with_ref(0x090, r, Vec::new()));
    }
    let root_ref = write_list(&mut fb, &mut log, &root_nodes, 3);
    let entries = log.entries.clone();
    let tx = write_tx_log(&mut fb, &entries);
    write_header(
        &mut fb,
        &HeaderSpec {
            is_toc: spec.is_toc,
            guid_file: spec.guid_file,
            guid_ancestor: spec.guid_ancestor,
            root_list: root_ref,
            log: tx,
            transactions: 1,
        },
    );
    fb.buf
}

fn revision_nodes(fb: &mut Fb, log: &mut ListLog, rev: &RevSpec, toc: bool) -> Vec<Node> {
    let mut nodes = Vec::new();
    let odcs: u16 = if rev.encrypted { 2 } else { 0 };
    let mut gid = Gid::default();
    // Encode every object first so the global identification table is complete.
    let mut decls: Vec<Node> = Vec::new();
    for o in &rev.objects {
        match o {
            Obj::Prop { oid, jcid, props } => {
                let (blob, refs) = encode_object(props, &mut gid);
                let r = fb.blob(&blob);
                let compact = gid.compact(*oid);
                if toc {
                    let mut d = u32le(compact).to_vec();
                    d.extend_from_slice(&u16le((*jcid & 0x3FF) as u16));
                    d.extend_from_slice(&u32le(u32::from(!refs.oids.is_empty())));
                    d.push(1);
                    decls.push(Node::with_ref(0x02D, r, d));
                } else {
                    let mut d = u32le(compact).to_vec();
                    d.extend_from_slice(&u32le(*jcid));
                    d.push(
                        u8::from(!refs.oids.is_empty()) | (u8::from(!refs.osids.is_empty()) << 1),
                    );
                    d.push(1);
                    decls.push(Node::with_ref(0x0A4, r, d));
                }
            }
            Obj::File {
                oid,
                jcid,
                reference,
                extension,
                ..
            } => {
                let compact = gid.compact(*oid);
                let mut d = u32le(compact).to_vec();
                d.extend_from_slice(&u32le(*jcid));
                d.push(1);
                d.extend_from_slice(&u32le(reference.encode_utf16().count() as u32));
                d.extend_from_slice(&utf16(reference));
                d.extend_from_slice(&u32le(extension.encode_utf16().count() as u32));
                d.extend_from_slice(&utf16(extension));
                decls.push(Node::plain(0x072, d));
            }
        }
    }
    let mut start = exguid_bytes(rev.rid);
    start.extend_from_slice(&exguid_bytes(rev.dependent));
    if toc {
        start.extend_from_slice(&[0u8; 8]);
        start.extend_from_slice(&u32le(rev.role));
        start.extend_from_slice(&u16le(odcs));
        nodes.push(Node::plain(0x01B, start));
        for (role, o) in &rev.roots {
            let mut d = u32le(gid.compact(*o)).to_vec();
            d.extend_from_slice(&u32le(*role));
            nodes.push(Node::plain(0x059, d));
        }
        nodes.extend(gid_nodes(&gid, true));
        nodes.extend(decls);
    } else {
        start.extend_from_slice(&u32le(rev.role));
        start.extend_from_slice(&u16le(odcs));
        if rev.context.is_null() {
            nodes.push(Node::plain(0x01E, start));
        } else {
            start.extend_from_slice(&exguid_bytes(rev.context));
            nodes.push(Node::plain(0x01F, start));
        }
        if rev.encrypted {
            let r = fb.blob(&{
                let mut v = 0xFB6B_A385_DAD1_A067u64.to_le_bytes().to_vec();
                v.extend_from_slice(&0x2649_294F_8E19_8B3Cu64.to_le_bytes());
                v
            });
            nodes.push(Node::with_ref(0x07C, r, Vec::new()));
        }
        // One object group with its own global identification table.
        let gp_id = eg(0xC0, rev.rid.n.wrapping_add(7));
        let mut group = vec![Node::plain(0x0B4, exguid_bytes(gp_id))];
        group.extend(gid_nodes(&gid, false));
        group.extend(decls);
        group.push(Node::plain(0x0B8, Vec::new()));
        let gref = write_list(fb, log, &group, 7);
        nodes.push(Node::with_ref(0x0B0, gref, exguid_bytes(gp_id)));
        for (role, o) in &rev.roots {
            let mut d = exguid_bytes(*o);
            d.extend_from_slice(&u32le(*role));
            nodes.push(Node::plain(0x05A, d));
        }
    }
    nodes.push(Node::plain(0x01C, Vec::new()));
    nodes
}

// ---------------------------------------------------------------------------------------------
// FSSHTTPB (packaged layout) writer

pub fn compact_uint(v: u64) -> Vec<u8> {
    if v == 0 {
        return vec![0];
    }
    for width in 1..=7u32 {
        let bits = 7 * width;
        if v < (1u64 << bits) {
            let raw = (v << width) | (1u64 << (width - 1));
            return raw.to_le_bytes()[..width as usize].to_vec();
        }
    }
    let mut out = vec![0x80];
    out.extend_from_slice(&u64le(v));
    out
}

pub fn fs_exguid(e: ExGuid) -> Vec<u8> {
    if e.is_null() {
        return vec![0];
    }
    let mut out = Vec::new();
    if e.n < 0x20 {
        out.push(0x04 | ((e.n as u8) << 3));
    } else if e.n < 0x400 {
        out.extend_from_slice(&u16le(0x20 | ((e.n as u16) << 6)));
    } else if e.n < 0x2_0000 {
        let raw = 0x40 | (e.n << 7);
        out.extend_from_slice(&raw.to_le_bytes()[..3]);
    } else {
        out.push(0x80);
        out.extend_from_slice(&u32le(e.n));
    }
    out.extend_from_slice(&e.guid.0);
    out
}

pub fn fs_serial() -> Vec<u8> {
    let mut v = vec![0x80];
    v.extend_from_slice(&[0x5Au8; 16]);
    v.extend_from_slice(&u64le(1));
    v
}

fn start16(compound: bool, ty: u32, len: u32) -> Vec<u8> {
    let v: u16 = (u16::from(compound) << 2) | ((ty as u16) << 3) | ((len as u16) << 9);
    v.to_le_bytes().to_vec()
}

fn start32(compound: bool, ty: u32, len: u32) -> Vec<u8> {
    let v: u32 = 0x02 | (u32::from(compound) << 2) | (ty << 3) | (len.min(0x7FFE) << 17);
    v.to_le_bytes().to_vec()
}

fn end8(ty: u32) -> Vec<u8> {
    vec![0x01 | ((ty as u8) << 2)]
}

fn cell_id(a: ExGuid, b: ExGuid) -> Vec<u8> {
    let mut v = fs_exguid(a);
    v.extend_from_slice(&fs_exguid(b));
    v
}

fn data_element(id: ExGuid, ty: u64, body: &[u8]) -> Vec<u8> {
    let mut v = start16(true, 1, 0);
    v.extend_from_slice(&fs_exguid(id));
    v.extend_from_slice(&fs_serial());
    v.extend_from_slice(&compact_uint(ty));
    v.extend_from_slice(body);
    v.extend_from_slice(&end8(1));
    v
}

/// The default context as transmitted ([MS-ONESTORE] 2.7.3).
pub fn default_ctx() -> ExGuid {
    ExGuid::new(notecraft_onenote::fsshttpb::GUID_DEFAULT_CONTEXT, 1)
}

/// A packaged layout file ([MS-ONESTORE] 2.8.1) holding the spaces of `spec`, each as a cell with
/// one revision.
pub fn build_packaged(spec: &StoreSpec) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&GUID_FILE_TYPE_ONE.0);
    out.extend_from_slice(&spec.guid_file.0);
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(&GUID_FILE_FORMAT_PACKAGED.0);
    out.extend_from_slice(&[0u8; 4]);
    let storage_index_id = eg(0x51, 1);
    let schema = if spec.is_toc {
        GUID_SCHEMA_ONETOC2
    } else {
        GUID_SCHEMA_ONE
    };
    let sx = fs_exguid(storage_index_id);
    out.extend_from_slice(&start32(true, 0x7A, (sx.len() + 16) as u32));
    out.extend_from_slice(&sx);
    out.extend_from_slice(&schema.0);
    // Data element package: 16-bit start of type 0x15, a reserved byte, the elements, 8-bit end.
    out.extend_from_slice(&start16(true, 0x15, 0));
    out.push(0);

    let mut index_body = Vec::new();
    let mut elements: Vec<u8> = Vec::new();
    let mut next = 0x1000u32;
    let fresh = |n: &mut u32| {
        *n += 1;
        eg(0xE0, *n)
    };
    let mut root_cell = None;
    for sp in &spec.spaces {
        let cell = (default_ctx(), sp.id);
        if sp.id == spec.root {
            root_cell = Some(cell);
        }
        let rev = &sp.revs[0];
        let cell_manifest_id = fresh(&mut next);
        let rev_manifest_id = fresh(&mut next);
        let group_id = fresh(&mut next);
        // Storage index entries.
        index_body.extend_from_slice(&start16(false, 0x0E, 0));
        index_body.extend_from_slice(&cell_id(cell.0, cell.1));
        index_body.extend_from_slice(&fs_exguid(cell_manifest_id));
        index_body.extend_from_slice(&fs_serial());
        index_body.extend_from_slice(&start16(false, 0x0D, 0));
        index_body.extend_from_slice(&fs_exguid(rev.rid));
        index_body.extend_from_slice(&fs_exguid(rev_manifest_id));
        index_body.extend_from_slice(&fs_serial());
        // Cell manifest: current revision.
        let mut cm = start16(false, 0x0B, 0);
        cm.extend_from_slice(&fs_exguid(rev.rid));
        elements.extend_from_slice(&data_element(cell_manifest_id, 3, &cm));
        // Revision manifest.
        let mut rm = start16(false, 0x1A, 0);
        rm.extend_from_slice(&fs_exguid(rev.rid));
        rm.extend_from_slice(&fs_exguid(rev.dependent));
        for (role, o) in &rev.roots {
            rm.extend_from_slice(&start16(false, 0x0A, 0));
            rm.extend_from_slice(&fs_exguid(ExGuid::new(
                notecraft_onenote::fsshttpb::GUID_ROOT_ROLES,
                *role,
            )));
            rm.extend_from_slice(&fs_exguid(*o));
        }
        rm.extend_from_slice(&start16(false, 0x19, 0));
        rm.extend_from_slice(&fs_exguid(group_id));
        elements.extend_from_slice(&data_element(rev_manifest_id, 4, &rm));
        // Object group.
        let mut decls = Vec::new();
        let mut datas = Vec::new();
        let mut gid = Gid::default();
        let mut blobs: Vec<u8> = Vec::new();
        for o in &rev.objects {
            match o {
                Obj::Prop { oid, jcid, props } => {
                    let (blob, refs) = encode_object(props, &mut gid);
                    // Partition 4: the JCID.
                    decls.extend_from_slice(&start16(false, 0x18, 0));
                    decls.extend_from_slice(&fs_exguid(*oid));
                    decls.extend_from_slice(&compact_uint(4));
                    decls.extend_from_slice(&compact_uint(4));
                    decls.extend_from_slice(&compact_uint(0));
                    decls.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&start16(false, 0x16, 0));
                    datas.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&compact_uint(4));
                    datas.extend_from_slice(&u32le(*jcid));
                    // Partition 1: the property set.
                    decls.extend_from_slice(&start16(false, 0x18, 0));
                    decls.extend_from_slice(&fs_exguid(*oid));
                    decls.extend_from_slice(&compact_uint(1));
                    decls.extend_from_slice(&compact_uint(blob.len() as u64));
                    decls.extend_from_slice(&compact_uint(refs.oids.len() as u64));
                    decls.extend_from_slice(&compact_uint(refs.osids.len() as u64));
                    datas.extend_from_slice(&start16(false, 0x16, 0));
                    datas.extend_from_slice(&compact_uint(refs.oids.len() as u64));
                    for r in &refs.oids {
                        datas.extend_from_slice(&fs_exguid(*r));
                    }
                    datas.extend_from_slice(&compact_uint(refs.osids.len() as u64));
                    for r in &refs.osids {
                        datas.extend_from_slice(&cell_id(default_ctx(), *r));
                    }
                    datas.extend_from_slice(&compact_uint(blob.len() as u64));
                    datas.extend_from_slice(&blob);
                }
                Obj::File {
                    oid,
                    jcid,
                    extension,
                    bytes,
                    ..
                } => {
                    let blob_id = fresh(&mut next);
                    // JCID, property set with the extension, and the BLOB declaration.
                    decls.extend_from_slice(&start16(false, 0x18, 0));
                    decls.extend_from_slice(&fs_exguid(*oid));
                    decls.extend_from_slice(&compact_uint(4));
                    decls.extend_from_slice(&compact_uint(4));
                    decls.extend_from_slice(&compact_uint(0));
                    decls.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&start16(false, 0x16, 0));
                    datas.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&compact_uint(4));
                    datas.extend_from_slice(&u32le(*jcid));
                    let props = vec![(0x3424u32, V::Wz(extension.clone()))];
                    let (blob, _) = encode_object(&props, &mut gid);
                    decls.extend_from_slice(&start16(false, 0x18, 0));
                    decls.extend_from_slice(&fs_exguid(*oid));
                    decls.extend_from_slice(&compact_uint(1));
                    decls.extend_from_slice(&compact_uint(blob.len() as u64));
                    decls.extend_from_slice(&compact_uint(0));
                    decls.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&start16(false, 0x16, 0));
                    datas.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&compact_uint(blob.len() as u64));
                    datas.extend_from_slice(&blob);
                    decls.extend_from_slice(&start16(false, 0x05, 0));
                    decls.extend_from_slice(&fs_exguid(*oid));
                    decls.extend_from_slice(&fs_exguid(blob_id));
                    decls.extend_from_slice(&compact_uint(2));
                    decls.extend_from_slice(&compact_uint(0));
                    decls.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&start32(false, 0x1C, 0));
                    datas.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&compact_uint(0));
                    datas.extend_from_slice(&fs_exguid(blob_id));
                    let mut b = start32(false, 0x02, bytes.as_ref().map_or(0, Vec::len) as u32);
                    b.extend_from_slice(bytes.as_deref().unwrap_or(&[]));
                    blobs.extend_from_slice(&data_element(blob_id, 0x0A, &b));
                }
            }
        }
        let mut g = start16(true, 0x1D, 0);
        g.extend_from_slice(&decls);
        g.extend_from_slice(&end8(0x1D));
        g.extend_from_slice(&start16(true, 0x1E, 0));
        g.extend_from_slice(&datas);
        g.extend_from_slice(&end8(0x1E));
        elements.extend_from_slice(&data_element(group_id, 5, &g));
        elements.extend_from_slice(&blobs);
    }
    // Storage manifest: schema GUID and the data root.
    let mut sm = start16(false, 0x0C, 0);
    sm.extend_from_slice(&schema.0);
    let (rc, rs) = root_cell.unwrap_or((default_ctx(), spec.root));
    sm.extend_from_slice(&start16(false, 0x07, 0));
    sm.extend_from_slice(&fs_exguid(eg(0x84, 2)));
    sm.extend_from_slice(&cell_id(rc, rs));
    let mut index = start16(false, 0x11, 0);
    index.extend_from_slice(&fs_exguid(eg(0x52, 1)));
    index.extend_from_slice(&fs_serial());
    index.extend_from_slice(&index_body);
    out.extend_from_slice(&data_element(storage_index_id, 1, &index));
    out.extend_from_slice(&data_element(eg(0x53, 1), 2, &sm));
    out.extend_from_slice(&elements);
    out.extend_from_slice(&end8(0x15));
    out.extend_from_slice(&0x01EBu16.to_le_bytes());
    out
}

// ---------------------------------------------------------------------------------------------
// Cabinet writer

pub struct CabFile {
    pub name: String,
    pub data: Vec<u8>,
    pub folder: u16,
}

pub enum Compress {
    None,
    /// MSZIP blocks as stored deflate blocks (BTYPE 0): valid RFC 1951 data.
    MszipStored,
    /// Caller made MSZIP blocks: (compressed deflate bytes, uncompressed length).
    MszipRaw(Vec<(Vec<u8>, usize)>),
    /// LZX (type 3) frames: window size in bits and (payload, uncompressed length) per CFDATA.
    Lzx(u32, Vec<(Vec<u8>, usize)>),
}

pub fn csum(data: &[u8], seed: u32) -> u32 {
    notecraft_onenote::cab::csum_compute(data, seed)
}

/// A cabinet with one folder per distinct `folder` index (folders must be 0..n).
pub fn build_cab(files: &[CabFile], compress: Compress, utf_names: bool) -> Vec<u8> {
    let nfolders = files
        .iter()
        .map(|f| f.folder)
        .max()
        .map_or(1, |m| m as usize + 1);
    // Folder data: the concatenated file data of each folder.
    let mut folder_data: Vec<Vec<u8>> = vec![Vec::new(); nfolders];
    let mut offsets = Vec::new();
    for f in files {
        offsets.push(folder_data[f.folder as usize].len() as u32);
        folder_data[f.folder as usize].extend_from_slice(&f.data);
    }
    // CFDATA blocks per folder.
    let mut blocks: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut counts = Vec::new();
    for (fi, fd) in folder_data.iter().enumerate() {
        let mut bs = Vec::new();
        match &compress {
            Compress::None => {
                for chunk in fd.chunks(0x8000) {
                    bs.push(cfdata(chunk, chunk.len()));
                }
            }
            Compress::MszipStored => {
                for chunk in fd.chunks(0x8000) {
                    let mut body = b"CK".to_vec();
                    body.push(0x01); // BFINAL = 1, BTYPE = 00
                    body.extend_from_slice(&u16le(chunk.len() as u16));
                    body.extend_from_slice(&u16le(!(chunk.len() as u16)));
                    body.extend_from_slice(chunk);
                    bs.push(cfdata(&body, chunk.len()));
                }
            }
            Compress::Lzx(_, list) => {
                if fi == 0 {
                    for (raw, ulen) in list {
                        bs.push(cfdata(raw, *ulen));
                    }
                }
            }
            Compress::MszipRaw(list) => {
                if fi == 0 {
                    for (raw, ulen) in list {
                        let mut body = b"CK".to_vec();
                        body.extend_from_slice(raw);
                        bs.push(cfdata(&body, *ulen));
                    }
                }
            }
        }
        counts.push(bs.len() as u16);
        blocks.push(bs);
    }
    let header_len = 36;
    let folders_len = 8 * nfolders;
    let mut files_bytes = Vec::new();
    for (f, off) in files.iter().zip(&offsets) {
        files_bytes.extend_from_slice(&u32le(f.data.len() as u32));
        files_bytes.extend_from_slice(&u32le(*off));
        files_bytes.extend_from_slice(&u16le(f.folder));
        files_bytes.extend_from_slice(&u16le(0x226C));
        files_bytes.extend_from_slice(&u16le(0x59BA));
        files_bytes.extend_from_slice(&u16le(if utf_names { 0x20 | 0x80 } else { 0x20 }));
        files_bytes.extend_from_slice(f.name.as_bytes());
        files_bytes.push(0);
    }
    let coff_files = header_len + folders_len;
    let mut data_start = coff_files + files_bytes.len();
    let method: u16 = match &compress {
        Compress::None => 0,
        Compress::Lzx(bits, _) => 3 | ((*bits as u16) << 8),
        _ => 1,
    };
    let mut folder_records = Vec::new();
    for (i, bs) in blocks.iter().enumerate() {
        folder_records.extend_from_slice(&u32le(data_start as u32));
        folder_records.extend_from_slice(&u16le(counts[i]));
        folder_records.extend_from_slice(&u16le(method));
        data_start += bs.iter().map(Vec::len).sum::<usize>();
    }
    let total = data_start;
    let mut out = Vec::new();
    out.extend_from_slice(b"MSCF");
    out.extend_from_slice(&u32le(0));
    out.extend_from_slice(&u32le(total as u32));
    out.extend_from_slice(&u32le(0));
    out.extend_from_slice(&u32le(coff_files as u32));
    out.extend_from_slice(&u32le(0));
    out.push(3); // versionMinor
    out.push(1); // versionMajor
    out.extend_from_slice(&u16le(nfolders as u16));
    out.extend_from_slice(&u16le(files.len() as u16));
    out.extend_from_slice(&u16le(0)); // flags
    out.extend_from_slice(&u16le(0x0622));
    out.extend_from_slice(&u16le(0));
    out.extend_from_slice(&folder_records);
    out.extend_from_slice(&files_bytes);
    for bs in &blocks {
        for b in bs {
            out.extend_from_slice(b);
        }
    }
    assert_eq!(out.len(), total);
    out
}

/// One CFDATA record with its checksum ("Checksum Method" of the documentation).
fn cfdata(body: &[u8], uncompressed: usize) -> Vec<u8> {
    let mut hdr = u16le(body.len() as u16).to_vec();
    hdr.extend_from_slice(&u16le(uncompressed as u16));
    let sum = csum(&hdr, csum(body, 0));
    let mut v = u32le(sum).to_vec();
    v.extend_from_slice(&hdr);
    v.extend_from_slice(body);
    v
}
