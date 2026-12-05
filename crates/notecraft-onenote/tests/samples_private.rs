//! Opt-in test on the maintainer's private sample files (docs/onenote-import.md section 13).
//! Set `NOTECRAFT_ONENOTE_SAMPLES` to the folder that holds them; unset, every test returns at
//! once. The files are never committed and the assertions name structure only.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use notecraft_onenote::tree::{Page, PageContent, Section};
use notecraft_onenote::{read_section, NoFiles, ReadOptions};

fn sample(name: &str) -> Option<Section> {
    let dir = std::env::var_os("NOTECRAFT_ONENOTE_SAMPLES")?;
    let path = PathBuf::from(dir).join(name);
    let bytes = std::fs::read(path).ok()?;
    Some(
        read_section(&bytes, &NoFiles, &ReadOptions::default())
            .expect("sample reads")
            .value,
    )
}

fn strokes(page: &Page) -> usize {
    page.content
        .iter()
        .map(|c| match c {
            PageContent::Ink(g) => g.strokes.len(),
            _ => 0,
        })
        .sum()
}

fn skipped(page: &Page) -> usize {
    page.content
        .iter()
        .map(|c| match c {
            PageContent::Ink(g) => g.skipped,
            _ => 0,
        })
        .sum()
}

#[test]
fn one_stroke_sample_decodes_every_stroke() {
    let Some(s) = sample("S1-ink-one-stroke.one") else {
        return;
    };
    let total: usize = s.pages.iter().map(strokes).sum();
    assert!(total >= 1);
    assert_eq!(s.pages.iter().map(skipped).sum::<usize>(), 0);
}

#[test]
fn ink_samples_decode_without_skips() {
    for name in [
        "S2-ink-pens.one",
        "S4-ink-in-text.one",
        "S5-ink-erase.one",
        "S5a-before-erase.one",
        "S7-ink-to-shape.one",
    ] {
        let Some(s) = sample(name) else {
            continue;
        };
        assert_eq!(s.pages.iter().map(skipped).sum::<usize>(), 0, "{name}");
        assert!(s.pages.iter().map(strokes).sum::<usize>() > 0, "{name}");
    }
}

#[test]
fn rule_and_color_sample() {
    let Some(s) = sample("S9-page-color-rules.one") else {
        return;
    };
    let with_color = s.pages.iter().filter(|p| p.color.is_some()).count();
    let presets: Vec<u8> = s
        .pages
        .iter()
        .filter_map(|p| p.rules.as_ref().map(|r| r.preset))
        .collect();
    assert_eq!(with_color, 3);
    assert!(presets.contains(&2) && presets.contains(&7));
}

#[test]
fn package_section_colors_and_names() {
    let Some(dir) = std::env::var_os("NOTECRAFT_ONENOTE_SAMPLES") else {
        return;
    };
    let Ok(bytes) = std::fs::read(PathBuf::from(dir).join("S13-notebook.onepkg")) else {
        return;
    };
    let nb = notecraft_onenote::read_package(&bytes, &ReadOptions::default())
        .expect("package reads")
        .value;
    let mut sections: Vec<&notecraft_onenote::tree::Section> = Vec::new();
    let mut skipped = 0;
    for e in nb
        .entries
        .iter()
        .chain(nb.groups.iter().flat_map(|g| g.entries.iter()))
    {
        match e {
            notecraft_onenote::tree::NotebookEntry::Section(s) => sections.push(s),
            notecraft_onenote::tree::NotebookEntry::Skipped(_) => skipped += 1,
        }
    }
    assert_eq!((sections.len(), skipped, nb.groups.len()), (3, 0, 1));
    assert!(sections.iter().all(|s| s.color.is_some()));
    assert!(sections
        .iter()
        .all(|s| s.display_name.as_deref().is_some_and(|n| !n.is_empty())));
}
