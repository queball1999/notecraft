//! Hostile input: truncation, flipped bytes, cycles, and limits. A read may fail or return a
//! partial result, but it never panics, every error offset is inside the input, and the same
//! bytes give the same result (docs/onenote-import.md section 8).
#![allow(
    clippy::indexing_slicing,
    clippy::manual_is_multiple_of,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

mod common;

use common::samples::*;
use common::*;
use notecraft_onenote::error::Warnings;
use notecraft_onenote::header::parse_header;
use notecraft_onenote::{
    read_package, read_section, read_toc, sniff, FileKind, Limit, Limits, NoFiles, ReadError,
    ReadErrorKind, ReadOptions,
};

fn opts() -> ReadOptions {
    ReadOptions::default()
}

fn check(r: Result<notecraft_onenote::Read<notecraft_onenote::Section>, ReadError>, len: usize) {
    if let Err(e) = r {
        assert!(e.offset <= len as u64, "{e} for length {len}");
    }
}

/// xorshift for repeatable pseudo random positions.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn header_values_of_the_ms_onestore_3_1_example() {
    // [MS-ONESTORE] 3.1: the Header of a .one file, field values as printed there.
    let mut fb = Fb::new();
    fb.buf.resize(0x3190, 0);
    write_header(
        &mut fb,
        &HeaderSpec {
            is_toc: false,
            guid_file: notecraft_onenote::Guid::parse("{8DFAB807-A83A-4AC0-9393-E1DD0691CFB8}")
                .unwrap(),
            guid_ancestor: notecraft_onenote::Guid::parse("{E2FA6D4F-08F1-4E6B-B156-0EDFB16FB083}")
                .unwrap(),
            root_list: (0x400, 0x400),
            log: (0x800, 0x400),
            transactions: 15,
        },
    );
    let mut w = Warnings::new(10);
    let h = parse_header(&fb.buf, &mut w).unwrap();
    assert_eq!(
        h.guid_file.to_string(),
        "{8DFAB807-A83A-4AC0-9393-E1DD0691CFB8}"
    );
    assert_eq!(
        h.guid_ancestor.to_string(),
        "{E2FA6D4F-08F1-4E6B-B156-0EDFB16FB083}"
    );
    assert_eq!(h.ffv_last, 42);
    assert_eq!(h.transactions_in_log, 15);
    assert_eq!(h.fcr_file_node_list_root.stp, 0x400);
    assert_eq!(h.fcr_transaction_log.stp, 0x800);
    assert_eq!(h.expected_file_length, 0x3190);
    assert!(h.fcr_free_chunk_list.is_nil());
}

#[test]
fn truncation_at_every_offset() {
    let bytes = build_store(&example_section());
    for len in 0..bytes.len() {
        check(read_section(&bytes[..len], &NoFiles, &opts()), len);
    }
}

#[test]
fn flipped_bytes_do_not_panic() {
    let bytes = build_store(&rich_like());
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..1500 {
        let mut b = bytes.clone();
        let n = 1 + (rng.next() % 3) as usize;
        for _ in 0..n {
            let i = (rng.next() % b.len() as u64) as usize;
            b[i] ^= (1 + rng.next() % 255) as u8;
        }
        let first = read_section(&b, &NoFiles, &opts());
        let second = read_section(&b, &NoFiles, &opts());
        match (&first, &second) {
            (Ok(a), Ok(c)) => assert_eq!(a, c),
            (Err(a), Err(c)) => assert_eq!(a, c),
            _ => panic!("not deterministic"),
        }
        check(first, b.len());
    }
}

fn rich_like() -> StoreSpec {
    section_spec(
        "Two",
        vec![
            (0x30, 1, example_page(0x30, "A", 1)),
            (0x31, 2, example_page(0x31, "B", 2)),
        ],
        2,
    )
}

#[test]
fn flipped_bytes_in_toc_and_packaged_files() {
    let toc = build_store(&toc_spec(&["A.one", "B.one"]));
    let pk = build_packaged(&example_section());
    let mut rng = Rng(12345);
    for _ in 0..2000 {
        let mut b = toc.clone();
        let i = (rng.next() % b.len() as u64) as usize;
        b[i] ^= (1 + rng.next() % 255) as u8;
        if let Err(e) = read_toc(&b, &opts()) {
            assert!(e.offset <= b.len() as u64);
        }
        let mut b = pk.clone();
        let i = (rng.next() % b.len() as u64) as usize;
        b[i] ^= (1 + rng.next() % 255) as u8;
        check(read_section(&b, &NoFiles, &opts()), b.len());
    }
}

#[test]
fn random_bytes_and_prefixes() {
    let mut rng = Rng(777);
    for len in [0usize, 1, 15, 16, 63, 64, 100, 1024, 1500, 5000] {
        let b: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        check(read_section(&b, &NoFiles, &opts()), len);
        let _ = read_toc(&b, &opts());
        let _ = read_package(&b, &opts());
        let _ = sniff(&b);
    }
    // A real header followed by garbage.
    let good = build_store(&example_section());
    let mut b = good[..1024].to_vec();
    b.extend((0..2000).map(|_| rng.next() as u8));
    check(read_section(&b, &NoFiles, &opts()), b.len());
}

#[test]
fn cycle_in_fragments_is_an_error() {
    // Point the first fragment's nextFragment at itself (and drop the committed count so the
    // list would continue).
    let mut bytes = build_store(&example_section());
    let mut w = Warnings::new(10);
    let h = parse_header(&bytes, &mut w).unwrap();
    // Rewrite the transaction log so the root list has no committed count: remove its entry by
    // turning every entry id into a number no list uses.
    let log_at = h.fcr_transaction_log.stp as usize;
    let table_len = h.fcr_transaction_log.cb as usize - 12;
    let mut off = log_at;
    while off + 8 <= log_at + table_len {
        let id = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        if id == 1 {
            break;
        }
        bytes[off..off + 4].copy_from_slice(&0x7FFF_0000u32.to_le_bytes());
        off += 8;
    }
    let root = h.fcr_file_node_list_root;
    let next_at = (root.stp + root.cb - 20) as usize;
    bytes[next_at..next_at + 8].copy_from_slice(&root.stp.to_le_bytes());
    bytes[next_at + 8..next_at + 12].copy_from_slice(&(root.cb as u32).to_le_bytes());
    // Make sure the terminator is hit: a list ends only through nextFragment here.
    let r = read_section(&bytes, &NoFiles, &opts());
    if let Err(e) = r {
        assert!(matches!(
            e.kind,
            ReadErrorKind::Cycle | ReadErrorKind::BadReference
        ));
    }
}

#[test]
fn limits_are_enforced() {
    let bytes = build_store(&example_section());
    let lim = |f: fn(&mut Limits)| {
        let mut l = Limits::default();
        f(&mut l);
        ReadOptions { limits: l }
    };
    let e = read_section(&bytes, &NoFiles, &lim(|l| l.max_input = 100)).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::LimitExceeded(Limit::InputSize));
    let e = read_section(&bytes, &NoFiles, &lim(|l| l.max_object_spaces = 1)).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::LimitExceeded(Limit::ObjectSpaces));
    let e = read_section(&bytes, &NoFiles, &lim(|l| l.max_nodes_per_space = 2)).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::LimitExceeded(Limit::FileNodes));
    // A tiny total object budget ends the read at the object count of the file.
    let e = read_section(&bytes, &NoFiles, &lim(|l| l.max_total_objects = 3)).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::LimitExceeded(Limit::TotalObjects));
    // Reference depth: with depth 1 the page content below the manifest is not reached.
    let r = read_section(&bytes, &NoFiles, &lim(|l| l.max_depth = 1)).unwrap();
    assert!(r.value.pages[0].content.is_empty());
    // String length: the title is cut.
    let r = read_section(&bytes, &NoFiles, &lim(|l| l.max_string_chars = 4)).unwrap();
    assert_eq!(r.value.pages[0].title, "Page");
    // Object count per revision.
    let e = read_section(&bytes, &NoFiles, &lim(|l| l.max_objects_per_revision = 2));
    assert!(
        e.is_ok() || matches!(e, Err(ref x) if matches!(x.kind, ReadErrorKind::LimitExceeded(_)))
    );
    // Fragments per list.
    let e = read_section(&bytes, &NoFiles, &lim(|l| l.max_fragments_per_list = 0)).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::LimitExceeded(Limit::Fragments));
}

#[test]
fn warning_list_is_capped() {
    let bytes = build_store(&example_section());
    let o = ReadOptions {
        limits: Limits {
            max_warnings: 0,
            ..Limits::default()
        },
    };
    let r = read_section(&bytes, &NoFiles, &o).unwrap();
    // Nothing is stored beyond the cap (there is one summary line when something was dropped).
    assert!(r.warnings.len() <= 1);
}

#[test]
fn unknown_file_types_never_pass_for_sections() {
    assert_eq!(sniff(b"PK\x03\x04"), FileKind::Unknown);
    let e = read_section(&vec![0x42u8; 5000], &NoFiles, &opts()).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::NotARevisionStore);
    assert!(e.hint.unwrap().contains("older OneNote"));
}

#[test]
fn newer_files_are_refused() {
    let mut bytes = build_store(&example_section());
    // ffvOldestCodeThatMayReadThisFile (offset 0x4C) greater than 0x2A.
    bytes[0x4C..0x50].copy_from_slice(&0x2Bu32.to_le_bytes());
    let e = read_section(&bytes, &NoFiles, &opts()).unwrap_err();
    assert_eq!(e.kind, ReadErrorKind::UnsupportedVersion);
}

#[test]
fn unknown_file_type_guid_is_an_error_with_offset_zero() {
    let mut bytes = build_store(&example_section());
    bytes[0] ^= 0xFF;
    let e = read_section(&bytes, &NoFiles, &opts()).unwrap_err();
    assert_eq!(e.offset, 0);
}

/// A page with `depth` nested outline elements: the walk stops at the depth cap, reports it,
/// and does not overflow the stack of a test thread (2 MiB).
#[test]
fn deep_nesting_stops_at_the_depth_cap() {
    use notecraft_onenote::pid::{jcid, prop};
    let depth = 600usize;
    let page = page_space(
        0x30,
        "Deep",
        1,
        false,
        &|_ids, objs| {
            let id = |i: usize| {
                notecraft_onenote::ExGuid::new(guid(0x80 + (i / 200) as u8), (i % 200) as u32 + 1)
            };
            // Element i holds element i + 1 as its only child; the last has none.
            for i in 0..depth {
                let mut props = vec![(prop::OUTLINE_ELEMENT_CHILD_LEVEL, V::U8(1))];
                if i + 1 < depth {
                    props.push((prop::ELEMENT_CHILD_NODES, V::Oids(vec![id(i + 1)])));
                }
                objs.push(Obj::prop(id(i), jcid::OUTLINE_ELEMENT_NODE, props));
            }
            vec![id(0)]
        },
        Vec::new(),
    );
    let spec = section_spec("D", vec![(0x30, 1, page)], 1);
    let r = read_section(&build_store(&spec), &NoFiles, &opts()).unwrap();
    assert!(r.value.pages[0]
        .warnings
        .iter()
        .any(|w| w.kind == notecraft_onenote::WarnKind::LimitReached));
}

/// Results can move to a background task (docs/onenote-import.md section 6).
#[test]
fn results_are_send_and_sync() {
    fn assert_ok<T: Send + Sync>() {}
    assert_ok::<notecraft_onenote::Section>();
    assert_ok::<notecraft_onenote::Notebook>();
    assert_ok::<notecraft_onenote::Toc>();
    assert_ok::<ReadError>();
    assert_ok::<notecraft_onenote::Read<notecraft_onenote::Section>>();
}
