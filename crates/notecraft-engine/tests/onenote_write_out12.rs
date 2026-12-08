#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The twelfth hand check (docs/onenote-write.md section 22): markdown constructs OneNote has no
//! form for (footnotes, definition lists, thematic breaks, HTML blocks) and equations. The
//! plain tests write each one, read it back and import it. The ignored test writes the files
//! for the maintainer: `NOTECRAFT_WRITER_OUT=<folder> cargo test -p notecraft-engine --test
//! onenote_write_out12 -- --ignored`. Everything is synthetic.

use std::fs;
use std::path::Path;

use notecraft_markdown::TagSet;
use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles};
use notecraft_onenote_export::{
    export_section, ExportPage, ExportReport, ExportSection, NoMedia, ReportKind,
};
use notecraft_onenote_import::{import_section, ImportNode, ImportOptions};

fn section(name: &str, md: &str) -> ExportSection {
    ExportSection {
        guid: None,
        name: name.into(),
        scope: String::new(),
        color: Some((0x4A, 0x90, 0xD9)),
        pages: vec![ExportPage {
            title: name.into(),
            level: 0,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            source: md.into(),
            ..ExportPage::default()
        }],
        tags: None,
    }
}

/// The section written, strict clean, with the report of what the export did.
fn written(name: &str, md: &str) -> (Vec<u8>, ExportReport) {
    let mut rep = ExportReport::default();
    let tree = export_section(&section(name, md), &NoMedia, &mut rep);
    let w = write_section(&tree, &WriteOptions::default()).unwrap();
    let p = strict::check(&w.bytes);
    assert!(p.is_empty(), "{name}: {p:#?}");
    (w.bytes, rep)
}

/// The markdown of the page read back and imported.
fn round_trip(name: &str, md: &str) -> (String, ExportReport) {
    let (bytes, rep) = written(name, md);
    let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let imp = import_section(
        &tree,
        &[],
        ImportOptions {
            notebook_name: name.to_owned(),
            source_name: format!("{name}.one"),
            tags: TagSet::default(),
            fallback_section_name: Some(name.to_owned()),
            report_page: false,
        },
    );
    let mut text = String::new();
    for n in &imp.nodes {
        if let ImportNode::Section(s) = n {
            for p in &s.pages {
                text.push_str(&p.text);
            }
        }
    }
    (text, rep)
}

#[test]
fn footnotes_come_back_as_footnotes() {
    let md = "A claim[^a] and another[^b].\n\n[^a]: The first source.\n[^b]: The second,\n    over two lines.\n";
    let (text, rep) = round_trip("B12 foot", md);
    assert!(text.contains("claim[^1]"), "{text}");
    assert!(text.contains("another[^2]"), "{text}");
    assert!(text.contains("[^1]: The first source."), "{text}");
    assert!(text.contains("[^2]: The second, over two lines."), "{text}");
    assert!(rep.items.iter().any(|e| e.kind == ReportKind::Emulated));
}

#[test]
fn a_definition_list_is_bold_term_and_indented_definitions() {
    let md = "Apple\n: A fruit.\n: Also a company.\n\nPear\n: Another fruit.\n";
    let (text, rep) = round_trip("B12 deflist", md);
    for want in [
        "Apple",
        "A fruit.",
        "Also a company.",
        "Pear",
        "Another fruit.",
    ] {
        assert!(text.contains(want), "{want} in {text}");
    }
    assert!(text.contains("**Apple**"), "{text}");
    assert!(rep.items.iter().any(|e| e.kind == ReportKind::Emulated));
}

#[test]
fn a_thematic_break_is_a_line_and_comes_back_a_break() {
    let (text, rep) = round_trip("B12 rule", "Above.\n\n---\n\nBelow.\n");
    assert!(text.contains("Above."));
    assert!(text.contains("Below."));
    assert!(
        text.contains("---") || text.contains("***") || text.contains("___"),
        "{text}"
    );
    assert!(!text.contains("______"), "{text}");
    assert!(rep
        .items
        .iter()
        .all(|e| e.kind != ReportKind::ConstructAsText));
}

#[test]
fn a_simple_html_block_is_written_as_onenote_content() {
    let md = "<p>Plain and <b>bold</b> and <i>italic</i>.</p>\n\n<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>\n";
    let (text, rep) = round_trip("B12 html", md);
    assert!(text.contains("**bold**"), "{text}");
    assert!(
        text.contains("*italic*") || text.contains("_italic_"),
        "{text}"
    );
    assert!(
        // The header cells come back as the header (docs/onenote-write.md 29.3).
        text.contains("| A | B |") && text.contains("| 1 | 2 |"),
        "{text}"
    );
    assert!(rep.items.iter().any(|e| e.kind == ReportKind::Emulated));
}

#[test]
fn reference_style_links_are_already_inline() {
    let md = "See [the site][s].\n\n[s]: https://example.com/page\n";
    let (text, _) = round_trip("B12 reflink", md);
    assert!(text.contains("(https://example.com/page)"), "{text}");
}

#[test]
fn a_display_equation_is_kept_built_up() {
    let md = "$$\\frac{a}{b}+x^2$$\n";
    let (text, _) = round_trip("B12 eq", md);
    assert!(text.contains("\\frac{a}{b}"), "{text}");
    assert!(text.contains("x}^{2}") || text.contains("x^2"), "{text}");
}

#[test]
fn an_inline_equation_survives_as_linear_text() {
    let md = "Area is $\\pi r^2$ here.\n";
    let (text, _) = round_trip("B12 eqinline", md);
    assert!(text.contains("Area is"), "{text}");
    assert!(text.contains("r^2"), "{text}");
}

/// The files for the maintainer: (file name, section and page name, markdown, what to see).
const FILES: &[(&str, &str, &str)] = &[
    (
        "B12-F1-footnotes",
        "A claim with a note[^a] and another one[^b].\n\nSecond paragraph, citing the first again[^a].\n\n[^a]: The first source. It has two sentences.\n[^b]: The second source, with **bold** text.\n",
        "Superscript 1 and 2 after the words, and a Notes heading with a numbered list at the end.",
    ),
    (
        "B12-D1-definition-list",
        "Apple\n: A round fruit.\n: Also a company.\n\nPear\n: A fruit that is wider at the bottom.\n\nZebra\n: A striped animal.\n",
        "Each term in bold, each definition on its own line indented under it.",
    ),
    (
        "B12-R1-thematic-break",
        "Text above the break.\n\n---\n\nText below the break.\n",
        "A gray line of underscores between the two paragraphs.",
    ),
    (
        "B12-H1-html-block",
        "<p>A paragraph with <b>bold</b>, <i>italic</i>, <u>underline</u> and a <a href=\"https://example.com\">link</a>.</p>\n\n<table><tr><th>Name</th><th>Value</th></tr><tr><td>One</td><td>1</td></tr><tr><td>Two</td><td>2</td></tr></table>\n\n<details><summary>Not simple</summary>kept as text</details>\n",
        "The paragraph formatted, a real table, and the last block kept as its source text.",
    ),
    (
        "B12-E1-equations-observed",
        "$$\\frac{a}{b}$$\n\n$$x^2$$\n\n$$x_i$$\n\n$$\\sum_{k=0}^{n} x_k$$\n\n$$\\binom{n}{k}$$\n\n$$\\cos x$$\n",
        "Six equations on their own lines. Do they show built up (stacked fraction, raised 2, big sigma with limits) and can you click into them and edit them?",
    ),
    (
        "B12-E2-equations-unobserved",
        "$$\\sqrt{x+1}$$\n\n$$\\sqrt[3]{x}$$\n\n$$\\int_0^1 f(x)\\,dx$$\n\n$$\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}$$\n\n$$\\hat{x}$$\n\n$$\\alpha+\\beta=\\pi$$\n",
        "These kinds were never seen in a sample, so they are written as linear text (a root as the radical sign and parentheses, and so on). Say how each shows.",
    ),
    (
        "B12-E3-equation-inline",
        "The area is $\\pi r^2$ and the ratio is $\\frac{a}{b}$ inside a sentence.\n",
        "Does OneNote show the two equations in the sentence, as text, or as equations?",
    ),
    (
        "B12-C1-control",
        "This is one line of plain text.\n",
        "A plain line. If it opens, the files above that fail are about their content.",
    ),
];

fn checklist() -> String {
    let mut s = String::from(
        "Batch 12: constructs OneNote has no form for, and equations (docs/onenote-write.md section 22).\n\
Open each file in OneNote (desktop). For each, say: opens or not, and what you see.\n\n",
    );
    for (i, (name, _, want)) in FILES.iter().enumerate() {
        s.push_str(&format!("{}. {name}.one\n   Expected: {want}\n\n", i + 1));
    }
    s.push_str(
        "Then copy any of the pages into NoteCraft (or import the file) to see them come back.\n",
    );
    s
}

fn write_batch12(dir: &Path) -> Vec<String> {
    fs::create_dir_all(dir).unwrap();
    let mut names = Vec::new();
    for (name, md, _) in FILES {
        let (bytes, _) = written(name, md);
        let file = format!("{name}.one");
        fs::write(dir.join(&file), bytes).unwrap();
        names.push(file);
    }
    fs::write(dir.join("CHECKLIST.txt"), checklist()).unwrap();
    names
}

#[test]
#[ignore = "writes files for the maintainer's hand check; set NOTECRAFT_WRITER_OUT"]
fn write_batch12_for_the_maintainer() {
    let Ok(dir) = std::env::var("NOTECRAFT_WRITER_OUT") else {
        return;
    };
    let names = write_batch12(Path::new(&dir));
    eprintln!("batch 12: {} files: {names:?}", names.len());
}

#[test]
fn every_file_of_batch12_is_strict_and_reads_back() {
    let dir = std::env::temp_dir().join(format!("nc-batch12-{}", std::process::id()));
    let names = write_batch12(&dir);
    assert_eq!(names.len(), FILES.len());
    for n in &names {
        let bytes = fs::read(dir.join(n)).unwrap();
        read_section(&bytes, &NoFiles, &ReadOptions::default()).unwrap();
    }
    let _ = fs::remove_dir_all(&dir);
}
