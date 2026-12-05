//! Bounded property tests that mirror the `cargo fuzz` targets in `fuzz/` (PR 1.14, PR 3.16):
//! seeded mutations of spec made files and of every file under `tests/corpus/` (when the
//! maintainer's corpus is committed), a few thousand cases per entry point, the same checks as
//! the fuzz targets.
#![allow(
    clippy::indexing_slicing,
    clippy::manual_is_multiple_of,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

#[path = "../../../fuzz/checks/onenote.rs"]
mod checks;
mod common;
#[path = "../../../fuzz/checks/mutate.rs"]
mod mutate;
#[path = "common/sample.rs"]
mod sample;

use common::samples::*;
use common::*;
use mutate::{mutate, Rng};
use std::path::Path;

const CASES: usize = 1_500;

fn corpus(suffixes: &[&str]) -> Vec<Vec<u8>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("corpus");
    mutate::seeds_in(&dir, suffixes)
}

fn section_seeds() -> Vec<Vec<u8>> {
    let mut v = vec![
        build_store(&example_section()),
        build_packaged(&example_section()),
        build_store(&section_spec(
            "Two",
            vec![
                (0x30, 1, example_page(0x30, "A", 1)),
                (0x31, 2, example_page(0x31, "B", 2)),
            ],
            2,
        )),
    ];
    v.extend(corpus(&[".one"]));
    v
}

fn toc_seeds() -> Vec<Vec<u8>> {
    let mut v = vec![
        build_store(&toc_spec(&["A.one", "B.one"])),
        build_packaged(&toc_spec(&["A.one"])),
    ];
    v.extend(corpus(&[".onetoc2"]));
    v
}

fn package_seeds() -> Vec<Vec<u8>> {
    let toc = build_store(&toc_spec(&["A.one"]));
    let sec = build_store(&example_section());
    let files = [
        CabFile {
            name: "Nb/Nb.onetoc2".into(),
            data: toc,
            folder: 0,
        },
        CabFile {
            name: "Nb/A.one".into(),
            data: sec,
            folder: 0,
        },
    ];
    let lzx = common::lzx::compress(&files[1].data, 16, common::lzx::BlockKind::Verbatim);
    let mut v = vec![
        build_cab(&files, Compress::None, true),
        build_cab(&files, Compress::MszipStored, true),
        build_cab(&files, Compress::Lzx(16, lzx.frames), true),
    ];
    v.extend(corpus(&[".onepkg"]));
    v
}

/// Seeds for the LZX decoder check: window byte, frame size, then the payload of one frame.
fn lzx_seeds() -> Vec<Vec<u8>> {
    use common::lzx::{compress, BlockKind};
    let text: Vec<u8> = b"the quick brown fox jumps over the lazy dog. "
        .iter()
        .cycle()
        .take(4000)
        .copied()
        .collect();
    let mut v = Vec::new();
    for kind in [
        BlockKind::Verbatim,
        BlockKind::Aligned,
        BlockKind::Uncompressed,
    ] {
        let enc = compress(&text, 16, kind);
        let (payload, n) = &enc.frames[0];
        let mut seed = vec![1u8];
        seed.extend_from_slice(&(*n as u16).to_le_bytes());
        seed.extend_from_slice(payload);
        v.push(seed);
    }
    v
}

fn run(name: &str, seed: u64, seeds: &[Vec<u8>], check: fn(&[u8])) {
    for s in seeds {
        check(s);
    }
    let mut rng = Rng::new(seed);
    for i in 0..mutate::cases(CASES) {
        let data = if i % 6 == 5 {
            (0..rng.below(3000)).map(|_| rng.next_u64() as u8).collect()
        } else {
            mutate(&mut rng, seeds, &[])
        };
        let result = std::panic::catch_unwind(|| check(&data));
        assert!(
            result.is_ok(),
            "{name}: case {i} failed; input ({} bytes): {:02x?}",
            data.len(),
            &data[..data.len().min(256)]
        );
    }
}

#[test]
fn sections_survive_mutated_input() {
    run("section", 0x4F4E, &section_seeds(), checks::check_section);
}

#[test]
fn written_sections_round_trip_from_mutated_input() {
    let mut seeds = section_seeds();
    seeds.push(
        notecraft_onenote::write::emit::write_section(
            &sample::sample_section(),
            &notecraft_onenote::write::WriteOptions::default(),
        )
        .unwrap()
        .bytes,
    );
    run("roundtrip", 0x5254, &seeds, checks::check_roundtrip);
}

#[test]
fn tables_of_contents_survive_mutated_input() {
    run("toc", 0x544F, &toc_seeds(), checks::check_toc);
}

#[test]
fn packages_survive_mutated_input() {
    run("package", 0x504B, &package_seeds(), checks::check_package);
}

#[test]
fn lzx_survives_mutated_input() {
    run("lzx", 0x4C5A, &lzx_seeds(), checks::check_lzx);
}
