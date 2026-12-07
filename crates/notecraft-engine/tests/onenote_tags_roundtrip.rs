#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Note tags survive NoteCraft markdown to OneNote and back (docs/onenote-write.md section 12.4):
//! `#name` text becomes a real note tag on the paragraph, and the import turns the note tag back
//! into `#name`. Synthetic pages only.

use notecraft_markdown::{TagIcon, TagSet};
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};
use notecraft_onenote_export::*;
use notecraft_onenote_import::{import_section, ImportNode, ImportOptions};

fn export(source: &str) -> Section {
    let section = ExportSection {
        name: "Tags".into(),
        pages: vec![ExportPage {
            title: "Tagged".into(),
            level: 1,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            source: source.into(),
            ink: Vec::new(),
            ink_textured: 0,
            ..ExportPage::default()
        }],
        ..ExportSection::default()
    };
    export_section(&section, &NoMedia, &mut ExportReport::default())
}

fn elements(s: &Section) -> Vec<&OutlineElement> {
    let mut out = Vec::new();
    for p in &s.pages {
        for c in &p.content {
            if let PageContent::Outline(o) = c {
                for k in &o.children {
                    if let OutlineChild::Element(e) = k {
                        out.push(&**e);
                    }
                }
            }
        }
    }
    out
}

fn text_of(e: &OutlineElement) -> (&str, &[NoteTag]) {
    match e.content.first() {
        Some(ElementContent::Text(t)) => (t.text.as_str(), t.tags.as_slice()),
        _ => ("", &[]),
    }
}

/// Write, check, read back, and import with the default gallery: the page text.
fn round_trip(s: &Section, tags: TagSet) -> (Section, String) {
    let w = write_section(s, &WriteOptions::default()).unwrap();
    let problems = strict::check(&w.bytes);
    assert!(problems.is_empty(), "{problems:#?}");
    let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let imp = import_section(
        &back,
        &[],
        ImportOptions {
            notebook_name: "Notes".into(),
            source_name: "Notes.one".into(),
            tags,
            fallback_section_name: None,
            report_page: false,
        },
    );
    let text = imp
        .nodes
        .iter()
        .find_map(|n| match n {
            ImportNode::Section(s) => s.pages.first().map(|p| p.text.clone()),
            _ => None,
        })
        .unwrap_or_default();
    (back, text)
}

#[test]
fn a_hash_tag_becomes_a_note_tag_and_comes_back() {
    let s = export("#important Buy milk\n\nA line with #idea inside.\n\nPlain paragraph.\n");
    let e = elements(&s);
    assert_eq!(e.len(), 3);
    let (t0, tags0) = text_of(e[0]);
    assert_eq!(t0, "Buy milk");
    assert_eq!(tags0.len(), 1);
    assert_eq!(tags0[0].label.as_deref(), Some("Important"));
    assert_eq!(tags0[0].action_item_type, 1);
    assert_eq!(tags0[0].shape, 13);
    let (t1, tags1) = text_of(e[1]);
    assert_eq!(t1, "A line with inside.");
    assert_eq!(tags1[0].label.as_deref(), Some("Idea"));
    let (t2, tags2) = text_of(e[2]);
    assert_eq!(t2, "Plain paragraph.");
    assert!(tags2.is_empty());

    let (back, md) = round_trip(&s, TagSet::default());
    let be = elements(&back);
    assert_eq!(text_of(be[0]).1.len(), 1);
    assert_eq!(text_of(be[0]).1[0].label.as_deref(), Some("Important"));
    // The import writes the tag first in the paragraph.
    assert!(md.contains("#important Buy milk"), "{md}");
    assert!(md.contains("#idea A line with inside."), "{md}");
}

#[test]
fn a_task_item_is_the_to_do_tag_open_or_done() {
    let s = export("- [ ] open item\n- [x] done item\n");
    let e = elements(&s);
    let (_, open) = text_of(e[0]);
    let (_, done) = text_of(e[1]);
    assert_eq!(open[0].action_item_type, 0);
    assert_eq!(open[0].shape, 3);
    assert!(open[0].checkable && !open[0].completed);
    assert!(done[0].completed);
    let (back, md) = round_trip(&s, TagSet::default());
    let (_, bt) = text_of(elements(&back)[1]);
    assert!(bt[0].completed, "the done state is written and read");
    assert!(md.contains("- [ ] open item"), "{md}");
    assert!(md.contains("- [x] done item"), "{md}");
}

#[test]
fn text_that_only_looks_like_a_tag_stays_text() {
    let s = export("C# is fine, so is issue #12 and `#code` and [#link](https://example.org).\n");
    let e = elements(&s);
    let (t, tags) = text_of(e[0]);
    assert!(tags.is_empty());
    assert!(
        t.contains("C#") && t.contains("#12") && t.contains("#code"),
        "{t}"
    );
}

#[test]
fn a_tag_the_gallery_does_not_know_becomes_a_named_tag() {
    let s = export("#ship-it release notes\n");
    let (t, tags) = text_of(elements(&s)[0]);
    assert_eq!(t, "release notes");
    assert_eq!(tags[0].label.as_deref(), Some("Ship it"));
    assert!(tags[0].action_item_type >= 30);
    // Importing it again makes a custom tag with the same name.
    let (_, md) = round_trip(&s, TagSet::default());
    assert!(md.contains("#ship-it release notes"), "{md}");
}

#[test]
fn a_custom_gallery_gives_its_icon_and_colors() {
    let mut set = TagSet::default();
    let slug = set
        .add_custom("Ship it", TagIcon::Flag, Some(0x11_2233), Some(0xFF_EE00))
        .unwrap();
    let section = ExportSection {
        name: "Tags".into(),
        pages: vec![ExportPage {
            title: "T".into(),
            level: 1,
            source: format!("#{slug} go\n"),
            ..ExportPage::default()
        }],
        tags: Some(set.clone()),
        ..ExportSection::default()
    };
    let s = export_section(&section, &NoMedia, &mut ExportReport::default());
    let (t, tags) = text_of(elements(&s)[0]);
    assert_eq!(t, "go");
    assert_eq!(tags[0].label.as_deref(), Some("Ship it"));
    assert_eq!(tags[0].shape, 14);
    assert_eq!(tags[0].text_color, Some(Rgb(0x11, 0x22, 0x33)));
    assert_eq!(tags[0].highlight, Some(Rgb(0xFF, 0xEE, 0x00)));
    let (_, md) = round_trip(&s, set);
    assert!(md.contains("#ship-it go"), "{md}");
}

#[test]
fn no_more_than_nine_tags_on_a_paragraph() {
    let names = [
        "important",
        "question",
        "idea",
        "contact",
        "address",
        "phone",
        "website",
        "password",
        "critical",
        "movie",
    ];
    let src: String = names.iter().map(|n| format!("#{n} ")).collect::<String>() + "text\n";
    let s = export(&src);
    let (t, tags) = text_of(elements(&s)[0]);
    assert_eq!(tags.len(), 9);
    // The tenth stays text.
    assert!(t.contains("#movie"), "{t}");
}

#[test]
fn every_icon_survives_the_trip_into_an_empty_gallery() {
    for icon in TagIcon::ALL {
        if matches!(icon, TagIcon::Checkbox | TagIcon::Marker) {
            continue;
        }
        let mut set = TagSet::default();
        let slug = set
            .add_custom("Mine", icon, Some(0x12_3456), Some(0xAB_CDEF))
            .unwrap();
        let section = ExportSection {
            name: "Tags".into(),
            pages: vec![ExportPage {
                title: "T".into(),
                level: 1,
                source: format!("#{slug} text\n"),
                ..ExportPage::default()
            }],
            tags: Some(set),
            ..ExportSection::default()
        };
        let s = export_section(&section, &NoMedia, &mut ExportReport::default());
        // A fresh gallery has never heard of the tag: the import rebuilds it from the file.
        let w = write_section(&s, &WriteOptions::default()).unwrap();
        let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        let imp = import_section(
            &back,
            &[],
            ImportOptions {
                notebook_name: "Notes".into(),
                source_name: "Notes.one".into(),
                tags: TagSet::default(),
                fallback_section_name: None,
                report_page: false,
            },
        );
        let def = imp.tags.get("mine").unwrap();
        assert_eq!(def.icon, icon, "{icon:?}");
        assert_eq!(def.font_color, Some(0x12_3456));
        assert_eq!(def.highlight, Some(0xAB_CDEF));
    }
}
