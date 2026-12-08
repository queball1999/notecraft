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
        ink: Vec::new(),
        ink_textured: 0,
        ..ExportPage::default()
    }
}

fn section(name: &str, pages: Vec<ExportPage>) -> ExportSection {
    ExportSection {
        guid: None,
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
            guid: None,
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
                    ink: Vec::new(),
                    ink_textured: 0,
                    ..ExportPage::default()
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

// ---------------------------------------------------------------------------------------------
// Batch 7 (docs/onenote-write.md section 17): ink. The synthetic files need nothing; the files
// made from the maintainer's own ink samples are written when the samples folder is set.
// ---------------------------------------------------------------------------------------------

use notecraft_onenote::observed::ink::Sample;

fn pen(color: Option<(u8, u8, u8)>, width: Option<u32>) -> InkPen {
    InkPen {
        color: color.map(|(r, g, b)| Rgb(r, g, b)),
        width,
        height: width,
        ..InkPen::default()
    }
}

/// A straight stroke from (x0, y0) to (x1, y1), in hundredths of a millimeter, with steady
/// pressure.
fn line(x0: i32, y0: i32, x1: i32, y1: i32, pen: InkPen) -> InkStroke {
    let n = 12;
    let points = (0..=n)
        .map(|k| Sample {
            x: x0 + (x1 - x0) * k / n,
            y: y0 + (y1 - y0) * k / n,
            pressure: Some(16_000),
        })
        .collect();
    InkStroke { points, pen }
}

/// A wave stroke starting at (x0, y0): `periods` sine periods, `len` long and `amp` high, with
/// a pressure that swells from the ends to the middle.
fn wave(x0: i32, y0: i32, len: i32, amp: f64, periods: f64, pen: InkPen) -> InkStroke {
    let n = 60;
    let points = (0..=n)
        .map(|k| {
            let t = f64::from(k) / f64::from(n);
            let swell = (std::f64::consts::PI * t).sin();
            Sample {
                x: x0 + (f64::from(len) * t) as i32,
                y: y0 + (amp * (2.0 * std::f64::consts::PI * periods * t).sin()) as i32,
                pressure: Some((4_000.0 + 26_000.0 * swell) as i32),
            }
        })
        .collect();
    InkStroke { points, pen }
}

/// A synthetic page: the markdown text and the ink, written through the export mapping.
fn ink_tree(name: &str, md: &str, ink: Vec<InkStroke>) -> Section {
    let mut rep = ExportReport::default();
    let mut p = page(name, 1, md);
    p.ink = ink;
    export_section(&section(name, vec![p]), &NoMedia, &mut rep)
}

/// A real sample, read and written again with identifiers of its own (the page and section
/// identifiers of the sample are cleared so the file is a new notebook object in OneNote).
fn regenerated(samples: &std::path::Path, prefix: &str, name: &str) -> Option<Section> {
    let file = std::fs::read_dir(samples)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".one"))
        })?;
    let bytes = std::fs::read(file).ok()?;
    let mut s = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .ok()?
        .value;
    s.guid.clear();
    s.display_name = Some(name.into());
    for p in &mut s.pages {
        p.guid = None;
    }
    Some(s)
}

fn ink_count(s: &Section) -> usize {
    s.pages
        .iter()
        .flat_map(|p| &p.content)
        .map(|c| match c {
            PageContent::Ink(g) => g.strokes.len(),
            _ => 0,
        })
        .sum()
}

const BATCH7_CHECKLIST: &str = "Batch 7: ink (docs/onenote-write.md section 17).
Close batches 5 and 6 first. Each file is its own section; open them one at a time.

I1-one-straight-stroke.one            One straight black stroke, default pen.
I2-curved-strokes-pressure.one        Five curved strokes whose width follows the pressure.
I3-ink-next-to-text.one               Two paragraphs of text with ink beside and below them.
I4-real-ink-regenerated.one           A real ink page, read and written again.
I4b-real-ink-in-text-regenerated.one  A real page with ink in text and a table, written again.
I5-pen-colors.one                     Three strokes: red, green, blue, the same width.
I6-pen-widths.one                     Four black strokes of 0.25, 0.5, 1, and 3.5 millimeters.
I7-highlighter.one                    A yellow highlighter stroke across a line of text.
I8-two-ink-pages.one                  Two pages with ink and a third page without.
I9-control-plain.one                  Control: one plain text page.

For each file record: opens with no error; no red mark on the section tab (File > Info > View
Sync Status says nothing); the strokes are visible, in the right place, color, and width; and
they can be selected, moved, and erased with the Draw tab (that shows OneNote treats them as
ink and not as pictures). I4 and I4b are written only when the samples folder was given, so
they can be missing.

Reading: I9 fails means the setup (close batches 5 and 6). I1 fails means the stroke objects
or the page counters. I1 passes and I5 or I6 fail means the pen color or width properties. I7
fails alone means the highlighter properties. I3 or I8 fail alone means ink beside other
content or on several pages. I4 fails alone means something real files have that the synthetic
strokes do not.
";

fn write_batch7(dir: &std::path::Path, samples: Option<&std::path::Path>) -> Vec<String> {
    std::fs::create_dir_all(dir).unwrap();
    let mut names = Vec::new();
    let mut put = |file: &str, tree: &Section| {
        let bytes = write_checked(file, tree, &WriteOptions::default());
        std::fs::write(dir.join(file), bytes).unwrap();
        names.push(file.to_owned());
    };
    let black = pen(None, None);

    // I1: the smallest ink page, one straight stroke with the default pen.
    let t = ink_tree(
        "I1 one stroke",
        "",
        vec![line(3_000, 9_000, 12_000, 12_000, black)],
    );
    put("I1-one-straight-stroke.one", &t);

    // I2: several curved strokes with pressure.
    let strokes = (0..5)
        .map(|k| {
            wave(
                3_000,
                8_000 + k * 2_500,
                14_000,
                900.0 + f64::from(k) * 150.0,
                1.0 + f64::from(k) * 0.5,
                black,
            )
        })
        .collect();
    let t = ink_tree("I2 curved strokes", "", strokes);
    put("I2-curved-strokes-pressure.one", &t);

    // I3: ink on the same page as text, beside it and below it.
    let t = ink_tree(
        "I3 ink and text",
        "Some text on the page, with ink next to it.\n\nA second paragraph of text.\n",
        vec![
            wave(14_000, 4_500, 6_000, 700.0, 1.5, black),
            line(3_000, 11_000, 12_000, 11_500, black),
            wave(3_000, 13_000, 9_000, 600.0, 2.0, black),
        ],
    );
    put("I3-ink-next-to-text.one", &t);

    // I4: a real ink page, read and written again.
    if let Some(dir_in) = samples {
        if let Some(s) = regenerated(dir_in, "S5a-", "I4 real ink") {
            if ink_count(&s) > 0 {
                put("I4-real-ink-regenerated.one", &s);
            }
        }
        if let Some(s) = regenerated(dir_in, "S4-", "I4b real ink in text") {
            if ink_count(&s) > 0 {
                put("I4b-real-ink-in-text-regenerated.one", &s);
            }
        }
    }

    // I5: pen colors, the same width (the colors of the observed pen sample).
    let w = Some(50);
    let t = ink_tree(
        "I5 pen colors",
        "",
        vec![
            line(
                3_000,
                8_000,
                12_000,
                8_500,
                pen(Some((0xE7, 0x12, 0x25)), w),
            ),
            line(
                3_000,
                10_000,
                12_000,
                10_500,
                pen(Some((0x00, 0x8C, 0x3A)), w),
            ),
            line(
                3_000,
                12_000,
                12_000,
                12_500,
                pen(Some((0x00, 0x4F, 0x8B)), w),
            ),
        ],
    );
    put("I5-pen-colors.one", &t);

    // I6: pen widths, one color (black).
    let t = ink_tree(
        "I6 pen widths",
        "",
        vec![
            line(3_000, 8_000, 12_000, 8_300, pen(Some((0, 0, 0)), Some(25))),
            line(
                3_000,
                10_000,
                12_000,
                10_300,
                pen(Some((0, 0, 0)), Some(50)),
            ),
            line(
                3_000,
                12_000,
                12_000,
                12_300,
                pen(Some((0, 0, 0)), Some(100)),
            ),
            line(
                3_000,
                14_000,
                12_000,
                14_300,
                pen(Some((0, 0, 0)), Some(350)),
            ),
        ],
    );
    put("I6-pen-widths.one", &t);

    // I7: a highlighter across a line of text (observed: 5 x 0.7 mm, a flat tip, half clear).
    let hl = InkPen {
        color: Some(Rgb(0xFF, 0xFC, 0x00)),
        width: Some(500),
        height: Some(70),
        highlighter: true,
        tip: Some(1),
        raster_op: Some(9),
        transparency: Some(0x7F),
    };
    let mut stroke = line(2_500, 4_900, 11_000, 4_900, hl);
    for p in &mut stroke.points {
        p.pressure = None;
    }
    let t = ink_tree(
        "I7 highlighter",
        "Text that the highlighter strikes across.\n",
        vec![stroke],
    );
    put("I7-highlighter.one", &t);

    // I8: two pages with ink and a plain one, so each page has its own counters.
    let mut rep = ExportReport::default();
    let mut p1 = page("I8 first", 1, "First page.\n");
    p1.ink = vec![wave(3_000, 9_000, 10_000, 800.0, 1.0, black)];
    let mut p2 = page("I8 second", 1, "Second page.\n");
    p2.ink = vec![
        line(3_000, 9_000, 10_000, 12_000, black),
        line(3_000, 12_000, 10_000, 9_000, black),
    ];
    let p3 = page("I8 third", 1, "Third page, no ink.\n");
    let t = export_section(
        &section("I8 two ink pages", vec![p1, p2, p3]),
        &NoMedia,
        &mut rep,
    );
    put("I8-two-ink-pages.one", &t);

    // I9: the plain control.
    let t = md_tree("I9 plain", "This is one line of plain text.\n");
    put("I9-control-plain.one", &t);

    std::fs::write(dir.join("CHECKLIST.txt"), BATCH7_CHECKLIST).unwrap();
    names
}

/// The files of the seventh hand check:
/// `NOTECRAFT_WRITER_OUT=<folder> [NOTECRAFT_ONENOTE_SAMPLES=<samples>] cargo test -p
/// notecraft-engine --test onenote_write_out write_batch7 -- --ignored`.
#[test]
#[ignore]
fn write_batch7_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let samples = std::env::var("NOTECRAFT_ONENOTE_SAMPLES")
        .ok()
        .map(PathBuf::from);
    let names = write_batch7(&PathBuf::from(dir), samples.as_deref());
    eprintln!("batch 7: {} files", names.len());
}

/// The synthetic files of batch 7 are strict clean, read back with their strokes, and need no
/// samples.
#[test]
fn batch7_synthetic_files_are_strict_and_read_back() {
    let dir = std::env::temp_dir().join(format!("nc-batch7-{}", std::process::id()));
    let names = write_batch7(&dir, None);
    assert_eq!(names.len(), 8, "{names:?}");
    for n in &names {
        let bytes = std::fs::read(dir.join(n)).unwrap();
        let s = read_section(&bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        let strokes = ink_count(&s);
        match n.as_str() {
            "I1-one-straight-stroke.one" => assert_eq!(strokes, 1),
            "I2-curved-strokes-pressure.one" => assert_eq!(strokes, 5),
            "I3-ink-next-to-text.one" => assert_eq!(strokes, 3),
            "I5-pen-colors.one" => assert_eq!(strokes, 3),
            "I6-pen-widths.one" => assert_eq!(strokes, 4),
            "I7-highlighter.one" => assert_eq!(strokes, 1),
            "I8-two-ink-pages.one" => assert_eq!(strokes, 3),
            "I9-control-plain.one" => assert_eq!(strokes, 0),
            other => panic!("unexpected {other}"),
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// Batch 8 (docs/onenote-write.md section 18): shapes, page color, rule lines, and ink over text.
// The synthetic files need nothing; the files made from the maintainer's own shape samples are
// written when the samples folder is set.
// ---------------------------------------------------------------------------------------------

use notecraft_engine::onenote_export::{collect, ExportScope};
use notecraft_onenote::observed::shape::{InkShape, InkShapeKind};

/// A page of the batch: its own section and title, markdown text, and the shapes.
fn shape_page(title: &str, md: &str, shapes: Vec<ExportShape>) -> ExportPage {
    ExportPage {
        shapes,
        ..page(title, 1, md)
    }
}

fn one(kind: InkShapeKind, x: i32, y: i32, w: i32, h: i32, pen: InkPen) -> ExportShape {
    ExportShape {
        shape: InkShape { kind, x, y, w, h },
        pen,
    }
}

fn written_section(name: &str, pages: Vec<ExportPage>) -> Section {
    let mut rep = ExportReport::default();
    export_section(&section(name, pages), &NoMedia, &mut rep)
}

/// A page with a look: the frontmatter style keys and some text.
fn look_page(title: &str, style: &str, text: &str) -> ExportPage {
    page(
        title,
        1,
        &format!("---\ntitle: {title}\nnotecraft:\n{style}---\n{text}\n"),
    )
}

/// The count of shapes of each kind in a read section.
fn shape_kinds(s: &Section) -> Vec<InkShapeKind> {
    s.pages
        .iter()
        .flat_map(|p| &p.content)
        .filter_map(|c| match c {
            PageContent::Ink(g) => g.shape.map(|s| s.kind),
            _ => None,
        })
        .collect()
}

/// A notebook folder with one section that has a text block and a highlighter over it, written
/// through the export path (collect, map, write), so the check covers the real units. Page 1
/// flows from the canvas origin; page 2 has its container placed.
fn alignment_section(name: &str) -> Vec<u8> {
    use notecraft_core::{InkColor, InkPoint, InkTexture, InkTool, Stroke};
    let dir = tempfile::TempDir::new().unwrap();
    let folder = dir.path().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let highlighter = |id: &str, x: f32, y: f32, len: f32| Stroke {
        id: id.into(),
        tool: InkTool::Highlighter,
        color: InkColor([255, 252, 0, 128]),
        // 5 mm, the width of the observed highlighter.
        width: 5.0 * 96.0 / 25.4,
        texture: InkTexture::Plain,
        points: vec![InkPoint::new(x, y, 1.0), InkPoint::new(x + len, y, 1.0)],
    };
    let line = "The highlighter should cover this line of text exactly.";
    // The first line of a block starts at its top and is about 19 page units high, so the
    // middle of the line is 10 units below the top.
    let flow = notecraft_storage::write_canvas_ordered(
        &format!("---\ntitle: {name} flow\n---\n{line}\n"),
        &[highlighter("s1", 48.0, 124.0 + 10.0, 480.0)],
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap();
    std::fs::write(folder.join(format!("{name} flow.notecraft")), flow).unwrap();
    let placed_text =
        format!("---\ntitle: {name} placed\n---\n<!-- notecraft:container id=c1 -->\n{line}\n");
    let placed = notecraft_storage::write_canvas_ordered(
        &placed_text,
        &[highlighter("s1", 310.0, 205.0 + 10.0, 480.0)],
        &[notecraft_storage::CanvasContainer {
            id: "c1".into(),
            x: 310.0,
            y: 205.0,
            w: Some(520.0),
        }],
        &[],
        &[],
        &[],
    )
    .unwrap();
    std::fs::write(folder.join(format!("{name} placed.notecraft")), placed).unwrap();
    let got = collect(dir.path(), &ExportScope::Section(name.into())).unwrap();
    got.section_bytes(&WriteOptions::default()).unwrap().bytes
}

const BATCH8_CHECKLIST: &str =
    "Batch 8: shapes, page color, rule lines, and ink over text (docs/onenote-write.md section 18).
Close batches 5, 6, and 7 first. Each file is its own section; open them one at a time.

B8-SH1-line-arrow.one            A line and an arrow (the arrow has a head).
B8-SH2-closed-shapes.one         A rectangle, an oval, a triangle, and a diamond.
B8-SH3-graph.one                 The graph (two axes) shape alone.
B8-SH4-colored-shapes.one        A thick blue rectangle, a thin red oval, a green arrow.
B8-SH5-shapes-sample-regen.one   The shapes sample read and written again (needs the samples).
B8-SH6-ink-to-shape-regen.one    The ink-to-shape sample read and written again (needs the samples).
B8-PC1-page-colors.one           Two pages: a pink page color and a light blue page color.
B8-RL1-rule-lines.one            Four pages: rule presets 1, 2, 7, and preset 2 with a page color.
B8-AL1-highlighter-on-text.one   Two pages: a highlighter drawn over a line of text.
B8-C1-control.one                Control: one plain text page.

For each file record: opens with no error; no red mark on the section tab.
 SH1 to SH4: each shape is there, in the place and size drawn, and OneNote treats it as a
   shape (click it: it can be selected, moved, resized, and the Draw tab Shapes tools or the
   Convert Ink to Shape tools act on it). Say whether the arrow has its head, and whether the
   SH4 colors and thickness show (the colors and weights are the pen of the outline; the
   samples had none, so that is the part to look at). SH3 is the graph with its two axes.
 SH5, SH6: the same as the shapes and the converted rectangles of the original samples.
 PC1: the first page is pink and the second light blue. If pink shows blue (or the reverse),
   the page color bytes are in the wrong order. If the page color is ignored, say so.
 RL1: page 1 narrow lines with a red margin, page 2 college lines with a red margin, page 3
   large grid, page 4 college lines on a page color. Check the lines show and the Rule Lines menu
   of the View tab names the preset that was written (narrow, college, large grid).
 AL1: on both pages the yellow highlighter should lie on the line of text. Say how far it is
   off, and which way (above, below, left of the first letter), on each page. Page 1 is a text
   block where the text flows; page 2 has the block placed to the right and down.
 C1 fails means the setup (close the earlier batches).

Reading: SH1 fails alone: the line and arrow containers. SH2 fails alone: the closed shape
geometry array. SH3 fails alone: the axes. SH4 shows no color or weight: the pen of the outline
is not what OneNote uses for a shape (report it, then the next try is to look for a property in
a colored shape made in OneNote). SH5 or SH6 fail with SH1 to SH4 passing: something in real
shapes that the synthetic ones lack. PC1 pink shows blue: swap the bytes. RL1 pages without
lines: the property set of that preset. AL1 off by the same amount in both pages: the offset of
the text inside its outline, to be added in the export.
";

fn write_batch8(dir: &std::path::Path, samples: Option<&std::path::Path>) -> Vec<String> {
    std::fs::create_dir_all(dir).unwrap();
    let mut names = Vec::new();
    // Ink over text, through the export path (collect, map, write).
    let bytes = alignment_section("B8 AL1 highlighter on text");
    check("B8-AL1", &bytes);
    std::fs::write(dir.join("B8-AL1-highlighter-on-text.one"), bytes).unwrap();
    names.push("B8-AL1-highlighter-on-text.one".to_owned());

    let mut put = |file: &str, tree: &Section| {
        let bytes = write_checked(file, tree, &WriteOptions::default());
        std::fs::write(dir.join(file), bytes).unwrap();
        names.push(file.to_owned());
    };
    let black = pen(None, None);
    use InkShapeKind as K;

    // Shapes of the default pen: each file one family, so a failure names the kind.
    let t = written_section(
        "B8 SH1 line and arrow",
        vec![shape_page(
            "B8 SH1 line and arrow",
            "A line above and an arrow below.\n",
            vec![
                one(K::Line, 3_000, 9_000, 9_000, 1_500, black),
                one(K::Arrow, 3_000, 13_000, 9_000, -2_000, black),
            ],
        )],
    );
    put("B8-SH1-line-arrow.one", &t);

    let t = written_section(
        "B8 SH2 closed shapes",
        vec![shape_page(
            "B8 SH2 closed shapes",
            "Four closed shapes.\n",
            vec![
                one(K::Rectangle, 2_500, 8_000, 5_500, 3_500, black),
                one(K::Oval, 10_000, 8_000, 5_500, 3_500, black),
                one(K::Triangle, 2_500, 13_000, 5_500, 4_000, black),
                one(K::Diamond, 10_000, 13_000, 5_500, 4_000, black),
            ],
        )],
    );
    put("B8-SH2-closed-shapes.one", &t);

    let t = written_section(
        "B8 SH3 graph",
        vec![shape_page(
            "B8 SH3 graph",
            "The graph shape.\n",
            vec![one(K::Axes, 3_000, 8_000, 8_000, 6_000, black)],
        )],
    );
    put("B8-SH3-graph.one", &t);

    // A colored shape, and two weights: the pen of the outline stroke carries both.
    let t = written_section(
        "B8 SH4 colored shapes",
        vec![shape_page(
            "B8 SH4 colored shapes",
            "A thick blue rectangle, a thin red oval, and a green arrow.\n",
            vec![
                one(
                    K::Rectangle,
                    2_500,
                    8_000,
                    6_000,
                    3_500,
                    pen(Some((0x00, 0x4F, 0x8B)), Some(350)),
                ),
                one(
                    K::Oval,
                    10_000,
                    8_000,
                    6_000,
                    3_500,
                    pen(Some((0xE7, 0x12, 0x25)), Some(25)),
                ),
                one(
                    K::Arrow,
                    2_500,
                    14_000,
                    12_000,
                    0,
                    pen(Some((0x00, 0x8C, 0x3A)), Some(100)),
                ),
            ],
        )],
    );
    put("B8-SH4-colored-shapes.one", &t);

    // The maintainer's shape samples, read and written again with identifiers of their own.
    if let Some(dir_in) = samples {
        if let Some(s) = regenerated(dir_in, "S6-", "B8 SH5 shapes sample") {
            if !shape_kinds(&s).is_empty() {
                put("B8-SH5-shapes-sample-regen.one", &s);
            }
        }
        if let Some(s) = regenerated(dir_in, "S7-", "B8 SH6 ink to shape sample") {
            if !shape_kinds(&s).is_empty() {
                put("B8-SH6-ink-to-shape-regen.one", &s);
            }
        }
    }

    // Page colors: pink and light blue, so a swapped byte order is plain to see.
    let t = written_section(
        "B8 PC1 page colors",
        vec![
            look_page(
                "B8 PC1 pink",
                "  color: \"#FFC0CB\"\n",
                "This page is pink.",
            ),
            look_page(
                "B8 PC1 light blue",
                "  color: \"#ADD8FF\"\n",
                "This page is light blue.",
            ),
        ],
    );
    put("B8-PC1-page-colors.one", &t);

    // Rule lines: each decoded preset, and a page with a color and rule lines.
    let t = written_section(
        "B8 RL1 rule lines",
        vec![
            look_page(
                "B8 RL1 narrow",
                "  paper: lined\n  paper_spacing: narrow\n",
                "Preset 1, narrow lines.",
            ),
            look_page(
                "B8 RL1 college",
                "  paper: lined\n",
                "Preset 2, college lines.",
            ),
            look_page(
                "B8 RL1 large grid",
                "  paper: grid\n  paper_spacing: large\n",
                "Preset 7, large grid.",
            ),
            look_page(
                "B8 RL1 college on color",
                "  paper: lined\n  color: \"#FFF2CC\"\n",
                "Preset 2 on a cream page.",
            ),
        ],
    );
    put("B8-RL1-rule-lines.one", &t);

    let t = md_tree("B8 C1 plain", "This is one line of plain text.\n");
    put("B8-C1-control.one", &t);

    std::fs::write(dir.join("CHECKLIST.txt"), BATCH8_CHECKLIST).unwrap();
    names
}

/// The files of the eighth hand check:
/// `NOTECRAFT_WRITER_OUT=<folder> [NOTECRAFT_ONENOTE_SAMPLES=<samples>] cargo test -p
/// notecraft-engine --test onenote_write_out write_batch8 -- --ignored`.
#[test]
#[ignore]
fn write_batch8_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let samples = std::env::var("NOTECRAFT_ONENOTE_SAMPLES")
        .ok()
        .map(PathBuf::from);
    let names = write_batch8(&PathBuf::from(dir), samples.as_deref());
    eprintln!("batch 8: {} files", names.len());
}

/// The synthetic files of batch 8 are strict clean and read back with their shapes, page
/// colors, and rule lines; none of this needs the samples.
#[test]
fn batch8_synthetic_files_are_strict_and_read_back() {
    let dir = std::env::temp_dir().join(format!("nc-batch8-{}", std::process::id()));
    let names = write_batch8(&dir, None);
    assert_eq!(names.len(), 8, "{names:?}");
    for n in &names {
        let bytes = std::fs::read(dir.join(n)).unwrap();
        let s = read_section(&bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        use InkShapeKind as K;
        match n.as_str() {
            "B8-SH1-line-arrow.one" => assert_eq!(shape_kinds(&s), vec![K::Line, K::Arrow]),
            "B8-SH2-closed-shapes.one" => assert_eq!(
                shape_kinds(&s),
                vec![K::Rectangle, K::Oval, K::Triangle, K::Diamond]
            ),
            "B8-SH3-graph.one" => assert_eq!(shape_kinds(&s), vec![K::Axes]),
            "B8-SH4-colored-shapes.one" => {
                assert_eq!(shape_kinds(&s), vec![K::Rectangle, K::Oval, K::Arrow]);
                let pens: Vec<InkPen> = s.pages[0]
                    .content
                    .iter()
                    .filter_map(|c| match c {
                        PageContent::Ink(g) => g.strokes.first().map(|s| s.pen),
                        _ => None,
                    })
                    .collect();
                assert_eq!(pens[0].color, Some(Rgb(0x00, 0x4F, 0x8B)));
                assert_eq!(pens[0].width, Some(350));
                assert_eq!(pens[1].width, Some(25));
            }
            "B8-PC1-page-colors.one" => {
                assert_eq!(s.pages[0].color, Some(Rgb(0xFF, 0xC0, 0xCB)));
                assert_eq!(s.pages[1].color, Some(Rgb(0xAD, 0xD8, 0xFF)));
            }
            "B8-RL1-rule-lines.one" => {
                let presets: Vec<u8> = s
                    .pages
                    .iter()
                    .map(|p| p.rules.as_ref().map_or(0, |r| r.preset))
                    .collect();
                assert_eq!(presets, vec![1, 2, 7, 2]);
                assert_eq!(s.pages[3].color, Some(Rgb(0xFF, 0xF2, 0xCC)));
            }
            "B8-AL1-highlighter-on-text.one" => {
                assert_eq!(s.pages.len(), 2);
                for p in &s.pages {
                    let highlighters = p
                        .content
                        .iter()
                        .filter(|c| matches!(c, PageContent::Ink(g) if g.strokes.iter().any(|s| s.pen.highlighter)))
                        .count();
                    assert_eq!(highlighters, 1, "{}", p.title);
                }
            }
            "B8-C1-control.one" => assert!(shape_kinds(&s).is_empty()),
            other => panic!("unexpected {other}"),
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
