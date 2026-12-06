#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Links and nested lists in OneNote format (docs/onenote-write.md section 14): a link is a
//! hidden field code run followed by display runs, a nested list is nesting in the tree with the
//! relative child level 1 everywhere, and every page node carries its own entity identifier.
//! Synthetic pages only.

use notecraft_onenote::observed::structure::{render, structure};
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::{LinkLayout, PageDetail, WriteOptions};
use notecraft_onenote::{read_section, NoFiles, ReadOptions};
use notecraft_onenote_export::*;
use notecraft_onenote_import::{import_section, ImportNode, ImportOptions};

fn export(pages: &[(&str, u8, &str)]) -> Section {
    let section = ExportSection {
        name: "Links".into(),
        pages: pages
            .iter()
            .map(|(title, level, source)| ExportPage {
                title: (*title).into(),
                level: *level,
                created: Some(1_760_000_000),
                modified: Some(1_760_003_600),
                source: (*source).into(),
                ink: Vec::new(),
                ink_textured: 0,
                ..ExportPage::default()
            })
            .collect(),
        ..ExportSection::default()
    };
    export_section(&section, &NoMedia, &mut ExportReport::default())
}

fn dump(s: &Section, opts: &WriteOptions) -> (Vec<u8>, Vec<String>) {
    let w = write_section(s, opts).unwrap();
    let problems = strict::check(&w.bytes);
    assert!(problems.is_empty(), "{problems:#?}");
    let l = render(&structure(&w.bytes))
        .lines()
        .map(str::to_owned)
        .collect();
    (w.bytes, l)
}

fn objects<'a>(l: &'a [String], jcid: &str) -> Vec<&'a String> {
    l.iter()
        .filter(|x| x.contains("object ") && x.contains(&format!("jcid={jcid}")))
        .collect()
}

fn import_text(s: &Section) -> String {
    let imp = import_section(
        s,
        &[],
        ImportOptions {
            notebook_name: "Notes".into(),
            source_name: "Notes.one".into(),
            tags: notecraft_markdown::TagSet::default(),
            fallback_section_name: None,
            report_page: false,
        },
    );
    imp.nodes
        .iter()
        .find_map(|n| match n {
            ImportNode::Section(s) => s.pages.first().map(|p| p.text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

#[test]
fn a_link_is_a_hidden_field_code_run_and_display_runs() {
    let s = export(&[("Link", 1, "A [web link](https://example.org/a) here.\n")]);
    let (bytes, l) = dump(&s, &WriteOptions::default());
    // Format objects of the runs: the field code has Hidden, Hyperlink, HyperlinkProtected;
    // the display text has Hyperlink and HyperlinkProtected and no Hidden (observed).
    let formats = objects(&l, "0x0012004d");
    let field: Vec<_> = formats
        .iter()
        .filter(|f| f.contains("0x1e16:2=true"))
        .collect();
    assert_eq!(field.len(), 1, "{formats:#?}");
    assert!(field[0].contains("0x1e14:2=true") && field[0].contains("0x1e19:2=true"));
    let display: Vec<_> = formats
        .iter()
        .filter(|f| f.contains("0x1e14:2=true") && !f.contains("0x1e16:2=true"))
        .collect();
    assert_eq!(display.len(), 1, "{formats:#?}");
    assert!(display[0].contains("0x1e19:2=true"));
    // Four runs in the paragraph: before, field code, display, after (three run ends).
    let texts = objects(&l, "0x0006000e");
    assert!(
        texts
            .iter()
            .any(|t| t.contains("0x1e12:7=len12") && t.contains("0x1e13:9=n4")),
        "{texts:#?}"
    );
    // The field code ends with the closing quote and the display text follows as its own run.
    let code: Vec<u8> = "\u{FDDF}HYPERLINK \"https://example.org/a\"\u{0}"
        .trim_end_matches('\u{0}')
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let at = bytes
        .windows(code.len())
        .position(|w| w == code.as_slice())
        .expect("the field code is in the text");
    let shown: Vec<u8> = "web link"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(
        &bytes[at + code.len()..at + code.len() + shown.len()],
        &shown
    );

    // Read back: the field code is not text, the link target is on the display run.
    let back = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let PageContent::Outline(o) = &back.pages[0].content[0] else {
        panic!("outline")
    };
    let OutlineChild::Element(e) = &o.children[0] else {
        panic!("element")
    };
    let ElementContent::Text(t) = &e.content[0] else {
        panic!("text")
    };
    assert_eq!(t.text, "A web link here.");
    let linked: Vec<_> = t.runs.iter().filter(|r| r.format.link.is_some()).collect();
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].text, "web link");
    assert_eq!(
        linked[0].format.link.as_deref(),
        Some("https://example.org/a")
    );
    assert!(linked[0].format.hyperlink && linked[0].format.hyperlink_display);
    assert!(t.runs.iter().all(|r| !r.format.hidden));
    // And the import turns it into a markdown link again.
    assert!(
        import_text(&back).contains("[web link](https://example.org/a)"),
        "{}",
        import_text(&back)
    );
}

#[test]
fn a_nested_list_nests_in_the_tree_with_relative_child_levels() {
    let s = export(&[(
        "Nested",
        1,
        "- top\n  - nested one\n  - nested two\n    - deeper\n- top again\n",
    )]);
    let (bytes, l) = dump(&s, &WriteOptions::default());
    // MUST be set on the outline (2.2.20) and at least 1 everywhere (2.3.8); OneNote's own
    // files have 1 on every element (observed), so no element carries its depth.
    for o in objects(&l, "0x0006000c") {
        assert!(o.contains("0x1c03:3=1"), "{o}");
    }
    let elements = objects(&l, "0x0006000d");
    assert_eq!(
        elements.len(),
        6,
        "title element and five items: {elements:#?}"
    );
    for e in &elements {
        assert!(e.contains("0x1c03:3=1"), "{e}");
    }
    let back = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let PageContent::Outline(o) = &back.pages[0].content[0] else {
        panic!("outline")
    };
    assert_eq!(o.children.len(), 2);
    let OutlineChild::Element(top) = &o.children[0] else {
        panic!("element")
    };
    assert_eq!(top.lists.len(), 1);
    assert_eq!(top.children.len(), 2);
    let OutlineChild::Element(second) = &top.children[1] else {
        panic!("element")
    };
    assert_eq!(second.lists.len(), 1);
    assert_eq!(second.children.len(), 1);
    // The import reads the nesting back as indentation.
    let md = import_text(&back);
    assert!(md.contains("- top\n"), "{md}");
    assert!(md.contains("  - nested one"), "{md}");
    assert!(md.contains("    - deeper"), "{md}");
}

#[test]
fn every_page_node_has_an_identifier_of_its_own() {
    let s = export(&[
        ("One", 1, "One.\n"),
        ("Two", 2, "Two.\n"),
        ("Three", 1, "Three.\n"),
    ]);
    let full = dump(&s, &WriteOptions::default()).1;
    let nodes = objects(&full, "0x0006000b");
    assert_eq!(nodes.len(), 3);
    // 0x1c30 (NotebookManagementEntityGuid), both authors, and the text direction (observed on
    // every page node of OneNote).
    for n in &nodes {
        assert!(n.contains("0x1c30:7=len16"), "{n}");
        assert!(n.contains("0x1d78:8") && n.contains("0x1d79:8"), "{n}");
        assert!(n.contains("0x1c92:2"), "{n}");
    }
    let basic = dump(
        &s,
        &WriteOptions {
            page_detail: PageDetail::Basic,
            ..WriteOptions::default()
        },
    )
    .1;
    for n in objects(&basic, "0x0006000b") {
        assert!(!n.contains("0x1c30:7"), "{n}");
    }
    let identity = dump(
        &s,
        &WriteOptions {
            page_detail: PageDetail::Identity,
            ..WriteOptions::default()
        },
    )
    .1;
    for n in objects(&identity, "0x0006000b") {
        assert!(
            n.contains("0x1c30:7=len16") && !n.contains("0x1d78:8"),
            "{n}"
        );
    }
    // The values differ between the pages, and from the page metadata identifier.
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let guids: std::collections::HashSet<_> = back.pages.iter().map(|p| p.guid.clone()).collect();
    assert_eq!(guids.len(), 3);
}

/// The link property ids of the character formatting objects, in the order they are listed.
fn link_formats(l: &[String]) -> Vec<String> {
    objects(l, "0x0012004d")
        .into_iter()
        .filter(|f| f.contains("0x1e14:2=true"))
        .cloned()
        .collect()
}

fn at(s: &str, needle: &str) -> usize {
    s.find(needle)
        .unwrap_or_else(|| panic!("{needle} not in {s}"))
}

#[test]
fn the_link_formatting_lists_its_properties_in_ascending_order() {
    let s = export(&[("Link", 1, "A [web link](https://example.org/a) here.\n")]);
    assert_eq!(
        WriteOptions::default().link_layout,
        LinkLayout::Observed,
        "the default is the observed layout"
    );
    assert_eq!(WriteOptions::default().page_detail, PageDetail::Full);
    let (_, l) = dump(&s, &WriteOptions::default());
    let f = link_formats(&l);
    assert_eq!(f.len(), 2, "{f:#?}");
    for x in &f {
        // Hyperlink 0x1e14, then Hidden 0x1e16 (field code only), then HyperlinkProtected 0x1e19.
        assert!(at(x, "0x1e14:") < at(x, "0x1e19:"), "{x}");
        if x.contains("0x1e16:") {
            assert!(at(x, "0x1e14:") < at(x, "0x1e16:") && at(x, "0x1e16:") < at(x, "0x1e19:"));
        }
    }
    // The batch 3 and 4 order is still available for the hand check.
    let (_, l) = dump(
        &s,
        &WriteOptions {
            link_layout: LinkLayout::Legacy,
            ..WriteOptions::default()
        },
    );
    let code = link_formats(&l)
        .into_iter()
        .find(|x| x.contains("0x1e16:"))
        .unwrap();
    assert!(at(&code, "0x1e16:") < at(&code, "0x1e14:"), "{code}");
}

#[test]
fn the_link_layout_variants_take_one_flag_away() {
    let s = export(&[("Link", 1, "A [web link](https://example.org/a) here.\n")]);
    let flags = |layout| {
        let (_, l) = dump(
            &s,
            &WriteOptions {
                link_layout: layout,
                ..WriteOptions::default()
            },
        );
        let f = link_formats(&l);
        (
            f.iter().filter(|x| x.contains("0x1e16:2=true")).count(),
            f.iter().filter(|x| x.contains("0x1e19:2=true")).count(),
            f.len(),
        )
    };
    assert_eq!(flags(LinkLayout::Observed), (1, 2, 2));
    assert_eq!(flags(LinkLayout::NoProtected), (1, 0, 2));
    // Without Hidden the field code run and the display runs share one formatting object.
    assert_eq!(flags(LinkLayout::NoHidden), (0, 1, 1));
}

/// Non-ASCII text is a null-terminated UTF-16 string (WzInAtom, [MS-ONE] 2.2.9; observed on
/// every RichEditTextUnicode in the samples). Batch 5 showed OneNote refuses the page without
/// the terminator (docs/onenote-write.md 16). The terminator is not part of the text read back.
#[test]
fn unicode_text_is_null_terminated() {
    use notecraft_onenote::propset::PropValue;
    use notecraft_onenote::write::carry::source_spaces;
    use notecraft_onenote::write::layout::ObjBody;
    let s = export(&[("Accents", 0, "caf\u{e9} na\u{ef}ve \u{4e2d}\u{6587}\n")]);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    let mut seen = 0;
    for sp in source_spaces(&w.bytes).unwrap() {
        for o in &sp.objects {
            let ObjBody::Props(ps) = &o.body else {
                continue;
            };
            for p in &ps.props {
                if p.id == 0x1C22 {
                    let PropValue::Bytes(b) = &p.value else {
                        panic!()
                    };
                    assert!(b.len() >= 2 && b.len() % 2 == 0);
                    assert_eq!(&b[b.len() - 2..], &[0, 0]);
                    seen += 1;
                }
            }
        }
    }
    assert!(seen > 0);
    let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let text = import_text(&back);
    assert!(
        text.contains("caf\u{e9} na\u{ef}ve \u{4e2d}\u{6587}"),
        "{text}"
    );
    assert!(!text.contains('\0'));
}
