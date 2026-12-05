#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Round trip: canonical(read(write(tree))) == canonical(tree), determinism, strict read-back
//! (docs/onenote-write.md section 6).

use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::toc::write_toc;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, read_toc, NoFiles};

#[path = "common/canon.rs"]
mod canon;
#[path = "common/sample.rs"]
mod sample;
use canon::canonical;
use sample::sample_section;

#[test]
fn section_writes_strictly_and_reads_back() {
    let s = sample_section();
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let problems = strict::check(&w.bytes);
    assert!(problems.is_empty(), "{problems:#?}");
    let r = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    assert_eq!(r.value.pages.len(), 2);
    assert_eq!(r.value.pages[0].title, "First");
    assert_eq!(r.value.pages[1].level, 2);
    assert_eq!(r.value.display_name.as_deref(), Some("Sec"));
}

#[test]
fn round_trip_is_canonical() {
    let s = sample_section();
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let r = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    assert_eq!(canonical(&r.value), canonical(&s));
}

#[test]
fn deterministic() {
    let s = sample_section();
    let a = write_section(&s, &WriteOptions::default()).unwrap();
    let b = write_section(&s, &WriteOptions::default()).unwrap();
    assert_eq!(a.bytes, b.bytes);
}

#[test]
fn package_roundtrip_both_modes() {
    use notecraft_onenote::read_package;
    use notecraft_onenote::write::cabw::Pack;
    use notecraft_onenote::write::notebook::write_package;
    let mut s2 = sample_section();
    s2.display_name = Some("Other".into());
    let nb = Notebook {
        name: None,
        color: None,
        entries: vec![
            NotebookEntry::Section(Box::new(sample_section())),
            NotebookEntry::Section(Box::new(s2.clone())),
        ],
        groups: vec![SectionGroup {
            name: "Group".into(),
            color: None,
            entries: vec![NotebookEntry::Section(Box::new(s2))],
            groups: vec![],
        }],
    };
    for pack in [Pack::None, Pack::Mszip] {
        let w = write_package(&nb, &WriteOptions::default(), pack).unwrap();
        let r = read_package(&w.bytes, &ReadOptions::default()).unwrap();
        // The reader lists the folder entry of the table of contents as a skipped section
        // (it is not a file); the two sections come back whole.
        let secs: Vec<_> = r
            .value
            .entries
            .iter()
            .filter_map(|e| match e {
                NotebookEntry::Section(s) => Some(s),
                NotebookEntry::Skipped(_) => None,
            })
            .collect();
        assert_eq!(secs.len(), 2, "{:?}", r.warnings);
        assert!(secs.iter().all(|s| s.pages.len() == 2));
        assert_eq!(r.value.groups.len(), 1);
        assert_eq!(r.value.groups[0].name, "Group");
    }
}

#[test]
fn toc_roundtrip() {
    let t = Toc {
        guid_file: "{11111111-2222-3333-4444-555555555555}".into(),
        color: None,
        enable_history: None,
        sections: vec![TocSection {
            guid: "{AAAAAAAA-2222-3333-4444-555555555555}".into(),
            file_name: "One.one".into(),
            color: None,
            order: 0,
        }],
    };
    let w = write_toc(&t, &WriteOptions::default()).unwrap();
    let problems = strict::check(&w.bytes);
    assert!(problems.is_empty(), "{problems:#?}");
    let r = read_toc(&w.bytes, &ReadOptions::default()).unwrap();
    assert_eq!(r.value.sections.len(), 1);
    assert_eq!(r.value.sections[0].file_name, "One.one");
    assert_eq!(r.value.sections[0].guid, t.sections[0].guid.to_uppercase());
}
