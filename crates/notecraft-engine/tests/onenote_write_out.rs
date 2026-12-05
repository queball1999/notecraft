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
//! else; the files made from the maintainer's own samples (B and D) are written when the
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
use notecraft_onenote::write::WriteOptions;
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

/// A tree page with one file and one picture, for the attachment bisect.
fn tree_section(name: &str, build: impl FnOnce(&mut Page)) -> Vec<u8> {
    let mut rep = ExportReport::default();
    let mut tree = export_section(
        &section(name, vec![page(name, 1, "Text above.\n")]),
        &NoMedia,
        &mut rep,
    );
    if let Some(p) = tree.pages.first_mut() {
        build(p);
    }
    let w = write_section(&tree, &WriteOptions::default()).unwrap();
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

fn inline_element(content: ElementContent) -> OutlineChild {
    OutlineChild::Element(Box::new(OutlineElement {
        child_level: Some(1),
        content: vec![content],
        ..OutlineElement::default()
    }))
}

fn push_inline(p: &mut Page, c: ElementContent) {
    match p.content.first_mut() {
        Some(PageContent::Outline(o)) => o.children.push(inline_element(c)),
        _ => p.content.push(PageContent::Outline(Outline {
            x: Some(1.0),
            y: Some(3.0),
            children: vec![inline_element(c)],
            ..Outline::default()
        })),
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

#[test]
#[ignore]
fn write_files_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let opts = WriteOptions::default();
    let media = |_: &str, t: &str| (t == "picture.png").then(|| png(64, 64));
    let put = |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).unwrap();

    // ---- C: synthetic sections ----
    put(
        "C01-one-page-text.one",
        &md_section("C01 plain", "This is one line of plain text.\n", &NoMedia),
    );

    // C02 is the whole formatting page; C02a to C02h are one feature each.
    let rich = "# Heading one\n\n## Heading two\n\nPlain, **bold**, *italic*, <u>underline</u>, ~~strike~~ \
and `code` in one paragraph.\n\n- bullet one\n- bullet two\n  - nested bullet\n\n1. first\n2. second\n\n\
- [ ] open task\n- [x] done task\n\n> A quoted line.\n\n```\nfn main() {}\n```\n\nA [web link](https://example.org).\n";
    put(
        "C02-formatting-lists.one",
        &md_section("C02 formatting", rich, &NoMedia),
    );
    let parts: [(&str, &str, &str); 8] = [
        (
            "C02a-char-formatting.one",
            "C02a chars",
            "Plain, **bold**, *italic*, <u>underline</u>, ~~strike~~ and `code`.\n",
        ),
        (
            "C02b-headings.one",
            "C02b headings",
            "# Heading one\n\n## Heading two\n\nBody text.\n",
        ),
        (
            "C02c-bullets.one",
            "C02c bullets",
            "- bullet one\n- bullet two\n- bullet three\n",
        ),
        (
            "C02d-numbered.one",
            "C02d numbered",
            "1. first\n2. second\n3. third\n",
        ),
        (
            "C02e-nested-bullets.one",
            "C02e nested",
            "- top\n  - nested one\n  - nested two\n- top again\n",
        ),
        (
            "C02f-todo-tasks.one",
            "C02f tasks",
            "- [ ] open task\n- [x] done task\n",
        ),
        (
            "C02g-quote-code.one",
            "C02g quote code",
            "> A quoted line.\n\n```\nfn main() {}\n```\n",
        ),
        (
            "C02h-link.one",
            "C02h link",
            "A [web link](https://example.org) in a line.\n",
        ),
    ];
    for (file_name, title, md) in parts {
        put(file_name, &md_section(title, md, &NoMedia));
    }

    let tp = "A table:\n\n| Name | Count |\n|---|---|\n| apples | 3 |\n| pears | 5 |\n\nA picture:\n\n![gradient](picture.png)\n";
    put(
        "C03-table-picture.one",
        &md_section("C03 table picture", tp, &media),
    );

    let mut rep = ExportReport::default();
    let s = export_section(
        &section(
            "C04 levels",
            vec![
                page("Top page", 1, "Top.\n"),
                page("Subpage", 2, "Sub.\n"),
                page("Sub-subpage", 3, "Deep.\n"),
                page("Second top page", 1, "Second.\n"),
            ],
        ),
        &NoMedia,
        &mut rep,
    );
    let w = write_section(&s, &opts).unwrap();
    check("levels", &w.bytes);
    put("C04-subpages.one", &w.bytes);

    // C05: the attachment and the picture, together and one by one.
    put(
        "C05-attachment-page-picture.one",
        &tree_section("C05 all", |p| {
            p.content
                .push(PageContent::File(file(Some(2.0), Some(10.0))));
            p.content
                .push(PageContent::Image(picture(Some(2.0), Some(14.0))));
        }),
    );
    put(
        "C05a-attachment-in-outline.one",
        &tree_section("C05a file in outline", |p| {
            push_inline(p, ElementContent::File(file(None, None)));
        }),
    );
    put(
        "C05b-attachment-on-page.one",
        &tree_section("C05b file on page", |p| {
            p.content
                .push(PageContent::File(file(Some(2.0), Some(10.0))));
        }),
    );
    put(
        "C05c-picture-on-page.one",
        &tree_section("C05c picture on page", |p| {
            p.content
                .push(PageContent::Image(picture(Some(2.0), Some(10.0))));
        }),
    );

    // C06: a hybrid. Its source is a section of its own (not saved), so the identifiers of the
    // copied pages differ from every other file of the batch.
    let mut rep = ExportReport::default();
    let base = export_section(
        &section(
            "C06 hybrid",
            vec![
                page("Hybrid top", 1, "Top.\n"),
                page("Hybrid sub", 2, "Sub.\n"),
                page("Hybrid sub-sub", 3, "Deep.\n"),
                page("Hybrid second", 1, "Second.\n"),
            ],
        ),
        &NoMedia,
        &mut rep,
    );
    let src = write_section(&base, &opts).unwrap().bytes;
    let read = read_section(&src, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let mut changed = read.clone();
    if let Some(p) = changed.pages.get_mut(1) {
        p.title = "Hybrid sub (rewritten)".into();
    }
    let sources: Vec<PageSource> = source_spaces(&src)
        .unwrap()
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            if i == 1 {
                PageSource::Regenerate(s)
            } else {
                PageSource::Copy(s)
            }
        })
        .collect();
    let w = write_section_with(&changed, &sources, &opts).unwrap();
    check("hybrid", &w.bytes);
    put("C06-hybrid.one", &w.bytes);

    // C07 and C08: two different notebooks (a notebook shares its identity with a notebook of
    // the same name and content, so the two must not be the same notebook).
    let nb = |name: &str, a: &str, b: &str, g: &str, gs: &str| ExportNotebook {
        name: name.into(),
        color: Some((0x7A, 0x5C, 0xC2)),
        sections: vec![
            section(
                a,
                vec![page("One", 1, "First.\n"), page("Two", 1, "Second.\n")],
            ),
            section(b, vec![page("Three", 1, tp)]),
        ],
        groups: vec![ExportGroup {
            name: g.into(),
            color: None,
            sections: vec![section(gs, vec![page("Four", 1, "In a group.\n")])],
            groups: vec![],
        }],
    };
    let (w, _) = export_package(
        &nb(
            "Notebook seven",
            "First section",
            "Second section",
            "A group",
            "Grouped section",
        ),
        &media,
        &opts,
        Pack::Mszip,
    )
    .unwrap();
    let r = notecraft_onenote::read_package(&w.bytes, &ReadOptions::default()).unwrap();
    assert_eq!(r.value.groups.len(), 1);
    put("C07-notebook-mszip.onepkg", &w.bytes);
    let (w, _) = export_package(
        &nb(
            "Notebook eight",
            "Alpha section",
            "Beta section",
            "B group",
            "Grouped beta",
        ),
        &media,
        &opts,
        Pack::None,
    )
    .unwrap();
    put("C08-notebook-stored.onepkg", &w.bytes);

    // ---- T: note tags from markdown, no real file needed ----
    put(
        "T01-one-tag.one",
        &md_section("T01 one tag", "#important Remember this line.\n", &NoMedia),
    );
    put(
        "T02-tags.one",
        &md_section(
            "T02 tags",
            "#important Important line.\n\n#question A question line.\n\n#idea An idea line.\n\n\
#highlight A highlighted line.\n\n#ship-it A custom tag line.\n\n- [ ] open task\n- [x] done task\n\n\
Some text with #contact inside the line.\n",
            &NoMedia,
        ),
    );

    // ---- B and D: the maintainer's own files, when the samples folder is set ----
    let Some(samples) = std::env::var_os("NOTECRAFT_ONENOTE_SAMPLES").map(PathBuf::from) else {
        return;
    };
    if let Ok(bytes) = std::fs::read(samples.join("S16-tags.one")) {
        let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        // B1: the pages copied, the store layer ours (the same identifiers as the source).
        let copy: Vec<PageSource> = source_spaces(&bytes)
            .unwrap()
            .into_iter()
            .map(PageSource::Copy)
            .collect();
        let w = write_section_with(&tree, &copy, &opts).unwrap();
        check_rules("B1", &w.bytes);
        put("B1-real-rewritten.one", &w.bytes);
        // B2a: regenerated with new section and page identifiers.
        let mut fresh = tree.clone();
        fresh.guid.clear();
        for p in &mut fresh.pages {
            p.guid = None;
        }
        let w = write_section_with(&fresh, &[], &opts).unwrap();
        check_rules("B2a", &w.bytes);
        put("B2a-regenerated-new-ids.one", &w.bytes);
        // B2b: regenerated with the identifiers of the source (as batch 2 did).
        let w = write_section_with(&tree, &[], &opts).unwrap();
        check_rules("B2b", &w.bytes);
        put("B2b-regenerated-same-ids.one", &w.bytes);
    }
    for (name, out) in [
        ("S16-tags.one", "D1-S16-tags-roundtrip.onepkg"),
        ("S17-styles.one", "D1-S17-styles-roundtrip.onepkg"),
    ] {
        let Ok(bytes) = std::fs::read(samples.join(name)) else {
            continue;
        };
        let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        let imp = import_section(
            &tree,
            &[],
            ImportOptions {
                notebook_name: name.trim_end_matches(".one").to_owned(),
                source_name: name.to_owned(),
                tags: TagSet::default(),
                fallback_section_name: Some(name.trim_end_matches(".one").to_owned()),
                report_page: false,
            },
        );
        let mut nb = export_input(&imp);
        // The sections of these notebooks use the tag gallery the import ended with.
        for s in &mut nb.sections {
            s.tags = Some(imp.tags.clone());
        }
        let (w, _) = export_package(&nb, &NoMedia, &opts, Pack::Mszip).unwrap();
        put(out, &w.bytes);
        if name == "S16-tags.one" {
            // The same section as a plain section file, to tell the package from the content.
            let mut rep = ExportReport::default();
            if let Some(s) = nb.sections.first() {
                let t = export_section(s, &NoMedia, &mut rep);
                let w = write_section(&t, &opts).unwrap();
                check("D1 section", &w.bytes);
                put("D2-S16-tags-section.one", &w.bytes);
            }
        }
    }
}
