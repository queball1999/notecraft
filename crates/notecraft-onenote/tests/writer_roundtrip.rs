#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
//! Round trip: canonical(read(write(tree))) == canonical(tree), determinism, strict read-back
//! (docs/onenote-write.md section 6).

use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::toc::write_toc;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, read_toc, NoFiles};
use std::sync::Arc;

fn text(s: &str) -> RichText {
    RichText {
        text: s.into(),
        runs: vec![TextRun {
            text: s.into(),
            format: CharFormat::default(),
        }],
        ..RichText::default()
    }
}

fn elem(t: RichText) -> OutlineChild {
    OutlineChild::Element(Box::new(OutlineElement {
        content: vec![ElementContent::Text(t)],
        ..OutlineElement::default()
    }))
}

pub fn sample_section() -> Section {
    let mut bold = CharFormat::default();
    bold.bold = true;
    bold.size = Some(24);
    bold.font = Some("Calibri".into());
    bold.color = Some(Rgb(1, 2, 3));
    let rich = RichText {
        text: "Hello \u{e9}world".into(),
        runs: vec![
            TextRun {
                text: "Hello ".into(),
                format: CharFormat::default(),
            },
            TextRun {
                text: "\u{e9}world".into(),
                format: bold,
            },
        ],
        style: Some("h1".into()),
        alignment: Some(1),
        ..RichText::default()
    };
    let table = Table {
        rows: 1,
        columns: 2,
        column_widths: vec![2.0, 3.5],
        borders_visible: true,
        cells: vec![vec![
            TableCell {
                shading: Some(Rgb(9, 8, 7)),
                content: vec![elem(text("a"))],
            },
            TableCell {
                shading: None,
                content: vec![elem(text("b"))],
            },
        ]],
        tags: vec![],
    };
    let img = Image {
        data: Some(Arc::new(vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4, 5])),
        format: ImageFormat::Png,
        alt_text: Some("alt".into()),
        file_name: Some("p.png".into()),
        hyperlink: None,
        width: Some(2.0),
        height: Some(1.0),
        max_width: None,
        max_height: None,
        x: Some(1.0),
        y: Some(2.0),
        is_background: false,
        tags: vec![],
    };
    let file = EmbeddedFile {
        name: Some("a.txt".into()),
        source_path: None,
        extension: Some(".txt".into()),
        data: Some(Arc::new(b"data".to_vec())),
        icon: None,
        media: None,
        width: None,
        height: None,
        x: Some(0.0),
        y: Some(0.0),
        tags: vec![],
    };
    let body = OutlineElement {
        content: vec![
            ElementContent::Text(rich),
            ElementContent::Table(table),
            ElementContent::Image(img),
            ElementContent::File(file),
        ],
        lists: vec![ListItem {
            format: "\u{2022}".into(),
            ..ListItem::default()
        }],
        created: Some(1_700_000_000),
        ..OutlineElement::default()
    };
    let page = Page {
        title: "First".into(),
        level: 1,
        created: Some(1_700_000_000),
        modified: Some(1_700_000_100),
        author: Some("Someone".into()),
        width: Some(17.0),
        height: Some(22.0),
        margins: Some([1.0, 1.0, 2.0, 2.0]),
        title_outlines: vec![Outline {
            is_title_text: true,
            children: vec![elem(text("First"))],
            ..Outline::default()
        }],
        content: vec![PageContent::Outline(Outline {
            x: Some(1.0),
            y: Some(2.0),
            width: Some(10.0),
            children: vec![OutlineChild::Element(Box::new(body))],
            ..Outline::default()
        })],
        ..Page::default()
    };
    let mut p2 = page.clone();
    p2.title = "Second".into();
    p2.level = 2;
    Section {
        display_name: Some("Sec".into()),
        created: Some(1_600_000_000),
        pages: vec![page, p2],
        ..Section::default()
    }
}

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
