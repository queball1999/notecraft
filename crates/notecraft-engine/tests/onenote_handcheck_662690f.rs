#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The hand check on 662690f (docs/onenote-write.md section 29): a table header survives
//! markdown to OneNote and back, and the note tag states are written as OneNote writes them.
//! Everything is synthetic.

use notecraft_markdown::TagSet;
use notecraft_onenote::observed::dump::{dump, DumpOptions};
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};
use notecraft_onenote_export::{export_section, ExportPage, ExportReport, ExportSection, NoMedia};
use notecraft_onenote_import::{import_section, ImportNode, ImportOptions};

/// The `.one` bytes of one page with the markdown `md`, strict clean.
fn written(md: &str) -> Vec<u8> {
    let section = ExportSection {
        name: "Check".into(),
        pages: vec![ExportPage {
            title: "Check".into(),
            level: 1,
            created: Some(1_760_000_000),
            modified: Some(1_760_003_600),
            source: md.into(),
            ..ExportPage::default()
        }],
        ..ExportSection::default()
    };
    let tree = export_section(&section, &NoMedia, &mut ExportReport::default());
    let w = write_section(&tree, &WriteOptions::default()).unwrap();
    let problems = strict::check(&w.bytes);
    assert!(problems.is_empty(), "{problems:#?}");
    w.bytes
}

fn read(bytes: &[u8]) -> Section {
    read_section(bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value
}

/// Markdown to OneNote and back: the page text the import writes.
fn trip(md: &str) -> String {
    let back = read(&written(md));
    let imp = import_section(
        &back,
        &[],
        ImportOptions {
            notebook_name: "Check".into(),
            source_name: "Check.one".into(),
            tags: TagSet::default(),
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

fn table_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.trim_start().starts_with('|'))
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

fn first_table(s: &Section) -> Table {
    for p in &s.pages {
        for c in &p.content {
            if let PageContent::Outline(o) = c {
                for k in &o.children {
                    if let OutlineChild::Element(e) = k {
                        for ct in &e.content {
                            if let ElementContent::Table(t) = ct {
                                return t.clone();
                            }
                        }
                    }
                }
            }
        }
    }
    panic!("no table");
}

#[test]
fn a_markdown_table_header_comes_back_as_the_header() {
    let md = "| A | B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n";
    let once = trip(md);
    let lines = table_lines(&once);
    assert_eq!(lines.len(), 4, "{once}");
    assert_eq!(lines[0], "| A | B |", "{once}");
    assert!(lines[1].contains("---"), "{once}");
    assert_eq!(lines[2], "| 1 | 2 |", "{once}");
    assert!(!once.contains("**A**"), "{once}");
    // Again: the header stays the header, and no row is added.
    let twice = trip(&once);
    assert_eq!(table_lines(&twice), lines, "{twice}");
    // The OneNote table has the header as its first (bold) row and the body rows.
    let t = first_table(&read(&written(&once)));
    assert_eq!(t.rows, 3);
}

#[test]
fn a_table_without_a_header_keeps_its_rows_both_ways() {
    // A table OneNote made has no bold first row: it comes back with the empty header
    // NoteCraft hides, and that header is not written as a row on the way to OneNote.
    let md = "| | |\n|---|---|\n| a | b |\n| c | d |\n";
    let t = first_table(&read(&written(md)));
    assert_eq!(t.rows, 2);
    let once = trip(md);
    let lines = table_lines(&once);
    assert_eq!(lines.len(), 4, "{once}");
    assert!(lines[0].chars().all(|c| c == '|' || c == ' '), "{once}");
    assert_eq!(lines[2], "| a | b |", "{once}");
    assert_eq!(table_lines(&trip(&once)), lines);
    assert_eq!(first_table(&read(&written(&once))).rows, 2);
}

#[test]
fn a_bold_first_row_with_no_body_rows_stays_a_row() {
    let md = "| | |\n|---|---|\n| **x** | **y** |\n";
    let once = trip(md);
    assert!(once.contains("**x**"), "{once}");
}

/// The NoteTagState values of the page's tags, from the dump: (NoteTagCompleted is zero,
/// NoteTagCompleted equals NoteTagCreated, ActionItemStatus).
fn tag_states(bytes: &[u8]) -> Vec<(bool, bool, u16)> {
    let text = dump(bytes, &DumpOptions::default());
    let mut out = Vec::new();
    let mut created: Option<String> = None;
    let mut completed: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        let value = || l.split('=').nth(1).map(|v| v.trim().to_owned());
        if l.starts_with("0x346e ") {
            created = value();
        } else if l.starts_with("0x346f ") {
            completed = value();
        } else if l.starts_with("0x3470 ") {
            let status = value()
                .and_then(|v| v.split_whitespace().last().map(str::to_owned))
                .and_then(|v| u16::from_str_radix(v.trim_start_matches("0x"), 16).ok())
                .unwrap();
            let (cr, co) = (created.take().unwrap(), completed.take().unwrap());
            out.push((co.contains("0x0 "), cr == co, status));
        }
    }
    out
}

#[test]
fn tag_states_are_written_as_onenote_writes_them() {
    // S16 (observed): OneNote writes an Important or Question tag (no check box) with
    // ActionItemStatus 1 and a completion time equal to its creation time, and an open To Do
    // check box with status 0 and completion time zero. OneNote's API shows the first as
    // completed="true", for its own tags too; the reader keeps no completed state for it.
    let bytes = written("Important text #important\n\n- [ ] open item\n");
    let states = tag_states(&bytes);
    assert!(states.contains(&(false, true, 1)), "{states:?}");
    assert!(states.contains(&(true, false, 0)), "{states:?}");
    let back = read(&bytes);
    let mut tags = Vec::new();
    for p in &back.pages {
        for c in &p.content {
            if let PageContent::Outline(o) = c {
                for k in &o.children {
                    if let OutlineChild::Element(e) = k {
                        for ct in &e.content {
                            if let ElementContent::Text(t) = ct {
                                tags.extend(t.tags.iter().cloned());
                            }
                        }
                    }
                }
            }
        }
    }
    let important = tags.iter().find(|t| !t.checkable).unwrap();
    assert!(!important.completed);
    let todo = tags.iter().find(|t| t.checkable).unwrap();
    assert!(!todo.completed);
}
