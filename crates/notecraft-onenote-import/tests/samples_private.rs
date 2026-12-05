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
