//! The hand check on 4abe5d7, check 3 (docs/onenote-write.md section 30): a section OneNote
//! saved lists a page whose object space holds only its version history, and the file is longer
//! than its header's cbExpectedFileLength with zeros only after it.
//!
//! The synthetic tests build that structure with the test builders. The private test reads the
//! maintainer's file when `NOTECRAFT_ONENOTE_HANDCHECK` names the folder that holds
//! `handcheck-4abe5d7/Gamma.one`; unset, it returns at once. Its assertions name structure only.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::PathBuf;

use common::build_store;
use common::samples::{example_section, version_history_only_section};
use notecraft_onenote::tree::Section;
use notecraft_onenote::{read_section, NoFiles, ReadErrorKind, ReadOptions, ReadWarning};

fn read(bytes: &[u8]) -> (Section, Vec<ReadWarning>) {
    let r = read_section(bytes, &NoFiles, &ReadOptions::default()).expect("section reads");
    (r.value, r.warnings)
}

fn all_warnings(s: &Section, top: &[ReadWarning]) -> Vec<String> {
    top.iter()
        .chain(s.warnings.iter())
        .chain(s.pages.iter().flat_map(|p| p.warnings.iter()))
        .map(|w| w.detail.clone())
        .collect()
}

#[test]
fn a_page_with_only_version_history_is_content_missing_and_named_by_its_cached_title() {
    let (s, w) = read(&build_store(&version_history_only_section("Typed later")));
    assert_eq!(s.pages.len(), 2);
    assert!(s.pages[0].unreadable.is_none());
    assert_eq!(s.pages[0].title, "Read");
    let missing = &s.pages[1];
    let e = missing
        .unreadable
        .as_ref()
        .expect("the page is not readable");
    assert_eq!(e.kind, ReadErrorKind::ContentMissing);
    assert!(e.to_string().contains("version history"), "{e}");
    assert!(e.to_string().contains("no content"), "{e}");
    // The report names the page by the title the section caches for it.
    assert_eq!(missing.title, "Typed later");
    assert!(
        !all_warnings(&s, &w)
            .iter()
            .any(|d| d.contains("BadReference")),
        "{:#?}",
        all_warnings(&s, &w)
    );
}

#[test]
fn zeros_after_the_header_length_are_not_a_warning() {
    let mut bytes = build_store(&example_section());
    bytes.extend(std::iter::repeat_n(0u8, 66_704));
    let (s, w) = read(&bytes);
    assert_eq!(s.pages.len(), 1);
    assert!(
        !all_warnings(&s, &w)
            .iter()
            .any(|d| d.contains("cbExpectedFileLength")),
        "{w:#?}"
    );
}

#[test]
fn data_after_the_header_length_is_noted_without_guessing_why() {
    let mut bytes = build_store(&example_section());
    bytes.extend_from_slice(&[0, 0, 7, 0, 0, 0, 0, 0]);
    let (_, w) = read(&bytes);
    let note = w
        .iter()
        .find(|x| x.detail.contains("cbExpectedFileLength"))
        .expect("a note on the length");
    assert!(
        note.detail.contains("does not count the last 8 bytes"),
        "{}",
        note.detail
    );
    assert!(!note.detail.contains("open"), "{}", note.detail);
}

/// The maintainer's file (private, never committed).
#[test]
fn private_gamma_reads_every_page_the_file_holds() {
    let Some(dir) = std::env::var_os("NOTECRAFT_ONENOTE_HANDCHECK") else {
        return;
    };
    let path = PathBuf::from(dir)
        .join("handcheck-4abe5d7")
        .join("Gamma.one");
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let (s, w) = read(&bytes);
    let notes = all_warnings(&s, &w);
    assert!(
        !notes.iter().any(|d| d.contains("BadReference")),
        "{notes:#?}"
    );
    assert!(
        !notes.iter().any(|d| d.contains("cbExpectedFileLength")),
        "{notes:#?}"
    );
    // Three page series: the two pages whose content the file holds read with text; the
    // third page's object space holds only its version history, so it is content missing,
    // named by its cached title.
    assert_eq!(s.pages.len(), 3);
    let read_ok: Vec<_> = s.pages.iter().filter(|p| p.unreadable.is_none()).collect();
    assert_eq!(read_ok.len(), 2);
    assert!(read_ok.iter().any(|p| !p.content.is_empty()));
    let missing: Vec<_> = s
        .pages
        .iter()
        .filter_map(|p| p.unreadable.as_ref().map(|e| (p, e)))
        .collect();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].1.kind, ReadErrorKind::ContentMissing);
    assert!(!missing[0].0.title.trim().is_empty());
    // Nothing after the length the header records but zeros.
    let len = u64::from_le_bytes(bytes[0xC4..0xCC].try_into().unwrap()) as usize;
    assert!(len < bytes.len());
    assert!(bytes[len..].iter().all(|b| *b == 0));
}
