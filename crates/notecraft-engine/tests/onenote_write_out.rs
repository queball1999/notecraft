#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Writes the files the maintainer opens in OneNote (docs/onenote-write.md sections 6.6 and 12.6).
//! Run with
//! `NOTECRAFT_WRITER_OUT=<folder> [NOTECRAFT_ONENOTE_SAMPLES=<folder>] cargo test -p
//! notecraft-engine --test onenote_write_out -- --ignored`. The synthetic files need nothing
//! else; the files made from the maintainer's own samples (K1, K3, R6) are written when the
//! samples folder is set, and stay on the maintainer's machine. Also checks that every file
//! reads back strictly.

use notecraft_markdown::TagSet;
use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::tree::*;
use notecraft_onenote::write::cabw::Pack;
use notecraft_onenote::write::carry::source_spaces;
use notecraft_onenote::write::crc::crc32;
use notecraft_onenote::write::emit::{write_section, write_section_with, PageSource};
use notecraft_onenote::write::strict;
use notecraft_onenote::write::{LinkLayout, PageDetail, WriteOptions};
use notecraft_onenote::{read_section, NoFiles};
use notecraft_onenote_export::*;
use notecraft_onenote_import::{import_section, ImportNode, ImportOptions};
use std::path::PathBuf;
use std::sync::Arc;

/// A gradient PNG with stored deflate blocks.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            raw.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, 128]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(u8::from(chunks.peek().is_none()));
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + u32::from(*x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn page(title: &str, level: u8, src: &str) -> ExportPage {
    ExportPage {
        title: title.into(),
        level,
        created: Some(1_760_000_000),
        modified: Some(1_760_003_600),
        source: src.into(),
        ink_strokes: 0,
    }
}

fn section(name: &str, pages: Vec<ExportPage>) -> ExportSection {
    ExportSection {
        name: name.into(),
        scope: String::new(),
        color: Some((0x4A, 0x90, 0xD9)),
        pages,
        tags: None,
    }
}

/// The structure rules only: a section made from a real file has reader notes for the
/// properties NoteCraft does not decode, and those are not problems of the writer.
fn check_rules(name: &str, bytes: &[u8]) {
    let p = notecraft_onenote::observed::structure::rule_problems(bytes);
    assert!(p.is_empty(), "{name}: {p:#?}");
}

fn check(name: &str, bytes: &[u8]) {
    let p = strict::check(bytes);
    assert!(p.is_empty(), "{name}: {p:#?}");
}

/// One markdown page as a section, written.
fn md_section(name: &str, md: &str, media: &dyn Media) -> Vec<u8> {
    let mut rep = ExportReport::default();
    let s = export_section(&section(name, vec![page(name, 1, md)]), media, &mut rep);
    let w = write_section(&s, &WriteOptions::default()).unwrap();
    check(name, &w.bytes);
    w.bytes
}

fn file(x: Option<f32>, y: Option<f32>) -> EmbeddedFile {
    EmbeddedFile {
        name: Some("note.txt".into()),
        source_path: Some("C:\\note.txt".into()),
        extension: Some(".txt".into()),
        data: Some(Arc::new(b"attached text file\n".to_vec())),
        x,
        y,
        ..EmbeddedFile::default()
    }
}

fn picture(x: Option<f32>, y: Option<f32>) -> Image {
    Image {
        data: Some(Arc::new(png(32, 32))),
        format: ImageFormat::Png,
        alt_text: Some("on the page".into()),
        file_name: Some("page.png".into()),
        hyperlink: None,
        width: Some(4.0),
        height: Some(4.0),
        max_width: None,
        max_height: None,
        x,
        y,
        is_background: false,
        tags: vec![],
    }
}

/// An imported notebook as the export input (the text pages only; the samples have no pictures
/// that matter here).
fn export_input(imp: &notecraft_onenote_import::Imported) -> ExportNotebook {
    fn pages(s: &notecraft_onenote_import::ImportSection) -> ExportSection {
        ExportSection {
            name: s.name.clone(),
            scope: String::new(),
            color: s.color.map(|c| ((c >> 16) as u8, (c >> 8) as u8, c as u8)),
            pages: s
                .pages
                .iter()
                .map(|p| ExportPage {
                    title: p.title.clone(),
                    level: p.level.max(1),
                    created: Some(1_760_000_000),
                    modified: Some(1_760_003_600),
                    source: p.text.clone(),
                    ink_strokes: 0,
                })
                .collect(),
            tags: None,
        }
    }
    let mut nb = ExportNotebook {
        name: imp.name.clone(),
        ..ExportNotebook::default()
    };
    for n in &imp.nodes {
        if let ImportNode::Section(s) = n {
            nb.sections.push(pages(s));
        }
    }
    nb
}

fn opts_of(detail: PageDetail) -> WriteOptions {
    WriteOptions {
        page_detail: detail,
        ..WriteOptions::default()
    }
}

/// A section of the given pages, written at the given page node detail. The section name and the
/// page titles are what makes the identifiers of two files differ, so each variant gets its own.
fn pages_section(name: &str, pages: &[(&str, u8, &str)], detail: PageDetail) -> Vec<u8> {
    let mut rep = ExportReport::default();
    let s = export_section(
        &section(
            name,
            pages
                .iter()
                .map(|(t, l, md)| page(t, *l, md))
                .collect::<Vec<_>>(),
        ),
        &NoMedia,
        &mut rep,
    );
    let w = write_section(&s, &opts_of(detail)).unwrap();
    check(name, &w.bytes);
    w.bytes
}

/// The nested list with the indentation as a wrapper: the bullets are leaves (observed: no
/// element with a list item has children) and the nested ones sit under an element of their own.
fn wrapper_nested(name: &str) -> Vec<u8> {
    let mut rep = ExportReport::default();
    let mut tree = export_section(
        &section(
            name,
            vec![page(
                name,
                1,
                "- top\n  - nested one\n  - nested two\n- top again\n",
            )],
        ),
        &NoMedia,
        &mut rep,
    );
    if let Some(PageContent::Outline(o)) =
        tree.pages.first_mut().and_then(|p| p.content.first_mut())
    {
        let old = std::mem::take(&mut o.children);
        for c in old {
            if let OutlineChild::Element(mut e) = c {
                let kids = std::mem::take(&mut e.children);
                o.children.push(OutlineChild::Element(e));
                if !kids.is_empty() {
                    o.children
                        .push(OutlineChild::Element(Box::new(OutlineElement {
                            child_level: Some(1),
                            content: vec![ElementContent::Text(RichText::default())],
                            children: kids,
                            ..OutlineElement::default()
                        })));
                }
            }
        }
    }
    let w = write_section(&tree, &WriteOptions::default()).unwrap();
    check(name, &w.bytes);
    w.bytes
}

/// The files of the fourth hand check (docs/onenote-write.md section 14.6).
#[test]
#[ignore]
fn write_files_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let opts = WriteOptions::default();
    let put = |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).unwrap();

    // ---- F: the fixes ----
    put(
        "F1-link.one",
        &md_section(
            "F1 link",
            "A [web link](https://example.org) in a line.\n\nSecond line with [another one](https://example.org/b) in the middle of it.\n",
            &NoMedia,
        ),
    );
    let rich = "# Heading one\n\nPlain, **bold**, *italic*, <u>underline</u> and `code`.\n\n\
- bullet one\n- bullet two\n  - nested bullet\n\n1. first\n2. second\n\n- [ ] open task\n- [x] done task\n\n\
> A quoted line.\n\nA [web link](https://example.org).\n";
    put(
        "F2-formatting-lists.one",
        &md_section("F2 formatting", rich, &NoMedia),
    );
    put(
        "F3-nested-bullets.one",
        &md_section(
            "F3 nested",
            "- top\n  - nested one\n  - nested two\n    - deeper\n- top again\n",
            &NoMedia,
        ),
    );
    put("F4-nested-wrapper.one", &wrapper_nested("F4 wrapper"));

    // ---- R: what isolates the red mark ----
    let levels: [(&str, u8, &str); 4] = [
        ("Top page", 1, "Top.\n"),
        ("Subpage", 2, "Sub.\n"),
        ("Sub-subpage", 3, "Deep.\n"),
        ("Second top page", 1, "Second.\n"),
    ];
    let named = |prefix: &str| -> Vec<(String, u8, String)> {
        levels
            .iter()
            .map(|(t, l, m)| (format!("{prefix} {t}"), *l, (*m).to_owned()))
            .collect()
    };
    let run = |name: &str, detail: PageDetail| -> Vec<u8> {
        let owned = named(name);
        let pages: Vec<(&str, u8, &str)> = owned
            .iter()
            .map(|(t, l, m)| (t.as_str(), *l, m.as_str()))
            .collect();
        pages_section(name, &pages, detail)
    };
    put("R1-subpages-full.one", &run("R1", PageDetail::Full));
    put("R2-subpages-basic.one", &run("R2", PageDetail::Basic));
    put("R3-subpages-identity.one", &run("R3", PageDetail::Identity));
    put(
        "R4-two-pages-full.one",
        &pages_section(
            "R4 two",
            &[("R4 first", 1, "First.\n"), ("R4 second", 1, "Second.\n")],
            PageDetail::Full,
        ),
    );
    put(
        "R5-two-pages-basic.one",
        &pages_section(
            "R5 two",
            &[("R5 first", 1, "First.\n"), ("R5 second", 1, "Second.\n")],
            PageDetail::Basic,
        ),
    );
    for (file_name, title, detail) in [
        ("R7-attachment-picture-full.one", "R7 all", PageDetail::Full),
        (
            "R8-attachment-picture-basic.one",
            "R8 all",
            PageDetail::Basic,
        ),
    ] {
        let mut rep = ExportReport::default();
        let mut tree = export_section(
            &section(title, vec![page(title, 1, "Text above.\n")]),
            &NoMedia,
            &mut rep,
        );
        if let Some(p) = tree.pages.first_mut() {
            p.content
                .push(PageContent::File(file(Some(2.0), Some(10.0))));
            p.content
                .push(PageContent::Image(picture(Some(2.0), Some(14.0))));
        }
        let w = write_section(&tree, &opts_of(detail)).unwrap();
        check(title, &w.bytes);
        put(file_name, &w.bytes);
    }

    // ---- K: controls (they were clean in batch 3) ----
    put(
        "K2-control-one-page.one",
        &md_section("K2 plain", "This is one line of plain text.\n", &NoMedia),
    );

    // ---- the maintainer's own files, when the samples folder is set ----
    let Some(samples) = std::env::var_os("NOTECRAFT_ONENOTE_SAMPLES").map(PathBuf::from) else {
        return;
    };
    if let Ok(bytes) = std::fs::read(samples.join("S16-tags.one")) {
        let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        // K1: the pages copied, the store layer ours.
        let copy: Vec<PageSource> = source_spaces(&bytes)
            .unwrap()
            .into_iter()
            .map(PageSource::Copy)
            .collect();
        let w = write_section_with(&tree, &copy, &opts).unwrap();
        check_rules("K1", &w.bytes);
        put("K1-control-copied-real.one", &w.bytes);
        // R6: regenerated with new section and page identifiers, the page nodes complete.
        let mut fresh = tree.clone();
        fresh.guid.clear();
        for p in &mut fresh.pages {
            p.guid = None;
        }
        let w = write_section_with(&fresh, &[], &opts).unwrap();
        check_rules("R6", &w.bytes);
        put("R6-real-regenerated-full.one", &w.bytes);
    }
    if let Ok(bytes) = std::fs::read(samples.join("S17-styles.one")) {
        let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        let name = "S17-styles";
        let imp = import_section(
            &tree,
            &[],
            ImportOptions {
                notebook_name: name.to_owned(),
                source_name: "S17-styles.one".to_owned(),
                tags: TagSet::default(),
                fallback_section_name: Some(name.to_owned()),
                report_page: false,
            },
        );
        let mut nb = export_input(&imp);
        for s in &mut nb.sections {
            s.tags = Some(imp.tags.clone());
        }
        let (w, _) = export_package(&nb, &NoMedia, &opts, Pack::Mszip).unwrap();
        put("K3-control-styles.onepkg", &w.bytes);
    }
}

// ---------------------------------------------------------------------------------------------
// Batch 5 (docs/onenote-write.md section 15): the link files. Synthetic only, so it needs no
// samples folder.
// ---------------------------------------------------------------------------------------------

fn link_opts(layout: LinkLayout) -> WriteOptions {
    WriteOptions {
        link_layout: layout,
        ..WriteOptions::default()
    }
}

/// One markdown page as a section tree. The section name and the page title are the same text,
/// and each variant has its own, so the identifiers of two files differ.
fn md_tree(name: &str, md: &str) -> Section {
    let mut rep = ExportReport::default();
    export_section(&section(name, vec![page(name, 1, md)]), &NoMedia, &mut rep)
}

fn write_checked(name: &str, tree: &Section, opts: &WriteOptions) -> Vec<u8> {
    let w = write_section(tree, opts).unwrap();
    if name == "L2" {
        // A pasted address has a link flag and no field code: the reader notes it, by design.
        check_rules(name, &w.bytes);
    } else {
        check(name, &w.bytes);
    }
    // Reads back with no failure.
    read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    w.bytes
}

/// The first paragraph of the first outline of the first page.
fn first_text(tree: &mut Section) -> &mut RichText {
    let Some(PageContent::Outline(o)) = tree.pages.first_mut().and_then(|p| p.content.first_mut())
    else {
        panic!("no outline");
    };
    let Some(OutlineChild::Element(e)) = o.children.first_mut() else {
        panic!("no element");
    };
    match e.content.first_mut() {
        Some(ElementContent::Text(t)) => t,
        _ => panic!("no text"),
    }
}

/// A pasted address: the text is the address and the run has the Hyperlink flag and nothing else
/// (observed, docs/onenote-import.md section 13.4).
fn pasted_address(name: &str) -> Section {
    let mut tree = md_tree(name, "placeholder\n");
    let t = first_text(&mut tree);
    let url = "https://example.org/pasted";
    t.text = format!("Before {url} after.");
    let plain = CharFormat::default();
    let linked = CharFormat {
        hyperlink: true,
        ..CharFormat::default()
    };
    t.runs = vec![
        TextRun {
            text: "Before ".into(),
            format: plain.clone(),
        },
        TextRun {
            text: url.into(),
            format: linked,
        },
        TextRun {
            text: " after.".into(),
            format: plain,
        },
    ];
    tree
}

/// The files of the fifth hand check (docs/onenote-write.md section 15.4):
/// `NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test onenote_write_out
/// write_batch5 -- --ignored`.
#[test]
#[ignore]
fn write_batch5_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let put = |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).unwrap();
    let alone = "[Example link](https://example.org/one)\n";
    let mid = "Text before [the link](https://example.org/two) and text after it.\n";

    // L1: the layout of batches 3 and 4 (property order Hidden before Hyperlink), link alone.
    let t = md_tree("L1 legacy alone", alone);
    put(
        "L1-legacy-link-alone.one",
        &write_checked("L1", &t, &link_opts(LinkLayout::Legacy)),
    );
    // L2: a pasted address, Hyperlink only, no field code.
    let t = pasted_address("L2 pasted address");
    put(
        "L2-pasted-address.one",
        &write_checked("L2", &t, &WriteOptions::default()),
    );
    // L3: the fixed layout without HyperlinkProtected.
    let t = md_tree("L3 no protected", mid);
    put(
        "L3-no-hyperlink-protected.one",
        &write_checked("L3", &t, &link_opts(LinkLayout::NoProtected)),
    );
    // L4: the fixed layout, the field code run without Hidden.
    let t = md_tree("L4 no hidden", mid);
    put(
        "L4-field-code-not-hidden.one",
        &write_checked("L4", &t, &link_opts(LinkLayout::NoHidden)),
    );
    // L5: the legacy layout, the link in the middle of a paragraph (L1 has it alone).
    let t = md_tree("L5 legacy mid", mid);
    put(
        "L5-legacy-link-mid-paragraph.one",
        &write_checked("L5", &t, &link_opts(LinkLayout::Legacy)),
    );
    // L6: the legacy layout, two links in two paragraphs.
    let t = md_tree(
        "L6 legacy two",
        "First line with [one link](https://example.org/a) in it.\n\n\
Second line with [another link](https://example.org/b) in it.\n",
    );
    put(
        "L6-legacy-two-links.one",
        &write_checked("L6", &t, &link_opts(LinkLayout::Legacy)),
    );
    // L7: the fix of section 15.2 (properties in ascending order), the link mid-paragraph.
    let t = md_tree("L7 fixed mid", mid);
    put(
        "L7-fixed-link-mid-paragraph.one",
        &write_checked("L7", &t, &WriteOptions::default()),
    );
    // L8: the fix, the link alone (the pair of L1).
    let t = md_tree("L8 fixed alone", alone);
    put(
        "L8-fixed-link-alone.one",
        &write_checked("L8", &t, &WriteOptions::default()),
    );

    // C1: control, one plain page.
    let t = md_tree("C1 plain", "This is one line of plain text.\n");
    put(
        "C1-control-plain.one",
        &write_checked("C1", &t, &WriteOptions::default()),
    );
    // C2: control, the nested bullets of F3.
    let t = md_tree(
        "C2 nested",
        "- top\n  - nested one\n  - nested two\n    - deeper\n- top again\n",
    );
    put(
        "C2-control-nested-bullets.one",
        &write_checked("C2", &t, &WriteOptions::default()),
    );
    // U1: text outside ASCII, no link. A link page is the first one that always has
    // non-ASCII text (the field code mark), so this separates the text encoding from the link.
    let t = md_tree(
        "U1 unicode",
        "Caf\u{e9} na\u{ef}ve, \u{4e2d}\u{6587}, and a dash \u{2014} in one line.\n",
    );
    put(
        "U1-control-non-ascii-text.one",
        &write_checked("U1", &t, &WriteOptions::default()),
    );
}
