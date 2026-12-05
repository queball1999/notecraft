#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Writes the files the maintainer opens in OneNote (docs/onenote-write.md section 6.6). Run
//! with `NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-onenote-export --test write_out
//! -- --ignored`. Also checks that every file reads back strictly.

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
    }
}

fn check(name: &str, bytes: &[u8]) {
    let p = strict::check(bytes);
    assert!(p.is_empty(), "{name}: {p:#?}");
}

#[test]
#[ignore]
fn write_files_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let opts = WriteOptions::default();
    let media = |_: &str, t: &str| (t == "picture.png").then(|| png(64, 64));
    let put = |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).unwrap();

    // 1. One page of plain text.
    let mut rep = ExportReport::default();
    let s = export_section(
        &section(
            "Plain",
            vec![page("Hello", 1, "This is one line of plain text.\n")],
        ),
        &NoMedia,
        &mut rep,
    );
    let w = write_section(&s, &opts).unwrap();
    check("plain", &w.bytes);
    put("01-one-page-text.one", &w.bytes);

    // 2. Formatting, lists, tasks, quote, code, links, page dates.
    let rich = "# Heading one\n\n## Heading two\n\nPlain, **bold**, *italic*, <u>underline</u>, ~~strike~~ \
and `code` in one paragraph.\n\n- bullet one\n- bullet two\n  - nested bullet\n\n1. first\n2. second\n\n\
- [ ] open task\n- [x] done task\n\n> A quoted line.\n\n```\nfn main() {}\n```\n\nA [web link](https://example.org).\n";
    let s = export_section(
        &section("Formatting", vec![page("Formatting", 1, rich)]),
        &NoMedia,
        &mut rep,
    );
    let w = write_section(&s, &opts).unwrap();
    check("formatting", &w.bytes);
    put("02-formatting-lists.one", &w.bytes);

    // 3. Table and picture.
    let tp = "A table:\n\n| Name | Count |\n|---|---|\n| apples | 3 |\n| pears | 5 |\n\nA picture:\n\n![gradient](picture.png)\n";
    let s = export_section(
        &section("Table and picture", vec![page("Table and picture", 1, tp)]),
        &media,
        &mut rep,
    );
    let w = write_section(&s, &opts).unwrap();
    check("table", &w.bytes);
    put("03-table-picture.one", &w.bytes);

    // 4. Subpages and several pages.
    let s = export_section(
        &section(
            "Levels",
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
    put("04-subpages.one", &w.bytes);

    // 5. An attachment and a picture placed on the page itself, written from the tree.
    let mut tree = export_section(
        &section("Attachment", vec![page("Attachment", 1, "Text above.\n")]),
        &NoMedia,
        &mut rep,
    );
    if let Some(p) = tree.pages.first_mut() {
        p.content.push(PageContent::File(EmbeddedFile {
            name: Some("note.txt".into()),
            source_path: Some("C:\\note.txt".into()),
            extension: Some(".txt".into()),
            data: Some(Arc::new(b"attached text file\n".to_vec())),
            x: Some(2.0),
            y: Some(10.0),
            ..EmbeddedFile::default()
        }));
        p.content.push(PageContent::Image(Image {
            data: Some(Arc::new(png(32, 32))),
            format: ImageFormat::Png,
            alt_text: Some("on the page".into()),
            file_name: Some("page.png".into()),
            hyperlink: None,
            width: Some(4.0),
            height: Some(4.0),
            max_width: None,
            max_height: None,
            x: Some(2.0),
            y: Some(14.0),
            is_background: false,
            tags: vec![],
        }));
    }
    let w = write_section(&tree, &opts).unwrap();
    check("attachment", &w.bytes);
    put("05-attachment-page-picture.one", &w.bytes);

    // 6. The hybrid: page 1 copied from file 04, page 2 written again.
    let src = std::fs::read(dir.join("04-subpages.one")).unwrap();
    let read = read_section(&src, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let mut changed = read.clone();
    if let Some(p) = changed.pages.get_mut(1) {
        p.title = "Subpage (rewritten)".into();
    }
    let spaces = source_spaces(&src).unwrap();
    let sources: Vec<PageSource> = spaces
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
    put("06-hybrid.one", &w.bytes);

    // 7. A notebook as packages: MSZIP and stored.
    let nb = ExportNotebook {
        name: "Notebook".into(),
        color: Some((0x7A, 0x5C, 0xC2)),
        sections: vec![
            section(
                "First section",
                vec![page("One", 1, "First.\n"), page("Two", 1, "Second.\n")],
            ),
            section("Second section", vec![page("Three", 1, tp)]),
        ],
        groups: vec![ExportGroup {
            name: "A group".into(),
            color: None,
            sections: vec![section(
                "Grouped section",
                vec![page("Four", 1, "In a group.\n")],
            )],
            groups: vec![],
        }],
    };
    let (w, report) = export_package(&nb, &media, &opts, Pack::Mszip).unwrap();
    put("07-notebook-mszip.onepkg", &w.bytes);
    let r = notecraft_onenote::read_package(&w.bytes, &ReadOptions::default()).unwrap();
    assert_eq!(r.value.groups.len(), 1);
    let (w, _) = export_package(&nb, &media, &opts, Pack::None).unwrap();
    put("08-notebook-stored.onepkg", &w.bytes);
    put("09-export-report.txt", report.lines().join("\n").as_bytes());
}
