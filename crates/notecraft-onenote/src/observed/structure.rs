//! Raw structural dump and comparison of two revision store files (`cargo xtask onenote-dump
//! --compare a b`, docs/onenote-write.md section 11).
//!
//! The dump is independent of the reader's leniency: it walks the bytes the way [MS-ONESTORE]
//! lays them out and prints every header field, the file node lists with the bits of each node
//! header, the transaction log, the hashed and free chunk lists, the object declarations with the
//! property ids and types of each object, the file data store, and the layout of the whole file
//! (which bytes belong to which structure, and what lies between). Each line has a `key` (the
//! structure, compared) and an `info` (identifiers, offsets, and values, not compared). Text
//! content is never printed. The comparison lists the lines that exist in one file only.
//!
//! Clean-room: published layouts plus the maintainer's own files (docs/onenote-import.md 0).

use crate::error::{Limits, Warnings};
use crate::guid::{ExGuid, Guid};
use crate::header::{GUID_FILE_FORMAT, GUID_FILE_TYPE_ONE, GUID_FILE_TYPE_ONETOC2};
use crate::propset::{parse_object_propset, PropSet, PropValue, Resolver, Stream};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// One line of the dump: the structure (`key`, compared) and the details (`info`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub key: String,
    pub info: String,
}

const MAGIC: u64 = 0xA456_7AB1_F5F7_F4C4;
const FOOTER: u64 = 0x8BC2_15C3_8233_BA4B;
const MAX_LINES: usize = 200_000;
const MAX_DEPTH: usize = 12;

fn u16_at(d: &[u8], o: usize) -> u16 {
    match d.get(o..o + 2) {
        Some(&[a, b]) => u16::from_le_bytes([a, b]),
        _ => 0,
    }
}
fn u32_at(d: &[u8], o: usize) -> u32 {
    match d.get(o..o + 4) {
        Some(&[a, b, c, e]) => u32::from_le_bytes([a, b, c, e]),
        _ => 0,
    }
}
fn u64_at(d: &[u8], o: usize) -> u64 {
    d.get(o..o + 8)
        .map(|b| {
            let mut a = [0u8; 8];
            a.copy_from_slice(b);
            u64::from_le_bytes(a)
        })
        .unwrap_or(0)
}
fn guid_at(d: &[u8], o: usize) -> Guid {
    let mut g = [0u8; 16];
    if let Some(b) = d.get(o..o + 16) {
        g.copy_from_slice(b);
    }
    Guid(g)
}
fn exguid_at(d: &[u8], o: usize) -> ExGuid {
    ExGuid::new(guid_at(d, o), u32_at(d, o + 16))
}

/// A file chunk reference as stored in the header or a fragment tail.
#[derive(Clone, Copy, Debug)]
struct Cr {
    stp: u64,
    cb: u64,
}
impl Cr {
    fn nil(&self) -> bool {
        (self.stp == u64::MAX || self.stp == u64::from(u32::MAX)) && self.cb == 0
    }
    fn zero(&self) -> bool {
        self.stp == 0 && self.cb == 0
    }
    fn word(&self) -> &'static str {
        if self.nil() {
            "nil"
        } else if self.zero() {
            "zero"
        } else {
            "set"
        }
    }
}

struct Walk<'a> {
    d: &'a [u8],
    out: Vec<Line>,
    names: HashMap<ExGuid, usize>,
    gnames: HashMap<Guid, usize>,
    /// (offset, length, kind) of every structure.
    regions: Vec<(u64, u64, String)>,
    visited: HashSet<u64>,
    /// Rule violations found while walking ([MS-ONESTORE] MUSTs and the observed layout).
    problems: Vec<String>,
    /// (stp, md5 in the declaration) of every read-only object chunk.
    ro_blobs: Vec<(u64, [u8; 16])>,
    /// (stp, hash) of every hashed chunk list descriptor.
    hashed_descs: Vec<(u64, [u8; 16])>,
}

struct RawResolver;
impl Resolver for RawResolver {
    fn resolve_all(&self, _stream: Stream, raw: &[u32]) -> Vec<ExGuid> {
        raw.iter()
            .map(|r| ExGuid::new(Guid::default(), *r))
            .collect()
    }
}

fn fid_name(id: u16) -> String {
    let n = match id {
        0x004 => "ObjectSpaceManifestRoot",
        0x008 => "ObjectSpaceManifestListReference",
        0x00C => "ObjectSpaceManifestListStart",
        0x010 => "RevisionManifestListReference",
        0x014 => "RevisionManifestListStart",
        0x01B => "RevisionManifestStart4",
        0x01C => "RevisionManifestEnd",
        0x01E => "RevisionManifestStart6",
        0x01F => "RevisionManifestStart7",
        0x021 => "GlobalIdTableStart",
        0x022 => "GlobalIdTableStart2",
        0x024 => "GlobalIdTableEntry",
        0x025 => "GlobalIdTableEntry2",
        0x026 => "GlobalIdTableEntry3",
        0x028 => "GlobalIdTableEnd",
        0x02D => "ObjectDeclarationWithRefCount",
        0x02E => "ObjectDeclarationWithRefCount2",
        0x041 => "ObjectRevisionWithRefCount",
        0x042 => "ObjectRevisionWithRefCount2",
        0x059 => "RootObjectReference2",
        0x05A => "RootObjectReference3",
        0x05C => "RevisionRoleDeclaration",
        0x05D => "RevisionRoleAndContextDeclaration",
        0x072 => "ObjectDeclarationFileData3RefCount",
        0x073 => "ObjectDeclarationFileData3LargeRefCount",
        0x07C => "ObjectDataEncryptionKeyV2",
        0x084 => "ObjectInfoDependencyOverrides",
        0x08C => "DataSignatureGroupDefinition",
        0x090 => "FileDataStoreListReference",
        0x094 => "FileDataStoreObjectReference",
        0x0A4 => "ObjectDeclaration2RefCount",
        0x0A5 => "ObjectDeclaration2LargeRefCount",
        0x0B0 => "ObjectGroupListReference",
        0x0B4 => "ObjectGroupStart",
        0x0B8 => "ObjectGroupEnd",
        0x0C2 => "HashedChunkDescriptor2",
        0x0C4 => "ReadOnlyObjectDeclaration2RefCount",
        0x0C5 => "ReadOnlyObjectDeclaration2LargeRefCount",
        0x0FF => "ChunkTerminator",
        _ => return format!("Unknown{id:#05x}"),
    };
    n.to_string()
}

impl<'a> Walk<'a> {
    fn push(&mut self, depth: usize, key: String, info: String) {
        if self.out.len() >= MAX_LINES {
            return;
        }
        let pad = "  ".repeat(depth.min(MAX_DEPTH));
        self.out.push(Line {
            key: format!("{pad}{key}"),
            info,
        });
    }

    fn region(&mut self, off: u64, len: u64, kind: impl Into<String>) {
        self.regions.push((off, len, kind.into()));
    }

    fn ex(&mut self, e: ExGuid) -> String {
        if e.is_null() {
            return "null".into();
        }
        let next = self.gnames.len() + 1;
        let g = *self.gnames.entry(e.guid).or_insert(next);
        let _ = &self.names;
        format!("g{g}.{}", e.n)
    }

    fn gu(&mut self, g: Guid) -> String {
        if g.is_zero() {
            return "zero".into();
        }
        let next = self.gnames.len() + 1;
        let n = *self.gnames.entry(g).or_insert(next);
        format!("g{n}")
    }

    fn header(&mut self) -> Option<[Cr; 4]> {
        let d = self.d;
        self.region(0, 1024.min(d.len() as u64), "header");
        let ty = guid_at(d, 0);
        let tyname = if ty == GUID_FILE_TYPE_ONE {
            "one"
        } else if ty == GUID_FILE_TYPE_ONETOC2 {
            "onetoc2"
        } else {
            "unknown"
        };
        self.push(0, format!("header guidFileType {tyname}"), String::new());
        let gf = guid_at(d, 16);
        let gfs = self.gu(gf);
        self.push(0, "header guidFile (unique)".into(), gfs);
        let gl = guid_at(d, 32);
        self.push(
            0,
            format!("header guidLegacyFileVersion zero={}", gl.is_zero()),
            String::new(),
        );
        let fmt = guid_at(d, 48);
        self.push(
            0,
            format!(
                "header guidFileFormat revision-store={}",
                fmt == GUID_FILE_FORMAT
            ),
            String::new(),
        );
        for (i, n) in [
            "ffvLastCodeThatWroteToThisFile",
            "ffvOldestCodeThatHasWrittenToThisFile",
            "ffvNewestCodeThatHasWrittenToThisFile",
            "ffvOldestCodeThatMayReadThisFile",
        ]
        .iter()
        .enumerate()
        {
            self.push(
                0,
                format!("header {n} {:#x}", u32_at(d, 64 + 4 * i)),
                String::new(),
            );
        }
        let c32 = |o: usize| Cr {
            stp: u64::from(u32_at(d, o)),
            cb: u64::from(u32_at(d, o + 4)),
        };
        for (n, o) in [
            ("fcrLegacyFreeChunkList", 80usize),
            ("fcrLegacyTransactionLog", 88),
        ] {
            let c = c32(o);
            self.push(
                0,
                format!("header {n} {}", c.word()),
                format!("{:#x},{}", c.stp, c.cb),
            );
        }
        self.push(
            0,
            format!("header cTransactionsInLog {}", u32_at(d, 96)),
            String::new(),
        );
        self.push(
            0,
            format!("header cbLegacyExpectedFileLength {}", u32_at(d, 100)),
            String::new(),
        );
        self.push(
            0,
            format!(
                "header rgbPlaceholder zero={}",
                d.get(104..112).is_some_and(|b| b.iter().all(|x| *x == 0))
            ),
            String::new(),
        );
        let c = c32(112);
        self.push(
            0,
            format!("header fcrLegacyFileNodeListRoot {}", c.word()),
            String::new(),
        );
        self.push(
            0,
            format!("header cbLegacyFreeSpaceInFreeChunkList {}", u32_at(d, 120)),
            String::new(),
        );
        self.push(
            0,
            format!("header flags {:#010x}", u32_at(d, 124)),
            String::new(),
        );
        let anc = guid_at(d, 128);
        let ancs = self.gu(anc);
        self.push(
            0,
            format!("header guidAncestor zero={}", anc.is_zero()),
            ancs,
        );
        self.push(
            0,
            format!("header crcName {:#x}", u32_at(d, 144)),
            String::new(),
        );
        let c64 = |o: usize| Cr {
            stp: u64_at(d, o),
            cb: u64::from(u32_at(d, o + 8)),
        };
        let hashed = c64(148);
        let tx = c64(160);
        let root = c64(172);
        let free = c64(184);
        for (n, c) in [
            ("fcrHashedChunkList", hashed),
            ("fcrTransactionLog", tx),
            ("fcrFileNodeListRoot", root),
            ("fcrFreeChunkList", free),
        ] {
            self.push(
                0,
                format!("header {n} {} cb={}", c.word(), c.cb),
                format!("stp={:#x}", c.stp),
            );
        }
        let exp = u64_at(d, 196);
        self.push(
            0,
            format!(
                "header cbExpectedFileLength matches={}",
                exp == d.len() as u64
            ),
            format!("{exp} actual {}", d.len()),
        );
        self.push(
            0,
            format!("header cbFreeSpaceOnDisk {}", u64_at(d, 204)),
            String::new(),
        );
        let gv = guid_at(d, 212);
        let gvs = self.gu(gv);
        self.push(
            0,
            format!("header guidFileVersion zero={}", gv.is_zero()),
            gvs,
        );
        self.push(
            0,
            format!("header nFileVersionGeneration {}", u64_at(d, 228)),
            String::new(),
        );
        let gd = guid_at(d, 236);
        let gds = self.gu(gd);
        self.push(
            0,
            format!("header guidDenyReadFileVersion zero={}", gd.is_zero()),
            gds,
        );
        self.push(
            0,
            format!("header grfDebugLogFlags {:#x}", u32_at(d, 252)),
            String::new(),
        );
        for (n, o) in [
            ("fcrDebugLogA", 256usize),
            ("fcrAllocVerificationFreeChunkList", 268),
        ] {
            let c = c64(o);
            self.push(0, format!("header {n} {}", c.word()), String::new());
        }
        for (i, n) in [
            "bnCreated",
            "bnLastWroteToThisFile",
            "bnOldestWritten",
            "bnNewestWritten",
        ]
        .iter()
        .enumerate()
        {
            self.push(
                0,
                format!("header {n} {}", u32_at(d, 280 + 4 * i)),
                String::new(),
            );
        }
        self.push(
            0,
            format!(
                "header rgbReserved zero={}",
                d.get(296..1024).is_some_and(|b| b.iter().all(|x| *x == 0))
            ),
            String::new(),
        );
        Some([hashed, tx, root, free])
    }

    fn tx_log(&mut self, tx: Cr) {
        let d = self.d;
        let Some(b) = sub(d, tx.stp, tx.cb) else {
            self.push(0, "txlog out of file".into(), String::new());
            return;
        };
        self.region(tx.stp, tx.cb, "transaction-log");
        let mut o = 0usize;
        let mut line = String::new();
        let mut txn = 0usize;
        let mut zero_entries = 0usize;
        let mut cur = String::new();
        // The last 12 bytes are the next fragment reference.
        let end = b.len().saturating_sub(12);
        while o + 8 <= end {
            let id = u32_at(b, o);
            let v = u32_at(b, o + 4);
            o += 8;
            if id == 0 && v == 0 {
                zero_entries += 1;
                continue;
            }
            if id == 1 {
                txn += 1;
                let _ = write!(line, "{cur}| ");
                cur.clear();
                self.push(1, format!("txn {txn} sentinel"), format!("crc {v:#010x}"));
            } else {
                let _ = write!(cur, "[{id:#x}:{v}]");
                self.push(
                    1,
                    format!("txn {} entry list {id:#x} count {v}", txn + 1),
                    String::new(),
                );
            }
        }
        let next = Cr {
            stp: u64_at(b, end),
            cb: u64::from(u32_at(b, end + 8)),
        };
        self.push(
            1,
            format!(
                "txlog fragment size={} transactions={txn} zero-entries={zero_entries} next={}",
                tx.cb,
                next.word()
            ),
            String::new(),
        );
    }

    /// Decode the fnd data of one node into key text and info text.
    fn node_body(&mut self, id: u16, r: &[u8]) -> (String, String) {
        let mut key = String::new();
        let mut info = String::new();
        match id {
            0x004 | 0x00C | 0x0B0 | 0x0B4 | 0x08C => {
                let e = exguid_at(r, 0);
                info = self.ex(e);
                let _ = write!(key, " extra={}", r.len().saturating_sub(20));
            }
            0x008 => {
                let e = exguid_at(r, 0);
                info = self.ex(e);
            }
            0x014 => {
                let e = exguid_at(r, 0);
                info = self.ex(e);
                let _ = write!(key, " nInstance={}", u32_at(r, 20));
            }
            0x01E | 0x01F => {
                let a = exguid_at(r, 0);
                let b = exguid_at(r, 20);
                let role = u32_at(r, 40);
                let ctx = u16_at(r, 44);
                let _ = write!(
                    key,
                    " dependent-null={} role={role} odcsDefault={ctx:#x}",
                    b.is_null()
                );
                info = format!("rid {} dep {}", self.ex(a), self.ex(b));
                if id == 0x01F {
                    let g = exguid_at(r, 46);
                    let _ = write!(key, " gctxid-null={}", g.is_null());
                    let gs = self.ex(g);
                    let _ = write!(info, " gctx {gs}");
                }
            }
            0x01B => {
                let a = exguid_at(r, 0);
                let b = exguid_at(r, 20);
                let _ = write!(
                    key,
                    " dependent-null={} time={} role={} declcount={}",
                    b.is_null(),
                    u64_at(r, 40) != 0,
                    u32_at(r, 48),
                    u16_at(r, 52)
                );
                info = format!("rid {}", self.ex(a));
            }
            0x021 => {
                let _ = write!(key, " reserved={}", r.first().copied().unwrap_or(0));
            }
            0x024 => {
                let g = guid_at(r, 4);
                let gs = self.gu(g);
                let _ = write!(key, " index={}", u32_at(r, 0));
                info = gs;
            }
            0x025 => {
                let _ = write!(key, " index={} counts", u32_at(r, 0));
            }
            0x059 => {
                let _ = write!(key, " compact={:#x} role={}", u32_at(r, 0), u32_at(r, 4));
            }
            0x05A => {
                let e = exguid_at(r, 0);
                let _ = write!(key, " role={}", u32_at(r, 20));
                info = self.ex(e);
            }
            0x05C | 0x05D => {
                let e = exguid_at(r, 0);
                let _ = write!(key, " role={}", u32_at(r, 20));
                info = self.ex(e);
                if id == 0x05D {
                    let c = exguid_at(r, 24);
                    let cs = self.ex(c);
                    let _ = write!(info, " ctx {cs}");
                }
            }
            0x084 => {
                let _ = write!(
                    key,
                    " c8={} c32={} crc-bytes={}",
                    u32_at(r, 0),
                    u32_at(r, 4),
                    r.len()
                );
                info = format!("crc {:#010x}", u32_at(r, 8));
            }
            0x090 | 0x010 | 0x0FF | 0x01C | 0x028 | 0x022 | 0x0B8 => {
                let _ = write!(key, " extra={}", r.len());
            }
            0x094 => {
                let g = guid_at(r, 0);
                info = self.gu(g);
            }
            0x0C2 => {
                info = format!("hash {}", hexs(r.get(..16).unwrap_or(&[])));
                let _ = write!(key, " extra={}", r.len().saturating_sub(16));
            }
            0x0A4 | 0x0A5 | 0x0C4 | 0x0C5 | 0x02D | 0x02E => {
                let large = id == 0x0A5 || id == 0x0C5;
                let ro = id == 0x0C4 || id == 0x0C5;
                if id == 0x02D {
                    // ObjectDeclarationWithRefCountFNDX: oid u32, jcid u16 index, flags, 3 zero, cRef u8.
                    let _ = write!(
                        key,
                        " jcidIndex={:#06x} flags={:#04x} cRef={}",
                        u16_at(r, 4),
                        r.get(6).copied().unwrap_or(0),
                        r.get(10).copied().unwrap_or(0)
                    );
                } else {
                    let jcid = u32_at(r, 4);
                    let flags = r.get(8).copied().unwrap_or(0);
                    let (cref, used) = if large {
                        (u32_at(r, 9), 13)
                    } else {
                        (u32::from(r.get(9).copied().unwrap_or(0)), 10)
                    };
                    let _ = write!(
                        key,
                        " jcid={jcid:#010x} hasOid={} hasOsid={} reserved={:#04x} cRef={cref} bytes={}",
                        flags & 1,
                        (flags >> 1) & 1,
                        flags >> 2,
                        r.len()
                    );
                    if ro {
                        info = format!("md5 {}", hexs(r.get(used..used + 16).unwrap_or(&[])));
                    }
                }
                let _ = write!(info, " oid {:#x}", u32_at(r, 0));
            }
            0x072 | 0x073 => {
                let _ = write!(
                    key,
                    " jcid={:#010x} cRef={} bytes={}",
                    u32_at(r, 4),
                    u32_at(r, 8),
                    r.len()
                );
            }
            0x041 | 0x042 => {
                let _ = write!(key, " bytes={}", r.len());
            }
            _ => {
                let _ = write!(key, " bytes={}", r.len());
            }
        }
        (key, info)
    }

    fn walk_list(&mut self, first: Cr, label: &str, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let d = self.d;
        let mut frag = first;
        let mut seq = 0u32;
        let mut pending: Vec<(u16, Cr, usize)> = Vec::new();
        let mut objects: Vec<(u16, Cr, Vec<u8>)> = Vec::new();
        loop {
            if !self.visited.insert(frag.stp) {
                self.push(depth, format!("{label} fragment cycle"), String::new());
                return;
            }
            let Some(b) = sub(d, frag.stp, frag.cb) else {
                self.push(
                    depth,
                    format!("{label} fragment outside the file cb={}", frag.cb),
                    format!("stp={:#x}", frag.stp),
                );
                return;
            };
            if b.len() < 36 {
                self.push(
                    depth,
                    format!("{label} fragment too small cb={}", frag.cb),
                    String::new(),
                );
                return;
            }
            self.region(frag.stp, frag.cb, format!("list-fragment {label}"));
            let magic_ok = u64_at(b, 0) == MAGIC;
            let lid = u32_at(b, 8);
            let sq = u32_at(b, 12);
            let tail = b.len() - 20;
            let next = Cr {
                stp: u64_at(b, tail),
                cb: u64::from(u32_at(b, tail + 8)),
            };
            let foot_ok = u64_at(b, tail + 12) == FOOTER;
            let mut p = 16usize;
            let mut nodes = 0usize;
            let mut pad = 0usize;
            let mut ended_terminator = false;
            let mut nodelines: Vec<(String, String)> = Vec::new();
            while p + 4 <= tail {
                let h = u32_at(b, p);
                if h == 0 {
                    pad = tail - p;
                    break;
                }
                let fid = (h & 0x3FF) as u16;
                let size = ((h >> 10) & 0x1FFF) as usize;
                let sf = (h >> 23) & 3;
                let cf = (h >> 25) & 3;
                let bt = (h >> 27) & 0xF;
                let res = h >> 31;
                if size < 4 || p + size > tail {
                    nodelines.push((format!("{} bad size {size}", fid_name(fid)), String::new()));
                    pad = tail - p;
                    break;
                }
                let body = b.get(p + 4..p + size).unwrap_or(&[]);
                let mut off = 0usize;
                let mut rf: Option<Cr> = None;
                if (bt == 1 || bt == 2) && fid != 0xFF {
                    let (stp, so) = match sf {
                        0 => (u64_at(body, 0), 8usize),
                        1 => (u64::from(u32_at(body, 0)), 4),
                        2 => (u64::from(u16_at(body, 0)) * 8, 2),
                        _ => (u64::from(u32_at(body, 0)) * 8, 4),
                    };
                    let (cb, co) = match cf {
                        0 => (u64::from(u32_at(body, so)), 4usize),
                        1 => (u64_at(body, so), 8),
                        2 => (u64::from(body.get(so).copied().unwrap_or(0)) * 8, 1),
                        _ => (u64::from(u16_at(body, so)) * 8, 2),
                    };
                    off = so + co;
                    rf = Some(Cr { stp, cb });
                }
                let rest = body.get(off..).unwrap_or(&[]);
                let (k, i) = self.node_body(fid, rest);
                let refkey = rf
                    .map(|r| format!(" ref-cb={} refbits=({sf},{cf})", r.cb))
                    .unwrap_or_default();
                nodelines.push((
                    format!(
                        "{} size={size} bits=(sf{sf},cf{cf},bt{bt},res{res}){refkey}{k}",
                        fid_name(fid)
                    ),
                    format!("{i} @{:#x}", frag.stp as usize + p),
                ));
                if let Some(r) = rf {
                    if fid == 0xC2 {
                        let mut h = [0u8; 16];
                        if let Some(x) = rest.get(..16) {
                            h.copy_from_slice(x);
                        }
                        self.hashed_descs.push((r.stp, h));
                    }
                    pending.push((fid, r, p));
                    if matches!(fid, 0x0A4 | 0x0A5 | 0x0C4 | 0x0C5 | 0x02D | 0x02E) {
                        objects.push((fid, r, rest.to_vec()));
                    }
                }
                nodes += 1;
                p += size;
                if fid == 0xFF {
                    ended_terminator = true;
                    break;
                }
            }
            let leftover = tail.saturating_sub(p);
            self.push(
                depth,
                format!(
                    "{label} fragment seq={sq} size={} nodes={nodes} leftover={leftover} zero-pad={pad} terminator={ended_terminator} magic={magic_ok} footer={foot_ok} next={} seq-ok={}",
                    frag.cb,
                    next.word(),
                    sq == seq
                ),
                format!("list id {lid:#x} @{:#x}", frag.stp),
            );
            for (k, i) in nodelines {
                self.push(depth + 1, k, i);
            }
            if !magic_ok || !foot_ok || sq != seq {
                self.problems.push(format!(
                    "{label}: fragment at {:#x} has a bad magic, footer, or sequence",
                    frag.stp
                ));
            }
            let continues = !(next.nil() || next.zero());
            if continues && !ended_terminator {
                self.problems.push(format!(
                    "{label}: fragment at {:#x} continues without a chunk terminator",
                    frag.stp
                ));
            }
            if !frag.cb.is_multiple_of(8) || !frag.stp.is_multiple_of(8) {
                self.problems.push(format!(
                    "{label}: fragment at {:#x} is not 8 byte aligned",
                    frag.stp
                ));
            }
            seq += 1;
            if next.nil() || next.zero() {
                break;
            }
            frag = next;
        }
        // Children after the whole list was printed: lists, property sets, data.
        for (fid, r, _) in pending {
            let name = fid_name(fid);
            match fid {
                0x008 | 0x010 | 0x0B0 | 0x090 => {
                    self.walk_list(r, &name, depth + 2);
                }
                0x0C2 | 0x094 => {}
                _ => {}
            }
        }
        for (fid, r, rest) in objects {
            self.object_chunk(fid, r, &rest, depth + 2);
        }
    }

    fn object_chunk(&mut self, fid: u16, r: Cr, decl: &[u8], depth: usize) {
        let d = self.d;
        let Some(b) = sub(d, r.stp, r.cb) else {
            self.push(
                depth,
                format!("object chunk outside the file cb={}", r.cb),
                String::new(),
            );
            return;
        };
        self.region(r.stp, r.cb, "object-propset");
        if fid != 0x02D {
            let jc = u32_at(decl, 4);
            let ro = jc & 0x0010_0000 != 0;
            let ro_node = matches!(fid, 0x0C4 | 0x0C5);
            if ro != ro_node {
                self.problems.push(format!(
                    "object with JCID {jc:#010x} is declared with {} (read-only objects use 0x0C4 or 0x0C5)",
                    fid_name(fid)
                ));
            }
            if ro_node {
                let used = if fid == 0x0C5 { 13 } else { 10 };
                let mut h = [0u8; 16];
                if let Some(x) = decl.get(used..used + 16) {
                    h.copy_from_slice(x);
                }
                self.ro_blobs.push((r.stp, h));
            }
        }
        let h0 = u32_at(b, 0);
        let count = h0 & 0x00FF_FFFF;
        let ext = (h0 >> 30) & 1;
        let nosid = (h0 >> 31) & 1;
        let lim = Limits::default();
        let mut w = Warnings::default();
        match parse_object_propset(b, r.stp, &RawResolver, &lim, &mut w) {
            Ok(ps) => {
                if fid != 0x02D {
                    let jc = u32_at(decl, 4);
                    self.problems.extend(object_rules(jc, &ps));
                }
                let mut summary = String::new();
                prop_summary(&ps, &mut summary, 0);
                self.push(
                    depth,
                    format!(
                        "object {} jcid={:#010x} size={} oids={count} extended={ext} osid-absent={nosid} len%8={}{}",
                        fid_name(fid),
                        if fid == 0x02D { u32::from(u16_at(decl, 4)) } else { u32_at(decl, 4) },
                        r.cb,
                        r.cb % 8,
                        summary
                    ),
                    String::new(),
                );
            }
            Err(e) => self.push(
                depth,
                format!("object {} unreadable size={}", fid_name(fid), r.cb),
                format!("{e}"),
            ),
        }
    }

    fn hashed(&mut self, c: Cr) {
        if c.nil() || c.zero() {
            return;
        }
        self.walk_list(c, "HashedChunkList", 0);
    }

    fn free(&mut self, c: Cr) {
        if c.nil() || c.zero() {
            return;
        }
        self.region(c.stp, c.cb, "free-chunk-list");
        self.push(0, format!("free chunk list cb={}", c.cb), String::new());
    }

    fn file_data(&mut self, list: Cr) {
        let d = self.d;
        // The list was walked; read its nodes again to find the objects.
        let mut seen = HashSet::new();
        let mut frag = list;
        let mut refs: Vec<(Cr, Guid)> = Vec::new();
        for _ in 0..64 {
            let Some(b) = sub(d, frag.stp, frag.cb) else {
                break;
            };
            if b.len() < 36 || !seen.insert(frag.stp) {
                break;
            }
            let tail = b.len() - 20;
            let mut p = 16usize;
            while p + 4 <= tail {
                let h = u32_at(b, p);
                if h == 0 {
                    break;
                }
                let fid = (h & 0x3FF) as u16;
                let size = ((h >> 10) & 0x1FFF) as usize;
                if size < 4 || p + size > tail {
                    break;
                }
                let sf = (h >> 23) & 3;
                let cf = (h >> 25) & 3;
                let body = b.get(p + 4..p + size).unwrap_or(&[]);
                if fid == 0x094 {
                    let (stp, so) = match sf {
                        0 => (u64_at(body, 0), 8usize),
                        1 => (u64::from(u32_at(body, 0)), 4),
                        2 => (u64::from(u16_at(body, 0)) * 8, 2),
                        _ => (u64::from(u32_at(body, 0)) * 8, 4),
                    };
                    let (cb, co) = match cf {
                        0 => (u64::from(u32_at(body, so)), 4usize),
                        1 => (u64_at(body, so), 8),
                        2 => (u64::from(body.get(so).copied().unwrap_or(0)) * 8, 1),
                        _ => (u64::from(u16_at(body, so)) * 8, 2),
                    };
                    refs.push((Cr { stp, cb }, guid_at(body, so + co)));
                }
                p += size;
                if fid == 0xFF {
                    break;
                }
            }
            let next = Cr {
                stp: u64_at(b, tail),
                cb: u64::from(u32_at(b, tail + 8)),
            };
            if next.nil() || next.zero() {
                break;
            }
            frag = next;
        }
        for (r, g) in refs {
            let Some(b) = sub(d, r.stp, r.cb) else {
                self.push(1, "file data object outside the file".into(), String::new());
                continue;
            };
            self.region(r.stp, r.cb, "file-data-object");
            let len = u64_at(b, 16);
            let tailg = b.len().saturating_sub(16);
            let gs = self.gu(g);
            self.push(
                1,
                format!(
                    "file data object size={} len%8={} header-guid-const={} footer-guid-const={} pad={}",
                    r.cb,
                    r.cb % 8,
                    guid_at(b, 0) == crate::store::GUID_FDSO_HEADER,
                    guid_at(b, tailg) == crate::store::GUID_FDSO_FOOTER,
                    (r.cb as i64) - 36 - 16 - len as i64
                ),
                gs,
            );
            let _ = len;
        }
    }

    fn layout(&mut self) {
        let mut regions = std::mem::take(&mut self.regions);
        regions.sort_by_key(|r| (r.0, r.1));
        let mut pos = 0u64;
        let total = self.d.len() as u64;
        let mut lines = Vec::new();
        for (off, len, kind) in &regions {
            if *off > pos {
                let zero = sub(self.d, pos, off - pos).is_some_and(|b| b.iter().all(|x| *x == 0));
                lines.push((
                    format!(
                        "layout gap zero={zero} align8={}",
                        (off - pos).is_multiple_of(8)
                    ),
                    format!("{} bytes @{pos:#x}", off - pos),
                ));
            } else if *off < pos {
                lines.push((format!("layout overlap {kind}"), format!("@{off:#x}")));
            }
            lines.push((
                format!("layout {kind} start-align={}", align_of(*off)),
                format!("{len} bytes @{off:#x}"),
            ));
            pos = pos.max(off + len);
        }
        if pos < total {
            let zero = sub(self.d, pos, total - pos).is_some_and(|b| b.iter().all(|x| *x == 0));
            lines.push((
                format!("layout trailing zero={zero}"),
                format!("{} bytes @{pos:#x}", total - pos),
            ));
        }
        for (k, i) in lines {
            self.push(0, k, i);
        }
    }
}

fn align_of(off: u64) -> u64 {
    let mut a = 1u64;
    while a < 4096 && off.is_multiple_of(a * 2) {
        a *= 2;
    }
    a
}

fn hexs(b: &[u8]) -> String {
    let mut s = String::new();
    for x in b {
        let _ = write!(s, "{x:02x}");
    }
    s
}

fn sub(d: &[u8], start: u64, len: u64) -> Option<&[u8]> {
    let s = usize::try_from(start).ok()?;
    let l = usize::try_from(len).ok()?;
    d.get(s..s.checked_add(l)?)
}

fn prop_summary(ps: &PropSet, out: &mut String, depth: usize) {
    if depth > 3 {
        return;
    }
    out.push_str(" [");
    for (i, p) in ps.props.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{:#06x}:{}", p.id, p.ty);
        match &p.value {
            PropValue::Bool(b) => {
                let _ = write!(out, "={b}");
            }
            PropValue::U8(v) => {
                let _ = write!(out, "={v}");
            }
            PropValue::U16(v) => {
                let _ = write!(out, "={v}");
            }
            PropValue::U32(v) => {
                let _ = write!(out, "={v}");
            }
            PropValue::Bytes(b) => {
                let _ = write!(out, "=len{}", b.len());
            }
            PropValue::Oids(v) | PropValue::Osids(v) | PropValue::Contexts(v) => {
                let _ = write!(out, "=n{}", v.len());
            }
            PropValue::Array(a) => {
                let _ = write!(out, "=n{}", a.len());
                if let Some(f) = a.first() {
                    prop_summary(f, out, depth + 1);
                }
            }
            PropValue::Set(s) => prop_summary(s, out, depth + 1),
            _ => {}
        }
    }
    out.push(']');
}

/// Build the structural dump of a revision store file.
pub fn structure(bytes: &[u8]) -> Vec<Line> {
    let mut w = Walk {
        d: bytes,
        out: Vec::new(),
        names: HashMap::new(),
        gnames: HashMap::new(),
        regions: Vec::new(),
        visited: HashSet::new(),
        problems: Vec::new(),
        ro_blobs: Vec::new(),
        hashed_descs: Vec::new(),
    };
    w.push(
        0,
        format!("file length%8={}", bytes.len() % 8),
        format!("{} bytes", bytes.len()),
    );
    if bytes.len() < 1024 {
        w.push(0, "file shorter than the header".into(), String::new());
        return w.out;
    }
    let Some([hashed, tx, root, free]) = w.header() else {
        return w.out;
    };
    w.tx_log(tx);
    if !root.nil() && !root.zero() {
        w.walk_list(root, "Root", 0);
    }
    // The file data store list reference sits in the root list: find it.
    let mut fds: Option<Cr> = None;
    if let Some(b) = sub(bytes, root.stp, root.cb) {
        if b.len() >= 36 {
            let tail = b.len() - 20;
            let mut p = 16usize;
            while p + 4 <= tail {
                let h = u32_at(b, p);
                if h == 0 {
                    break;
                }
                let fid = (h & 0x3FF) as u16;
                let size = ((h >> 10) & 0x1FFF) as usize;
                if size < 4 || p + size > tail {
                    break;
                }
                if fid == 0x090 {
                    let sf = (h >> 23) & 3;
                    let cf = (h >> 25) & 3;
                    let body = b.get(p + 4..p + size).unwrap_or(&[]);
                    let (stp, so) = match sf {
                        0 => (u64_at(body, 0), 8usize),
                        1 => (u64::from(u32_at(body, 0)), 4),
                        2 => (u64::from(u16_at(body, 0)) * 8, 2),
                        _ => (u64::from(u32_at(body, 0)) * 8, 4),
                    };
                    let cb = match cf {
                        0 => u64::from(u32_at(body, so)),
                        1 => u64_at(body, so),
                        2 => u64::from(body.get(so).copied().unwrap_or(0)) * 8,
                        _ => u64::from(u16_at(body, so)) * 8,
                    };
                    fds = Some(Cr { stp, cb });
                }
                p += size;
                if fid == 0xFF {
                    break;
                }
            }
        }
    }
    if let Some(f) = fds {
        w.file_data(f);
    }
    w.hashed(hashed);
    w.free(free);
    w.layout();
    w.cross_checks(bytes, !hashed.nil() && !hashed.zero());
    w.out
}

impl Walk<'_> {
    /// Checks that need the whole walk: hashes and the hashed chunk list.
    fn cross_checks(&mut self, bytes: &[u8], has_hashed_list: bool) {
        use crate::write::md5::md5;
        let ro = std::mem::take(&mut self.ro_blobs);
        let hashed = std::mem::take(&mut self.hashed_descs);
        for (stp, h) in &hashed {
            let blob = self.chunk_at(bytes, *stp, &ro);
            if let Some(b) = blob {
                if md5(b) != *h {
                    self.problems.push(format!(
                        "hashed chunk list entry for {stp:#x} is not the MD5 of the chunk"
                    ));
                }
            } else {
                self.problems.push(format!(
                    "hashed chunk list entry {stp:#x} is not a read-only object chunk"
                ));
            }
        }
        if !ro.is_empty() && !has_hashed_list {
            self.problems
                .push("read-only objects without a hashed chunk list".into());
        }
        for (stp, _) in &ro {
            if has_hashed_list && !hashed.iter().any(|(s, _)| s == stp) {
                self.problems.push(format!(
                    "read-only chunk at {stp:#x} is missing in the hashed chunk list"
                ));
            }
        }
    }

    fn chunk_at<'b>(&self, bytes: &'b [u8], stp: u64, ro: &[(u64, [u8; 16])]) -> Option<&'b [u8]> {
        let _ = ro;
        let cb = self
            .regions
            .iter()
            .find(|r| r.0 == stp && r.2 == "object-propset")
            .map(|r| r.1)?;
        sub(bytes, stp, cb)
    }
}

/// Required properties of the objects the writer makes ([MS-ONE] 2.2.25 jcidNumberListNode,
/// 2.2.32 jcidEmbeddedFileNode, 2.2.41 and 2.2.42 note tags, 2.3.89 NoteTagCreated). OneNote
/// refuses a file whose objects miss them (observed: a list without ListFont and an attachment
/// without an icon were refused; docs/onenote-write.md section 12).
pub fn object_rules(jc: u32, ps: &PropSet) -> Vec<String> {
    let has = |id: u32| ps.props.iter().any(|p| p.id == id);
    let mut out = Vec::new();
    let need = |out: &mut Vec<String>, what: &str, ids: &[u32]| {
        for id in ids {
            if !ps.props.iter().any(|p| p.id == *id) {
                out.push(format!(
                    "{what} (JCID {jc:#010x}) has no property {id:#06x}"
                ));
            }
        }
    };
    match jc {
        0x0006_0012 => {
            need(&mut out, "list node", &[0x1C1A]);
            // Exactly one of ListFont and Font.
            if has(0x1C52) == has(0x1C0A) {
                out.push(format!(
                    "list node (JCID {jc:#010x}) must have exactly one of ListFont and Font"
                ));
            }
        }
        0x0006_0035 => need(&mut out, "embedded file", &[0x1C3F, 0x1C22]),
        0x0012_0043 => need(
            &mut out,
            "note tag definition",
            &[0x3463, 0x3464, 0x3467, 0x3473],
        ),
        _ => {}
    }
    for p in &ps.props {
        if p.id != crate::pid::prop::NOTE_TAG_STATES {
            continue;
        }
        if let PropValue::Array(sets) = &p.value {
            for st in sets {
                let any = |id: u32| st.props.iter().any(|q| q.id == id);
                for (id, name) in [
                    (0x346E_u32, "NoteTagCreated"),
                    (0x346F, "NoteTagCompleted"),
                    (0x3470, "ActionItemStatus"),
                ] {
                    if !any(id) {
                        out.push(format!("a note tag state has no {name}"));
                    }
                }
                let normal = any(0x3488);
                let task = any(0x3463);
                if normal == task {
                    out.push(
                        "a note tag state needs a definition (normal) or an ActionItemType (task), not both"
                            .into(),
                    );
                }
            }
        }
    }
    out
}

/// The rule violations found by the structural walk: fragment form, read-only declarations and
/// their hashes, and the hashed chunk list. The same checks `cargo xtask onenote-dump
/// --structure` prints as lines; an empty list means none was found.
pub fn rule_problems(bytes: &[u8]) -> Vec<String> {
    let mut w = Walk {
        d: bytes,
        out: Vec::new(),
        names: HashMap::new(),
        gnames: HashMap::new(),
        regions: Vec::new(),
        visited: HashSet::new(),
        problems: Vec::new(),
        ro_blobs: Vec::new(),
        hashed_descs: Vec::new(),
    };
    if bytes.len() < 1024 {
        return vec!["file shorter than the header".into()];
    }
    let Some([hashed, tx, root, free]) = w.header() else {
        return w.problems;
    };
    w.tx_log(tx);
    if !root.nil() && !root.zero() {
        w.walk_list(root, "Root", 0);
    }
    w.hashed(hashed);
    w.free(free);
    w.cross_checks(bytes, !hashed.nil() && !hashed.zero());
    w.problems
}

/// Render a dump as text (key, then details after a tab).
pub fn render(lines: &[Line]) -> String {
    let mut s = String::new();
    for l in lines {
        s.push_str(&l.key);
        if !l.info.is_empty() {
            s.push_str("\t# ");
            s.push_str(&l.info);
        }
        s.push('\n');
    }
    s
}

/// Compare two files: lines present in only one of them, in file order, found with a longest
/// common subsequence over the keys. Identical files give "no structural differences".
pub fn compare(a: &[u8], b: &[u8]) -> String {
    let la = structure(a);
    let lb = structure(b);
    let n = la.len();
    let m = lb.len();
    let mut out = String::new();
    if n.saturating_mul(m) > 40_000_000 {
        out.push_str("files too large to compare line by line\n");
        return out;
    }
    // dp[i][j] = LCS length of la[i..] and lb[j..]
    let w = m + 1;
    let same = |i: usize, j: usize| match (la.get(i), lb.get(j)) {
        (Some(x), Some(y)) => x.key == y.key,
        _ => false,
    };
    let mut dp = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let at = |k: usize| dp.get(k).copied().unwrap_or(0);
            let v = if same(i, j) {
                at((i + 1) * w + j + 1) + 1
            } else {
                at((i + 1) * w + j).max(at(i * w + j + 1))
            };
            if let Some(c) = dp.get_mut(i * w + j) {
                *c = v;
            }
        }
    }
    let (mut i, mut j) = (0usize, 0usize);
    let mut diffs = 0usize;
    while i < n || j < m {
        let at = |k: usize| dp.get(k).copied().unwrap_or(0);
        if i < n && j < m && same(i, j) {
            i += 1;
            j += 1;
        } else if j >= m || (i < n && at((i + 1) * w + j) >= at(i * w + j + 1)) {
            if let Some(l) = la.get(i) {
                let _ = writeln!(out, "A only: {}\t# {}", l.key, l.info);
            }
            diffs += 1;
            i += 1;
        } else {
            if let Some(l) = lb.get(j) {
                let _ = writeln!(out, "B only: {}\t# {}", l.key, l.info);
            }
            diffs += 1;
            j += 1;
        }
    }
    let _ = writeln!(
        out,
        "{} lines in A, {} lines in B, {diffs} structural differences",
        n, m
    );
    out
}
