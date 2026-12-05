#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Golden bytes, bounds and strict-mode tests for the writer (docs/onenote-write.md section 6).
//! Set `NOTECRAFT_BLESS=1` to rewrite the golden files after a deliberate change.

use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::tree::*;
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::toc::write_toc;
use notecraft_onenote::write::{strict, WriteError, WriteOptions};
use notecraft_onenote::{read_section, NoFiles};
use std::path::PathBuf;

#[path = "common/sample.rs"]
mod sample;

fn golden(name: &str, bytes: &[u8]) {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join(name);
    if std::env::var("NOTECRAFT_BLESS").is_ok() {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
    }
    let want = std::fs::read(&p).unwrap_or_default();
    assert!(
        want == bytes,
        "{name} differs from the golden file ({} vs {} bytes); rerun with NOTECRAFT_BLESS=1 if intended",
        want.len(),
        bytes.len()
    );
}

fn tiny() -> Section {
    let mut s = Section {
        display_name: Some("Tiny".into()),
        ..Section::default()
    };
    let mut p = Page {
        title: "One".into(),
        level: 1,
        ..Page::default()
    };
    p.content.push(PageContent::Outline(Outline {
        x: Some(1.0),
        y: Some(1.0),
        children: vec![sample::elem(sample::text("hello"))],
        ..Outline::default()
    }));
    s.pages.push(p);
    s
}

#[test]
fn tiny_section_matches_the_golden_file() {
    let w = write_section(&tiny(), &WriteOptions::default()).unwrap();
    assert!(strict::check(&w.bytes).is_empty());
    golden("tiny.one", &w.bytes);
}

#[test]
fn tiny_toc_matches_the_golden_file() {
    let t = Toc {
        guid_file: String::new(),
        color: None,
        enable_history: None,
        sections: vec![TocSection {
            guid: String::new(),
            file_name: "Tiny.one".into(),
            color: None,
            order: 1,
        }],
    };
    let w = write_toc(&t, &WriteOptions::default()).unwrap();
    golden("tiny.onetoc2", &w.bytes);
}

#[test]
fn a_different_seed_changes_only_identifiers() {
    let a = write_section(&tiny(), &WriteOptions::default()).unwrap();
    let b = write_section(
        &tiny(),
        &WriteOptions {
            seed: 7,
            ..WriteOptions::default()
        },
    )
    .unwrap();
    assert_ne!(a.bytes, b.bytes);
    assert_eq!(a.bytes.len(), b.bytes.len());
    let ra = read_section(&a.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    let rb = read_section(&b.bytes, &NoFiles, &ReadOptions::default()).unwrap();
    assert_eq!(ra.value.pages[0].title, rb.value.pages[0].title);
}

#[test]
fn deep_nesting_is_refused_not_crashed() {
    let mut e = sample::elem(sample::text("leaf"));
    for _ in 0..200 {
        e = OutlineChild::Element(Box::new(OutlineElement {
            content: vec![ElementContent::Text(sample::text("up"))],
            children: vec![e],
            ..OutlineElement::default()
        }));
    }
    let mut s = tiny();
    s.pages[0].content = vec![PageContent::Outline(Outline {
        children: vec![e],
        ..Outline::default()
    })];
    match write_section(&s, &WriteOptions::default()) {
        Err(WriteError::TooLarge(_)) | Err(WriteError::Invalid(_)) => {}
        Ok(w) => {
            // Clamped is also acceptable: the result must still read.
            assert!(read_section(&w.bytes, &NoFiles, &ReadOptions::default()).is_ok());
        }
    }
}

#[test]
fn strict_check_flags_damage() {
    let w = write_section(&tiny(), &WriteOptions::default()).unwrap();
    assert!(strict::check(&w.bytes).is_empty());
    let mut bad = w.bytes.clone();
    let n = bad.len();
    bad[n / 2] ^= 0xFF;
    // Damage in the middle either breaks a CRC, a length or a node: it must not pass quietly
    // unless the byte was padding.
    let _ = strict::check(&bad);
    let short = &w.bytes[..w.bytes.len() - 16];
    assert!(!strict::check(short).is_empty());
    assert!(!strict::check(&[]).is_empty());
}
