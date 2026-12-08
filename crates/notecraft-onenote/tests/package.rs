//! `.onepkg` (Cabinet with MSZIP), notebook assembly, and the limits of docs/onenote-import.md
//! section 4.3. Inputs are built from the Cabinet Format documentation and [MS-MCI].
#![allow(
    clippy::indexing_slicing,
    clippy::manual_is_multiple_of,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

mod common;

use common::samples::*;
use common::*;
use notecraft_onenote::cab::read_cab;
use notecraft_onenote::error::Warnings;
use notecraft_onenote::tree::*;
use notecraft_onenote::{
    read_notebook, read_package, Folder, Limits, ReadErrorKind, ReadOptions, WarnKind,
};
use std::collections::HashMap;

fn limits() -> Limits {
    Limits::default()
}

fn cf(name: &str, data: &[u8], folder: u16) -> CabFile {
    CabFile {
        name: name.into(),
        data: data.to_vec(),
        folder,
    }
}

const B1: &[u8] = &[
    0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57, 0xC8, 0x40, 0x90, 0x3A, 0x0A, 0xE5, 0xF9, 0x45, 0x39, 0x29,
    0x8A, 0xC8, 0x62, 0x44, 0xCB, 0x00, 0x00,
];
const B2: &[u8] = &[0xA3, 0x40, 0x2B, 0x49, 0x32, 0x00];

#[test]
fn uncompressed_cabinet_like_the_documentation_sample() {
    // The sample of the Cabinet Format documentation: two files in one folder, no compression.
    let a = vec![b'a'; 77];
    let b = vec![b'b'; 74];
    let cab = build_cab(
        &[cf("hello.c", &a, 0), cf("welcome.c", &b, 0)],
        Compress::None,
        false,
    );
    // CFHEADER fields at the offsets the documentation lists.
    assert_eq!(&cab[0..4], b"MSCF");
    assert_eq!(
        u32::from_le_bytes(cab[8..12].try_into().unwrap()) as usize,
        cab.len()
    );
    assert_eq!(u32::from_le_bytes(cab[16..20].try_into().unwrap()), 0x2C); // coffFiles
    assert_eq!(&cab[24..26], &[3, 1]); // versionMinor, versionMajor
    let mut w = Warnings::new(10);
    let e = read_cab(&cab, &limits(), &mut w).unwrap();
    assert_eq!(e.len(), 2);
    assert_eq!(e[0].path, "hello.c");
    assert_eq!(e[0].data, a);
    assert_eq!(e[1].path, "welcome.c");
    assert_eq!(e[1].data, b);
    assert!(w.is_empty(), "{:?}", w.finish());
}

#[test]
fn mszip_with_real_deflate_blocks_and_history() {
    let b1 = "hello hello hello, world! ".repeat(3);
    let b2 = "world! hello hello hello, ".repeat(4);
    let all = format!("{b1}{b2}");
    let files = [
        cf("one.txt", &all.as_bytes()[..50], 0),
        cf("sub/two.txt", &all.as_bytes()[50..], 0),
    ];
    let cab = build_cab(
        &files,
        Compress::MszipRaw(vec![(B1.to_vec(), b1.len()), (B2.to_vec(), b2.len())]),
        true,
    );
    let mut w = Warnings::new(10);
    let e = read_cab(&cab, &limits(), &mut w).unwrap();
    assert_eq!(e[0].data, &all.as_bytes()[..50]);
    assert_eq!(e[1].path, "sub/two.txt");
    assert_eq!(e[1].data, &all.as_bytes()[50..]);
    assert!(w.is_empty(), "{:?}", w.finish());
}

#[test]
fn mszip_stored_blocks_across_many_blocks() {
    let big: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    let cab = build_cab(&[cf("big.one", &big, 0)], Compress::MszipStored, true);
    let mut w = Warnings::new(10);
    let e = read_cab(&cab, &limits(), &mut w).unwrap();
    assert_eq!(e[0].data, big);
}

#[test]
fn unsafe_and_duplicate_names_are_skipped_with_warnings() {
    let files = [
        cf("ok.one", b"1", 0),
        cf("../evil.one", b"2", 0),
        cf("/abs.one", b"3", 0),
        cf("C:\\drive.one", b"4", 0),
        cf("a/../../x.one", b"5", 0),
        cf("OK.ONE", b"6", 0),
        cf("sub\\fine.one", b"7", 0),
    ];
    let cab = build_cab(&files, Compress::None, true);
    let mut w = Warnings::new(50);
    let e = read_cab(&cab, &limits(), &mut w).unwrap();
    let names: Vec<&str> = e.iter().map(|x| x.path.as_str()).collect();
    assert_eq!(names, vec!["ok.one", "sub/fine.one"]);
    let warns = w.finish();
    assert_eq!(
        warns
            .iter()
            .filter(|x| x.kind == WarnKind::UnsafePath)
            .count(),
        5
    );
}

#[test]
fn cabinet_limits() {
    let cab = build_cab(
        &[cf("a", b"1", 0), cf("b", b"2", 0), cf("c", b"3", 0)],
        Compress::None,
        true,
    );
    let lim = Limits {
        max_entries: 2,
        ..limits()
    };
    let e = read_cab(&cab, &lim, &mut Warnings::new(5)).unwrap_err();
    assert!(matches!(e.kind, ReadErrorKind::LimitExceeded(_)));
    let lim = Limits {
        max_package_total: 2,
        ..limits()
    };
    let e = read_cab(&cab, &lim, &mut Warnings::new(5)).unwrap_err();
    assert!(matches!(e.kind, ReadErrorKind::LimitExceeded(_)));
    let lim = Limits {
        max_entry_size: 0,
        ..limits()
    };
    let mut w = Warnings::new(5);
    let e = read_cab(&cab, &lim, &mut w).unwrap();
    assert!(e.is_empty());
    let lim = Limits {
        max_package: 10,
        ..limits()
    };
    assert!(read_cab(&cab, &lim, &mut Warnings::new(5)).is_err());
}

#[test]
fn lying_header_cannot_exceed_the_caps() {
    // cbFile claims 4 GiB but only 3 bytes exist: the entry is skipped, nothing is allocated.
    let mut cab = build_cab(&[cf("a.one", b"abc", 0)], Compress::None, true);
    let coff = u32::from_le_bytes(cab[16..20].try_into().unwrap()) as usize;
    cab[coff..coff + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut w = Warnings::new(5);
    let r = read_cab(&cab, &limits(), &mut w);
    assert!(r.is_err() || r.unwrap().is_empty());
}

#[test]
fn multi_cabinet_and_unknown_compression_are_not_supported() {
    let mut cab = build_cab(&[cf("a", b"x", 0)], Compress::None, true);
    cab[30] |= 0x01; // flags: previous cabinet
    let e = read_cab(&cab, &limits(), &mut Warnings::new(5)).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::Unsupported);
    let mut cab = build_cab(&[cf("a", b"x", 0)], Compress::None, true);
    // typeCompress of the folder: Quantum (2) is not read, and that is an error, not an empty
    // package.
    cab[36 + 6] = 0x02;
    let mut w = Warnings::new(5);
    let e = read_cab(&cab, &limits(), &mut w).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::Unsupported);
    // An LZX folder with an impossible window size is a damaged cabinet.
    let mut cab = build_cab(&[cf("a", b"x", 0)], Compress::None, true);
    cab[36 + 6] = 0x03;
    let e = read_cab(&cab, &limits(), &mut Warnings::new(5)).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::BadCab);
}

#[test]
fn damaged_cabinets_do_not_panic() {
    let cab = build_cab(&[cf("a.one", &[7u8; 5000], 0)], Compress::MszipStored, true);
    for len in (0..cab.len()).step_by(3) {
        let _ = read_cab(&cab[..len], &limits(), &mut Warnings::new(5));
    }
    for i in (0..cab.len().min(400)).step_by(1) {
        let mut c = cab.clone();
        c[i] ^= 0x5A;
        let _ = read_cab(&c, &limits(), &mut Warnings::new(5));
    }
}

#[derive(Default)]
struct Mem(HashMap<String, Vec<u8>>);

impl Folder for Mem {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.get(path).cloned()
    }

    fn list(&self) -> Vec<String> {
        let mut v: Vec<String> = self.0.keys().cloned().collect();
        v.sort();
        v
    }
}

fn section_with_title(title: &str) -> Vec<u8> {
    build_store(&section_spec(
        title,
        vec![(0x30, 1, example_page(0x30, title, 1))],
        1,
    ))
}

fn names(entries: &[NotebookEntry]) -> Vec<String> {
    entries
        .iter()
        .map(|e| match e {
            NotebookEntry::Section(s) => s.display_name.clone().unwrap_or_default(),
            NotebookEntry::Skipped(s) => format!("skipped:{}", s.name),
        })
        .collect()
}

#[test]
fn notebook_in_toc_order_with_groups_and_skipped_sections() {
    let mut m = Mem::default();
    let toc = build_store(&toc_spec(&["B.one", "A.one", "Missing.one"]));
    m.0.insert("Notebook.onetoc2".into(), toc.clone());
    m.0.insert("A.one".into(), section_with_title("A"));
    m.0.insert("B.one".into(), section_with_title("B"));
    m.0.insert("Broken.one".into(), vec![0u8; 100]);
    m.0.insert(
        "Group/Group.onetoc2".into(),
        build_store(&toc_spec(&["G1.one"])),
    );
    m.0.insert("Group/G1.one".into(), section_with_title("G1"));
    m.0.insert(
        "Another/Another.onetoc2".into(),
        build_store(&toc_spec(&[])),
    );
    let r = read_notebook(&toc, &m, &ReadOptions::default()).unwrap();
    assert_eq!(
        names(&r.value.entries),
        vec!["B", "A", "skipped:Missing.one", "skipped:Broken.one"]
    );
    // Groups are ordered by name (decision 7).
    let g: Vec<&str> = r.value.groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(g, vec!["Another", "Group"]);
    assert_eq!(names(&r.value.groups[1].entries), vec!["G1"]);
    assert!(r
        .warnings
        .iter()
        .any(|w| w.kind == WarnKind::SkippedSection));
}

/// OneNote appends a new entry for every section after the old ones when it opens a notebook
/// another program wrote (docs/onenote-write.md section 27): each section is read once.
#[test]
fn a_table_of_contents_with_repeated_entries_lists_each_section_once() {
    let mut m = Mem::default();
    let toc = build_store(&toc_spec(&[
        "A.one", "B.one", "C", "A.one", "b.one", "C.one",
    ]));
    m.0.insert("Notebook.onetoc2".into(), toc.clone());
    for name in ["A", "B", "C"] {
        m.0.insert(format!("{name}.one"), section_with_title(name));
    }
    let r = read_notebook(&toc, &m, &ReadOptions::default()).unwrap();
    assert_eq!(names(&r.value.entries), vec!["A", "B", "C"]);
    let t = notecraft_onenote::read_toc(&toc, &ReadOptions::default()).unwrap();
    let files: Vec<&str> = t
        .value
        .sections
        .iter()
        .map(|s| s.file_name.as_str())
        .collect();
    assert_eq!(files, vec!["A.one", "b.one", "C.one"]);
}

/// A section renamed in OneNote: the file has the new name, the old table of contents entry
/// names a file that is gone, and the file still holds the old display name.
#[test]
fn a_section_renamed_in_onenote_is_read_once_under_the_file_name() {
    let mut m = Mem::default();
    let toc = build_store(&toc_spec(&["Old.one"]));
    m.0.insert("Notebook.onetoc2".into(), toc.clone());
    // The entry's FileIdentityGuid is the guidFile of the section (guid(0x60) in toc_spec).
    let mut spec = section_spec("Old", vec![(0x30, 1, example_page(0x30, "Old", 1))], 1);
    spec.guid_file = guid(0x60);
    m.0.insert("New.one".into(), build_store(&spec));
    let r = read_notebook(&toc, &m, &ReadOptions::default()).unwrap();
    assert_eq!(names(&r.value.entries), vec!["New"]);
}

#[test]
fn the_display_name_counts_only_while_it_matches_the_file_name() {
    use notecraft_onenote::notebook::section_name_for_file as name;
    assert_eq!(
        name(Some("Work: plan"), "Work_ plan").as_deref(),
        Some("Work: plan")
    );
    assert_eq!(name(Some("Beta"), "Gamma").as_deref(), Some("Gamma"));
    assert_eq!(name(None, "Gamma").as_deref(), Some("Gamma"));
    assert_eq!(name(Some("Beta"), "").as_deref(), Some("Beta"));
    assert_eq!(name(Some("  "), "").as_deref(), None);
}

#[test]
fn onepkg_end_to_end() {
    let toc = build_store(&toc_spec(&["Two.one", "One.one"]));
    let files = [
        cf("Nb/Nb.onetoc2", &toc, 0),
        cf("Nb/One.one", &section_with_title("One"), 0),
        cf("Nb/Two.one", &section_with_title("Two"), 0),
        cf("Nb/readme.txt", b"hi", 0),
    ];
    for compress in [Compress::None, Compress::MszipStored] {
        let cab = build_cab(&files, compress, true);
        let r = read_package(&cab, &ReadOptions::default()).unwrap();
        assert_eq!(r.value.name.as_deref(), Some("Nb"));
        assert_eq!(names(&r.value.entries), vec!["Two", "One"]);
        assert!(r
            .warnings
            .iter()
            .any(|w| w.kind == WarnKind::SkippedSection && w.detail.contains("not sections")));
    }
}

#[test]
fn onepkg_without_toc_reads_sections_by_name() {
    let files = [
        cf("B.one", &section_with_title("B"), 0),
        cf("A.one", &section_with_title("A"), 0),
    ];
    let cab = build_cab(&files, Compress::MszipStored, true);
    let r = read_package(&cab, &ReadOptions::default()).unwrap();
    assert_eq!(names(&r.value.entries), vec!["A", "B"]);
}

#[test]
fn a_package_that_is_not_a_cabinet_is_an_error() {
    let e = read_package(b"PK\x03\x04 not a cab", &ReadOptions::default()).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::BadCab);
}

// A real section file has no SectionDisplayName: the file name is the section name, in a
// package with and without a table of contents. Such a package of one section has no
// "no table of contents" note.
#[test]
fn a_section_without_a_display_name_takes_its_file_name() {
    let unnamed = || {
        build_store(&section_spec(
            "",
            vec![(0x30, 1, example_page(0x30, "P", 1))],
            1,
        ))
    };
    let cab = build_cab(
        &[cf("Ali Laptop mount.one", &unnamed(), 0)],
        Compress::None,
        true,
    );
    let r = read_package(&cab, &ReadOptions::default()).unwrap();
    assert_eq!(names(&r.value.entries), ["Ali Laptop mount"]);
    assert!(
        !r.warnings.iter().any(|w| w.kind == WarnKind::Other),
        "{:?}",
        r.warnings
    );
    // Two sections and no table of contents: the order rule is stated.
    let cab = build_cab(
        &[cf("A.one", &unnamed(), 0), cf("B.one", &unnamed(), 0)],
        Compress::None,
        true,
    );
    let r = read_package(&cab, &ReadOptions::default()).unwrap();
    assert_eq!(names(&r.value.entries), ["A", "B"]);
    assert!(r.warnings.iter().any(|w| w.kind == WarnKind::Other));
}

#[test]
fn dot_folders_and_the_recycle_bin_are_never_section_groups() {
    // An older NoteCraft kept `.notecraft` in the notebook, OneNote wrote a table of contents
    // into it and listed it in the notebook's table of contents (docs/onenote-write.md 21).
    let mut m = Mem::default();
    let toc = build_store(&toc_spec(&["A.one", ".notecraft"]));
    m.0.insert("Notebook.onetoc2".into(), toc.clone());
    m.0.insert("A.one".into(), section_with_title("A"));
    m.0.insert(
        ".notecraft/Open Notebook.onetoc2".into(),
        build_store(&toc_spec(&[])),
    );
    m.0.insert(
        ".notecraft/history/Open Notebook.onetoc2".into(),
        build_store(&toc_spec(&[])),
    );
    m.0.insert(".notecraft/index.sqlite".into(), b"x".to_vec());
    m.0.insert(
        "OneNote_RecycleBin/OneNote_RecycleBin.onetoc2".into(),
        build_store(&toc_spec(&[])),
    );
    m.0.insert(
        "OneNote_RecycleBin/Old.one".into(),
        section_with_title("Old"),
    );
    m.0.insert(
        "Real/Real.onetoc2".into(),
        build_store(&toc_spec(&["R1.one"])),
    );
    m.0.insert("Real/R1.one".into(), section_with_title("R1"));
    let r = read_notebook(&toc, &m, &ReadOptions::default()).unwrap();
    assert_eq!(names(&r.value.entries), vec!["A"], "no skipped dot entry");
    let g: Vec<&str> = r.value.groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(g, vec!["Real"]);
}
