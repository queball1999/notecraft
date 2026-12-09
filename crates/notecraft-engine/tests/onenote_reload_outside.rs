//! A notebook in OneNote format that OneNote opened and edited, read again by NoteCraft
//! (docs/onenote-write.md section 27, the hand check of 6.6 item 6).
//!
//! OneNote does not rewrite a file it edits: it appends new file node lists and a new
//! transaction to the log, and it writes the header (with the new transaction count and
//! `cbExpectedFileLength`) later, so a file it still has open has a stale header. When it opens
//! a notebook another program wrote, it also appends a revision of the table of contents whose
//! list holds the old entries followed by new ones (observed). And renaming a section renames
//! the `.one` file.
//!
//! `append` below does what OneNote does to a file at the level of the file layout
//! ([MS-ONESTORE] 2.3 and 2.4): the bytes of a second file are added after the end of the
//! first (every file chunk reference moved by the same amount, every file node list given a
//! new id), the new revision manifest list is linked from the root object space's manifest list
//! (the last reference wins, 2.1.6), the new object spaces are linked from the root file node
//! list, and one more transaction with its checksum goes into the log. The header is left
//! as it was, so `cTransactionsInLog` and `cbExpectedFileLength` are stale.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::Session;
use notecraft_model::SectionNode;
use notecraft_onenote::tree::{ElementContent, OutlineChild, Page, PageContent, Section, Toc};
use notecraft_onenote::write::crc::{crc32, mso_crc32};
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::toc::write_toc;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, read_toc, NoFiles, ReadOptions};
use notecraft_storage::meta::override_data_dir;
use serde_json::{json, Value};

// ---------------------------------------------------------------------------------------
// The appender.

const FOOTER: u64 = 0x8BC2_15C3_8233_BA4B;

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn put_u32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u64(b: &mut [u8], o: usize, v: u64) {
    b[o..o + 8].copy_from_slice(&v.to_le_bytes());
}

fn is_nil(stp: u64, cb: u64) -> bool {
    (stp == u64::MAX || stp == 0) && cb == 0
}

/// One file node: its offset, id, base type, and where its chunk reference is.
struct N {
    at: usize,
    size: usize,
    id: u16,
    base: u8,
    stp_format: u32,
    cb_format: u32,
}

/// The nodes of one fragment at `p` of size `cb` ([MS-ONESTORE] 2.4.1, 2.4.3).
fn nodes(b: &[u8], p: usize, cb: usize) -> (Vec<N>, usize) {
    let mut out = Vec::new();
    let mut at = p + 16;
    let end = p + cb - 20;
    while at + 4 <= end {
        let h = u32_at(b, at);
        if h == 0 {
            break;
        }
        let id = (h & 0x3FF) as u16;
        let size = ((h >> 10) & 0x1FFF) as usize;
        if id == 0xFF || size < 4 {
            break;
        }
        out.push(N {
            at,
            size,
            id,
            base: ((h >> 27) & 0xF) as u8,
            stp_format: (h >> 23) & 3,
            cb_format: (h >> 25) & 3,
        });
        at += size;
    }
    (out, at)
}

/// The chunk reference of node `n` ([MS-ONESTORE] 2.2.4.2).
fn read_ref(b: &[u8], n: &N) -> (u64, u64) {
    let o = n.at + 4;
    let (stp, stp_len) = match n.stp_format {
        0 => (u64_at(b, o), 8),
        1 => (u64::from(u32_at(b, o)), 4),
        2 => (u64::from(u16::from_le_bytes([b[o], b[o + 1]])) * 8, 2),
        _ => (u64::from(u32_at(b, o)) * 8, 4),
    };
    let c = o + stp_len;
    let cb = match n.cb_format {
        0 => u64::from(u32_at(b, c)),
        1 => u64_at(b, c),
        2 => u64::from(b[c]) * 8,
        _ => u64::from(u16::from_le_bytes([b[c], b[c + 1]])) * 8,
    };
    (stp, cb)
}

/// Move the chunk reference of node `n` by `delta`; returns the reference as it was.
fn move_ref(b: &mut [u8], n: &N, delta: u64) -> (u64, u64) {
    let o = n.at + 4;
    let (stp, cb) = read_ref(b, n);
    if is_nil(stp, cb) || delta == 0 {
        return (stp, cb);
    }
    let moved = stp + delta;
    match n.stp_format {
        0 => put_u64(b, o, moved),
        1 => put_u32(b, o, u32::try_from(moved).unwrap()),
        2 => {
            let v = u16::try_from(moved / 8).unwrap();
            b[o..o + 2].copy_from_slice(&v.to_le_bytes());
        }
        _ => put_u32(b, o, u32::try_from(moved / 8).unwrap()),
    }
    (stp, cb)
}

/// The nodes of a whole list (following its fragments), as (fragment, nodes).
fn list_nodes(b: &[u8], first: (u64, u64)) -> Vec<(usize, usize, Vec<N>, usize)> {
    let mut out = Vec::new();
    let (mut stp, mut cb) = first;
    loop {
        let (p, c) = (stp as usize, cb as usize);
        let (ns, end) = nodes(b, p, c);
        out.push((p, c, ns, end));
        let (n_stp, n_cb) = (u64_at(b, p + c - 20), u64::from(u32_at(b, p + c - 12)));
        if is_nil(n_stp, n_cb) {
            return out;
        }
        stp = n_stp;
        cb = n_cb;
    }
}

/// `new` appended after `old` the way OneNote appends a revision (see the module comment).
fn append(old: &[u8], new: &[u8]) -> Vec<u8> {
    // guidFileType of a .onetoc2 ([MS-ONESTORE] 2.3.1) starts with A1 2F FF 43.
    let toc = old[0..4] == [0xA1, 0x2F, 0xFF, 0x43];
    let base = old.len().div_ceil(8) * 8;
    let delta = base as u64;
    let mut f = old.to_vec();
    f.resize(base, 0);
    f.extend_from_slice(new);
    // Move every reference of the new file and give its lists fresh ids.
    let mut next_id = 0x1000u32;
    let mut ids: HashMap<u32, u32> = HashMap::new();
    let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
    let mut queue: Vec<(u64, u64)> =
        vec![(u64_at(new, 0xAC) + delta, u64::from(u32_at(new, 0xB4)))];
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    while let Some((stp, cb)) = queue.pop() {
        if !seen.insert(stp) {
            continue;
        }
        let (p, c) = (stp as usize, cb as usize);
        let old_id = u32_at(&f, p + 8);
        let id = *ids.entry(old_id).or_insert_with(|| {
            next_id += 1;
            next_id
        });
        put_u32(&mut f, p + 8, id);
        let (ns, _) = nodes(&f, p, c);
        *counts.entry(id).or_insert(0) += ns.len() as u32;
        for n in &ns {
            if n.base == 1 || n.base == 2 {
                let (s, len) = move_ref(&mut f, n, delta);
                if n.base == 2 && !is_nil(s, len) {
                    queue.push((s + delta, len));
                }
            }
        }
        let tail = p + c - 20;
        let (n_stp, n_cb) = (u64_at(&f, tail), u64::from(u32_at(&f, tail + 8)));
        if !is_nil(n_stp, n_cb) {
            put_u64(&mut f, tail, n_stp + delta);
            queue.push((n_stp + delta, n_cb));
        }
        assert_eq!(u64_at(&f, p + c - 8), FOOTER);
    }
    // The new file's root list: its root space, its other spaces, its file data store list.
    let new_root = list_nodes(
        &f,
        (u64_at(new, 0xAC) + delta, u64::from(u32_at(new, 0xB4))),
    );
    let mut new_root_space = Vec::new();
    // (space id, manifest list reference, raw node)
    type SpaceRef = (Vec<u8>, (u64, u64), Vec<u8>);
    let mut space_refs: Vec<SpaceRef> = Vec::new();
    let mut extra_root_nodes: Vec<Vec<u8>> = Vec::new();
    let mut fds_nodes: Vec<Vec<u8>> = Vec::new();
    for (_, _, ns, _) in &new_root {
        for n in ns {
            let raw = f[n.at..n.at + n.size].to_vec();
            match n.id {
                0x004 => new_root_space = raw[4..24].to_vec(),
                0x008 => {
                    let r = read_ref(&f, n);
                    space_refs.push((raw[n.size - 20..].to_vec(), r, raw));
                }
                0x090 => fds_nodes.push(raw),
                _ => {}
            }
        }
    }
    // The old file's root list and its root space's manifest list.
    let old_root_fcr = (u64_at(old, 0xAC), u64::from(u32_at(old, 0xB4)));
    let old_root = list_nodes(&f, old_root_fcr);
    let mut old_root_space = Vec::new();
    let mut old_space_lists: HashMap<Vec<u8>, (u64, u64)> = HashMap::new();
    for (_, _, ns, _) in &old_root {
        for n in ns {
            let raw = f[n.at..n.at + n.size].to_vec();
            if n.id == 0x004 {
                old_root_space = raw[4..24].to_vec();
            }
            if n.id == 0x008 {
                let r = read_ref(&f, n);
                old_space_lists.insert(raw[n.size - 20..].to_vec(), r);
            }
        }
    }
    // The new root space's last revision manifest list reference goes into the old root
    // space's manifest list; the other new spaces go into the old root list.
    for (gosid, r, raw) in &space_refs {
        if *gosid == new_root_space {
            let lists = list_nodes(&f, *r);
            let rml = lists
                .iter()
                .flat_map(|(_, _, ns, _)| ns.iter())
                .rfind(|n| n.id == 0x010)
                .map(|n| f[n.at..n.at + n.size].to_vec())
                .unwrap();
            let target = old_space_lists[&old_root_space];
            add_nodes(&mut f, target, &[rml], &mut counts);
        } else {
            extra_root_nodes.push(raw.clone());
        }
    }
    extra_root_nodes.extend(fds_nodes);
    add_nodes(&mut f, old_root_fcr, &extra_root_nodes, &mut counts);
    // One more transaction: every changed or new list with its node count, then the sentinel
    // with the checksum of the whole log before it.
    let (log_at, log_cb) = (u64_at(old, 0xA0) as usize, u32_at(old, 0xA8) as usize);
    let table_end = log_at + log_cb - 12;
    let mut at = log_at;
    while at + 8 <= table_end && u32_at(&f, at) != 0 {
        at += 8;
    }
    for (id, n) in &counts {
        put_u32(&mut f, at, *id);
        put_u32(&mut f, at + 4, *n);
        at += 8;
    }
    let sum = if toc {
        mso_crc32(&f[log_at..at])
    } else {
        crc32(&f[log_at..at])
    };
    put_u32(&mut f, at, 1);
    put_u32(&mut f, at + 4, sum);
    assert!(at + 8 <= table_end, "the log has no room");
    f
}

/// Append raw nodes to the last fragment of the list at `first` and record its new count.
fn add_nodes(f: &mut [u8], first: (u64, u64), raw: &[Vec<u8>], counts: &mut BTreeMap<u32, u32>) {
    let frags = list_nodes(f, first);
    let total: usize = frags.iter().map(|(_, _, ns, _)| ns.len()).sum();
    let (p, c, _, end) = frags
        .last()
        .map(|(p, c, n, e)| (*p, *c, n.len(), *e))
        .unwrap();
    let id = u32_at(f, p + 8);
    let mut at = end;
    for r in raw {
        assert!(at + r.len() <= p + c - 20, "the fragment has no room");
        f[at..at + r.len()].copy_from_slice(r);
        at += r.len();
    }
    counts.insert(id, (total + raw.len()) as u32);
}

// ---------------------------------------------------------------------------------------
// The notebook and what OneNote does to it.

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .map_err(|e| e.to_string())
}

fn open(dir: &Path) -> Session {
    let mut session = Session::new();
    run(
        &mut session,
        "file.open_notebook",
        json!({ "path": dir.to_string_lossy() }),
    )
    .unwrap();
    session
}

fn onenote_notebook(tmp: &Path) -> PathBuf {
    let nb = tmp.join("nb");
    fs::create_dir_all(nb.join("Alpha")).unwrap();
    fs::create_dir_all(nb.join("Beta")).unwrap();
    for (rel, text) in [
        ("Alpha/Plan.md", "# Plan\n\nThe tent is green.\n"),
        ("Alpha/Notes.md", "# Notes\n\nSecond page.\n"),
        ("Beta/List.md", "# List\n\nMilk and bread.\n"),
    ] {
        fs::write(nb.join(rel), text).unwrap();
    }
    let mut session = open(&nb);
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    assert!(nb.join("Beta.one").is_file());
    nb
}

fn read(path: &Path) -> Section {
    let bytes = fs::read(path).unwrap();
    read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value
}

fn written(section: &Section) -> Vec<u8> {
    let opts = WriteOptions {
        seed: 0x5EED,
        ..WriteOptions::default()
    };
    write_section(section, &opts).unwrap().bytes
}

/// Set the text of the first paragraph of `children` (and of its runs).
fn set_text(children: &mut [OutlineChild], text: &str) -> bool {
    for child in children {
        match child {
            OutlineChild::Element(e) => {
                for c in &mut e.content {
                    if let ElementContent::Text(t) = c {
                        t.text = text.to_owned();
                        t.runs.truncate(1);
                        if let Some(run) = t.runs.first_mut() {
                            run.text = text.to_owned();
                        }
                        return true;
                    }
                }
                if set_text(&mut e.children, text) {
                    return true;
                }
            }
            OutlineChild::Group(g) => {
                if set_text(g, text) {
                    return true;
                }
            }
        }
    }
    false
}

/// A copy of the last paragraph of the first outline of `page`, with `text`.
fn add_line(page: &mut Page, text: &str) {
    let outline = page
        .content
        .iter_mut()
        .find_map(|c| match c {
            PageContent::Outline(o) => Some(o),
            _ => None,
        })
        .unwrap();
    let mut line = vec![outline.children.last().unwrap().clone()];
    assert!(set_text(&mut line, text));
    outline.children.extend(line);
}

fn new_page(like: &Page, title: &str, text: &str) -> Page {
    let mut page = like.clone();
    page.title = title.to_owned();
    page.guid = None;
    for o in &mut page.title_outlines {
        set_text(&mut o.children, title);
    }
    for c in &mut page.content {
        if let PageContent::Outline(o) = c {
            o.children.truncate(1);
            set_text(&mut o.children, text);
        }
    }
    page
}

/// What OneNote does to the table of contents when it opens the notebook: a new revision whose
/// list holds the old entries and then a new entry for every section (observed). `rename`
/// gives one new entry the new file name, as OneNote's Rename does. The header is then
/// written as OneNote writes it once it is done with the file (two transactions, the real
/// length): the hand check saw the duplicate sections, so the table it read had its header
/// written.
fn onenote_opens(nb: &Path, rename: Option<(&str, &str)>) {
    let toc_path = nb.join("Open Notebook.onetoc2");
    let toc_old = fs::read(&toc_path).unwrap();
    let old: Toc = read_toc(&toc_old, &ReadOptions::default()).unwrap().value;
    let mut new = old.clone();
    for (i, s) in old.sections.iter().enumerate() {
        let mut e = s.clone();
        if let Some((from, to)) = rename {
            if e.file_name.eq_ignore_ascii_case(&format!("{from}.one")) {
                e.file_name = format!("{to}.one");
            }
        }
        // A fresh identity, no color, the order counted again (observed).
        e.guid = format!("{{0000000{}-1111-4222-8333-444444444444}}", i % 10);
        e.color = None;
        e.order = u32::try_from(i).unwrap() + 1;
        new.sections.push(e);
    }
    let toc_new = write_toc(&new, &WriteOptions::default()).unwrap().bytes;
    let mut grown = append(&toc_old, &toc_new);
    assert_ne!(u64_at(&grown, 0xC4), grown.len() as u64);
    put_u32(&mut grown, 0x60, 2);
    let len = grown.len() as u64;
    put_u64(&mut grown, 0xC4, len);
    fs::write(&toc_path, grown).unwrap();
}

/// OneNote edits a section: a new revision with `edit` applied, appended to the file.
fn onenote_edits(path: &Path, edit: impl FnOnce(&mut Section)) {
    let old = fs::read(path).unwrap();
    let mut section = read(path);
    edit(&mut section);
    let grown = append(&old, &written(&section));
    // The header is stale: one transaction counted, the old length.
    assert_eq!(u32_at(&grown, 0x60), 1);
    assert_eq!(u64_at(&grown, 0xC4), old.len() as u64);
    fs::write(path, grown).unwrap();
}

fn names(nodes: &[SectionNode], out: &mut Vec<String>) {
    for node in nodes {
        match node {
            SectionNode::Section(s) => {
                out.push(format!("S {}", s.name));
                out.extend(s.pages.iter().map(|p| format!("P {}/{}", s.name, p.title)));
            }
            SectionNode::Group(g) => {
                out.push(format!("G {}", g.name));
                names(&g.children, out);
            }
        }
    }
}

fn tree(session: &Session) -> Vec<String> {
    let mut out = Vec::new();
    for nb in session.notebooks() {
        names(&nb.sections, &mut out);
    }
    out
}

fn page_id(session: &Session, section: &str, title: &str) -> String {
    let nb = &session.notebooks()[0];
    let s = nb
        .all_sections()
        .into_iter()
        .find(|s| s.name == section)
        .unwrap_or_else(|| panic!("no section {section}"));
    s.pages
        .iter()
        .find(|p| p.title == title)
        .map(|p| p.id.clone())
        .unwrap_or_else(|| panic!("no page {section}/{title}"))
}

fn assert_once(tree: &[String]) {
    let mut seen = BTreeSet::new();
    for line in tree {
        assert!(
            seen.insert(line.clone()),
            "{line} is listed twice: {tree:?}"
        );
    }
}

#[test]
fn the_appender_makes_a_stale_header_that_the_reader_reads_past() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let path = nb.join("Beta.one");
    onenote_edits(&path, |s| add_line(&mut s.pages[0], "Typed in OneNote."));
    let bytes = fs::read(&path).unwrap();
    let r = read_section(&bytes, &NoFiles, &ReadOptions::default()).unwrap();
    let text = format!("{:?}", r.value.pages[0].content);
    assert!(text.contains("Typed in OneNote."));
    assert!(r.warnings.iter().any(|w| w
        .detail
        .contains("more transactions than the header counts")));
    assert!(r
        .warnings
        .iter()
        .any(|w| w.detail.contains("the header does not count the last")));
}

#[test]
fn opening_the_notebook_in_onenote_does_not_list_any_page_twice() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let before = tree(&open(&nb));
    for name in ["Alpha.one", "Beta.one"] {
        onenote_edits(&nb.join(name), |_| {});
    }
    onenote_opens(&nb, None);
    let after = tree(&open(&nb));
    assert_once(&after);
    assert_eq!(after, before);
}

#[test]
fn a_line_a_page_and_a_rename_made_in_onenote_show_after_a_reopen() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    // OneNote opens the notebook, then a line is typed on a page, a page is added, and the
    // section Beta is renamed Gamma.
    onenote_edits(&nb.join("Alpha.one"), |_| {});
    onenote_edits(&nb.join("Beta.one"), |s| {
        add_line(&mut s.pages[0], "Typed in OneNote.");
        let page = new_page(&s.pages[0], "Added in OneNote", "A page OneNote made.");
        s.pages.push(page);
    });
    fs::rename(nb.join("Beta.one"), nb.join("Gamma.one")).unwrap();
    onenote_opens(&nb, Some(("Beta", "Gamma")));

    let session = open(&nb);
    let t = tree(&session);
    assert_once(&t);
    assert!(t.iter().any(|l| l == "S Gamma"), "{t:?}");
    assert!(!t.iter().any(|l| l.contains("Beta")), "{t:?}");
    assert!(t.iter().any(|l| l == "P Gamma/List"), "{t:?}");
    assert!(t.iter().any(|l| l == "P Gamma/Added in OneNote"), "{t:?}");
    assert!(t.iter().any(|l| l == "P Alpha/Plan"), "{t:?}");
    let list = page_id(&session, "Gamma", "List");
    let text = session.page_text(&list).unwrap_or_default().to_owned();
    assert!(text.contains("Milk and bread."), "{text}");
    assert!(text.contains("Typed in OneNote."), "{text}");
    let added = page_id(&session, "Gamma", "Added in OneNote");
    let text = session.page_text(&added).unwrap_or_default().to_owned();
    assert!(text.contains("A page OneNote made."), "{text}");
}
