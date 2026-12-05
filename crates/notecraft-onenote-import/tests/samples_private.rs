//! Opt-in test on the maintainer's private sample files (docs/onenote-import.md section 13).
//! Set `NOTECRAFT_ONENOTE_SAMPLES` to the folder that holds them; unset, every test returns at
//! once. Assertions name structure only.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use notecraft_markdown::TagSet;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};
use notecraft_onenote_import::{import_section, ImportNode, ImportOptions, ImportPage};

fn pages(name: &str) -> Option<Vec<ImportPage>> {
    let dir = std::env::var_os("NOTECRAFT_ONENOTE_SAMPLES")?;
    let bytes = std::fs::read(PathBuf::from(dir).join(name)).ok()?;
    let r = read_section(&bytes, &NoFiles, &ReadOptions::default()).ok()?;
    let imp = import_section(
        &r.value,
        &r.warnings,
        ImportOptions {
            notebook_name: "Notes".into(),
            source_name: name.into(),
            tags: TagSet::default(),
            fallback_section_name: None,
            report_page: true,
        },
    );
    let mut out = Vec::new();
    for n in imp.nodes {
        if let ImportNode::Section(s) = n {
            if s.name != "Import report" {
                out.extend(s.pages);
            }
        }
    }
    Some(out)
}

#[test]
fn ink_pages_become_canvas_pages_with_strokes() {
    for name in ["S2-ink-pens.one", "S4-ink-in-text.one", "S5-ink-erase.one"] {
        let Some(p) = pages(name) else {
            continue;
        };
        assert!(
            p.iter().any(|x| x.text.contains("\"ink\"")),
            "{name}: no ink written"
        );
    }
}

#[test]
fn page_style_sample_writes_style_keys() {
    let Some(p) = pages("S9-page-color-rules.one") else {
        return;
    };
    assert!(p.iter().any(|x| x.text.contains("paper: grid")));
    assert!(p.iter().any(|x| x.text.contains("color:")));
}

#[test]
fn link_sample_has_markdown_or_page_links() {
    let Some(p) = pages("S10-links.one") else {
        return;
    };
    assert!(p
        .iter()
        .any(|x| x.text.contains("](http") || x.text.contains("[[")));
}

#[test]
fn equation_sample_writes_display_math() {
    let Some(p) = pages("S14-equations.one") else {
        return;
    };
    assert!(p.iter().any(|x| x.text.contains("$$")));
}

#[test]
fn printout_sample_has_the_file_and_ordered_page_pictures() {
    let Some(p) = pages("S8-printout.one") else {
        return;
    };
    let page = p.iter().find(|x| x.text.contains(" page 1")).unwrap();
    let one = page.text.find(" page 1").unwrap();
    let two = page.text.find(" page 2").unwrap();
    assert!(one < two);
    // The attached PDF is the source file, byte for byte.
    let Some(dir) = std::env::var_os("NOTECRAFT_ONENOTE_SAMPLES") else {
        return;
    };
    let Ok(src) = std::fs::read(PathBuf::from(dir).join("S8-printout-source.pdf")) else {
        return;
    };
    assert!(page.attachments.iter().any(|a| a.data.as_slice() == src));
}

#[test]
fn large_attachments_keep_their_bytes_whole() {
    let Some(p) = pages("S19-files.one") else {
        return;
    };
    for a in p.iter().flat_map(|x| x.attachments.iter()) {
        if a.data.starts_with(b"%PDF") {
            let tail = &a.data[a.data.len().saturating_sub(1024)..];
            assert!(tail.windows(5).any(|w| w == b"%%EOF"), "{}", a.name);
        }
        if a.name.ends_with(".png") {
            assert!(a.data.starts_with(&[0x89, b'P', b'N', b'G']));
        }
    }
}

#[test]
fn table_and_style_samples_import() {
    if let Some(p) = pages("S11-tables.one") {
        assert!(p.iter().any(|x| x.text.contains('|')));
    }
    if let Some(p) = pages("S17-styles.one") {
        assert!(p.iter().any(|x| x.text.contains("\n> ")));
    }
}
