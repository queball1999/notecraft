//! The structure dump behind `cargo xtask onenote-dump <file>` (docs/onenote-import.md section 13).
//!
//! Prints object spaces, JCIDs, property ids, types, and sizes. Text content is never printed
//! unless `DumpOptions::text` is set; byte properties show their length, and their first bytes
//! only with `DumpOptions::bytes`. The dump is a developer tool: it is bounded by the reader
//! limits and never panics.

use crate::error::{ReadOptions, Warnings};
use crate::guid::ExGuid;
use crate::header::{sniff, FileKind};
use crate::pid::prop;
use crate::propset::{PropSet, PropValue};
use crate::read::open_store;
use crate::store::{DeclBody, Store, View, ViewObj};
use std::collections::HashMap;
use std::fmt::Write;

/// What the dump prints.
#[derive(Debug, Clone, Default)]
pub struct DumpOptions {
    /// Print the first bytes of byte properties (hex), up to `bytes_max`.
    pub bytes: bool,
    /// Print the text of string properties (off by default: personal content).
    pub text: bool,
    /// Maximum bytes of one byte property to print when `bytes` is set (0 means 64).
    pub bytes_max: usize,
    /// Also list every revision of every object space with the JCIDs it declares.
    pub revisions: bool,
    /// Show the objects of this revision index (in file order) of every space instead of the
    /// active view. Revisions without a dependency are shown alone.
    pub revision: Option<usize>,
}

struct Names {
    map: HashMap<ExGuid, usize>,
}

impl Names {
    fn name(&mut self, o: &ExGuid) -> String {
        if o.is_null() {
            return "null".into();
        }
        let next = self.map.len() + 1;
        let n = *self.map.entry(*o).or_insert(next);
        format!("#{n}")
    }
}

fn hex(b: &[u8], max: usize) -> String {
    let mut s = String::new();
    for x in b.iter().take(max) {
        let _ = write!(s, "{x:02x}");
    }
    if b.len() > max {
        s.push_str("..");
    }
    s
}

fn utf16_text(b: &[u8]) -> Option<String> {
    if b.len() < 2 || !b.len().is_multiple_of(2) {
        return None;
    }
    let units: Vec<u16> = b
        .chunks_exact(2)
        .filter_map(|c| match c {
            &[a, b] => Some(u16::from_le_bytes([a, b])),
            _ => None,
        })
        .take_while(|u| *u != 0)
        .collect();
    let s: String = char::decode_utf16(units.iter().copied())
        .map(|r| r.unwrap_or('\u{FFFD}'))
        .collect();
    if !s.is_empty() && s.chars().all(|c| !c.is_control() || c == '\n') {
        Some(s)
    } else {
        None
    }
}

fn names_of(v: &[ExGuid], ids: &mut Names) -> String {
    let names: Vec<String> = v.iter().map(|x| ids.name(x)).collect();
    names.join(" ")
}

fn value_text(v: &PropValue, ids: &mut Names, o: &DumpOptions, depth: usize, out: &mut String) {
    let max = if o.bytes_max == 0 { 64 } else { o.bytes_max };
    match v {
        PropValue::NoData => out.push_str("nodata"),
        PropValue::Bool(b) => {
            let _ = write!(out, "bool {b}");
        }
        PropValue::U8(x) => {
            let _ = write!(out, "u8 {x:#x}");
        }
        PropValue::U16(x) => {
            let _ = write!(out, "u16 {x:#x}");
        }
        PropValue::U32(x) => {
            let _ = write!(out, "u32 {x:#x} (f32 {})", f32::from_bits(*x));
        }
        PropValue::U64(x) => {
            let _ = write!(out, "u64 {x:#x}");
        }
        PropValue::Bytes(b) => {
            let _ = write!(out, "bytes len {}", b.len());
            if o.text {
                if let Some(t) = utf16_text(b) {
                    let _ = write!(out, " text {t:?}");
                }
            }
            if o.bytes {
                let _ = write!(out, " [{}]", hex(b, max));
            }
        }
        PropValue::Oid(x) => {
            let _ = write!(out, "oid {}", ids.name(x));
        }
        PropValue::Oids(v) => {
            let _ = write!(out, "oids [{}]", names_of(v, ids));
        }
        PropValue::Osid(x) => {
            let _ = write!(out, "osid {}", ids.name(x));
        }
        PropValue::Osids(v) => {
            let _ = write!(out, "osids [{}]", names_of(v, ids));
        }
        PropValue::Context(x) => {
            let _ = write!(out, "context {}", ids.name(x));
        }
        PropValue::Contexts(v) => {
            let _ = write!(out, "contexts [{}]", names_of(v, ids));
        }
        PropValue::Array(sets) => {
            let _ = write!(out, "array of {} sets", sets.len());
            if depth < 6 {
                for s in sets.iter().take(64) {
                    out.push('\n');
                    out.push_str(&"    ".repeat(depth + 3));
                    out.push('{');
                    propset_text(s, ids, o, depth + 1, out);
                    out.push('\n');
                    out.push_str(&"    ".repeat(depth + 3));
                    out.push('}');
                }
            }
        }
        PropValue::Set(s) => {
            out.push_str("set {");
            if depth < 6 {
                propset_text(s, ids, o, depth + 1, out);
            }
            out.push('\n');
            out.push_str(&"    ".repeat(depth + 2));
            out.push('}');
        }
    }
}

fn propset_text(ps: &PropSet, ids: &mut Names, o: &DumpOptions, depth: usize, out: &mut String) {
    for p in &ps.props {
        out.push('\n');
        out.push_str(&"    ".repeat(depth + 2));
        let known = if prop::ALL.contains(&p.id) {
            ""
        } else {
            " (unlisted)"
        };
        let _ = write!(out, "{:#06x} t{:#04x}{known} = ", p.id, p.ty);
        value_text(&p.value, ids, o, depth, out);
    }
}

/// Dump a section, a table of contents, or every revision store inside a `.onepkg`.
pub fn dump(bytes: &[u8], o: &DumpOptions) -> String {
    let mut out = String::new();
    let opts = ReadOptions::default();
    if sniff(bytes) == FileKind::Cab {
        let mut warnings = Warnings::new(opts.limits.max_warnings);
        match crate::cab::read_cab(bytes, &opts.limits, &mut warnings) {
            Ok(entries) => {
                for e in entries {
                    let _ = writeln!(out, "package entry, {} bytes", e.data.len());
                    if matches!(
                        sniff(&e.data),
                        FileKind::Section | FileKind::TableOfContents
                    ) {
                        out.push_str(&dump(&e.data, o));
                    }
                }
            }
            Err(e) => {
                let _ = writeln!(out, "cannot read package: {e}");
            }
        }
        return out;
    }
    let kind = sniff(bytes);
    let _ = writeln!(out, "file kind {kind:?}, {} bytes", bytes.len());
    let want_toc = matches!(
        kind,
        FileKind::TableOfContents | FileKind::PackagedTableOfContents
    );
    let mut warnings = Warnings::new(opts.limits.max_warnings);
    let store = match open_store(bytes, want_toc, &opts, &mut warnings) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(out, "cannot open: {e}");
            return out;
        }
    };
    dump_store(&store, o, &opts, &mut out);
    let _ = writeln!(out, "warnings: {}", warnings.len());
    out
}

fn dump_store(store: &Store<'_>, o: &DumpOptions, opts: &ReadOptions, out: &mut String) {
    let _ = writeln!(
        out,
        "store {:?}, {} object spaces, {} file data store objects",
        store.kind,
        store.spaces.len(),
        store.file_data_store.len()
    );
    let mut warnings = Warnings::new(opts.limits.max_warnings);
    for (si, sp) in store.spaces.iter().enumerate() {
        let mut ids = Names {
            map: HashMap::new(),
        };
        let root = if sp.id == store.root_space {
            " (root)"
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "\nspace {si}{root}: {} revisions, {} labels{}",
            sp.revisions.len(),
            sp.labels.len(),
            if sp.error.is_some() { ", ERROR" } else { "" }
        );
        if o.revisions {
            for rev in &sp.revisions {
                let mut counts: std::collections::BTreeMap<u32, usize> = Default::default();
                for d in &rev.objects {
                    if let Some(j) = d.jcid {
                        *counts.entry(j).or_default() += 1;
                    }
                }
                let _ = writeln!(
                    out,
                    "  revision role {} deps {} objects {} roots {}: {}",
                    rev.role,
                    !rev.dependent.is_null(),
                    rev.objects.len(),
                    rev.roots.len(),
                    counts
                        .iter()
                        .map(|(j, c)| format!("{j:#x}x{c}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
            }
        }
        let view = match o.revision {
            Some(i) => sp.revisions.get(i).map(|rev| {
                let mut objects = HashMap::new();
                for d in &rev.objects {
                    if let Some(jcid) = d.jcid {
                        objects.insert(d.oid, ViewObj { decl: d, jcid });
                    }
                }
                View {
                    space: sp.id,
                    rid: rev.rid,
                    encrypted: rev.encrypted,
                    objects,
                    roots: rev.roots.iter().copied().collect(),
                }
            }),
            None => sp.active_view(&opts.limits, &mut warnings),
        };
        let Some(view) = view else {
            let _ = writeln!(out, "  no view");
            continue;
        };
        let mut roots: Vec<(u32, ExGuid)> = view.roots.iter().map(|(k, v)| (*k, *v)).collect();
        roots.sort_by_key(|r| r.0);
        for (role, oid) in &roots {
            let _ = writeln!(out, "  root role {role} = {}", ids.name(oid));
        }
        // Declaration order is file order: use it for a stable listing.
        let mut order: Vec<_> = view.objects.values().collect();
        order.sort_by_key(|v| v.decl.offset);
        for vo in order {
            let name = ids.name(&vo.decl.oid);
            let _ = write!(out, "  {name} jcid {:#010x}", vo.jcid);
            match &vo.decl.body {
                DeclBody::File {
                    reference,
                    extension,
                    bytes,
                } => {
                    let _ = writeln!(
                        out,
                        " file ref len {} ext {extension:?} inline bytes {}",
                        reference.len(),
                        bytes.as_ref().map_or(0, |b| b.len())
                    );
                }
                DeclBody::Prop { .. } => match store.propset(vo, &opts.limits, &mut warnings) {
                    Ok(ps) => {
                        let _ = write!(out, " props {}", ps.props.len());
                        propset_text(&ps, &mut ids, o, 0, out);
                        out.push('\n');
                    }
                    Err(e) => {
                        let _ = writeln!(out, " unreadable: {e}");
                    }
                },
            }
        }
    }
}
