//! LZX (Cabinet compression type 3) from streams written by the test encoder of
//! `tests/common/lzx.rs`, which follows the LZXD format of [MS-PATCH] 2.2, and the bounds of
//! docs/onenote-import.md section 4.3.
#![allow(
    clippy::indexing_slicing,
    clippy::manual_is_multiple_of,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

mod common;

use common::lzx::{encode, gen_tokens, BlockKind, Token};
use common::*;
use notecraft_onenote::cab::read_cab;
use notecraft_onenote::error::Warnings;
use notecraft_onenote::lzx::Lzx;
use notecraft_onenote::{Limits, ReadErrorKind};

fn unpack(window_bits: u32, blocks: &[(BlockKind, usize)], seed: u64) {
    let tokens = gen_tokens(window_bits, blocks, seed);
    let enc = encode(window_bits, blocks, &tokens, None);
    let total: usize = blocks.iter().map(|b| b.1).sum();
    assert_eq!(enc.data.len(), total);
    let files = [CabFile {
        name: "a.one".into(),
        data: enc.data.clone(),
        folder: 0,
    }];
    let cab = build_cab(&files, Compress::Lzx(window_bits, enc.frames), true);
    let mut w = Warnings::new(10);
    let out = read_cab(&cab, &Limits::default(), &mut w).unwrap();
    assert_eq!(out.len(), 1);
    assert!(out[0].data == enc.data, "decoded data differs");
    assert!(w.is_empty(), "{:?}", w.finish());
}

#[test]
fn one_verbatim_block_over_several_frames() {
    unpack(16, &[(BlockKind::Verbatim, 100_000)], 7);
}

#[test]
fn small_stream_in_one_frame() {
    unpack(15, &[(BlockKind::Verbatim, 500)], 3);
}

#[test]
fn block_kinds_mix_and_blocks_end_inside_frames() {
    unpack(
        17,
        &[
            (BlockKind::Verbatim, 20_000),
            (BlockKind::Aligned, 30_001),
            (BlockKind::Uncompressed, 4_001),
            (BlockKind::Aligned, 10_000),
            (BlockKind::Uncompressed, 40_000),
            (BlockKind::Verbatim, 12_345),
        ],
        11,
    );
}

#[test]
fn uncompressed_block_that_ends_at_a_frame_end_with_an_odd_size() {
    unpack(
        15,
        &[
            (BlockKind::Verbatim, 100),
            (BlockKind::Uncompressed, 32_768 - 100 + 32_767),
            (BlockKind::Verbatim, 1_000),
        ],
        5,
    );
}

#[test]
fn long_distances_use_the_wide_offset_slots() {
    // Window 2^20 has 42 slots; offsets past 262144 use slots with 17 extra bits.
    unpack(
        20,
        &[
            (BlockKind::Aligned, 200_000),
            (BlockKind::Verbatim, 300_000),
        ],
        99,
    );
}

#[test]
fn every_window_size_decodes() {
    for bits in 15..=21 {
        unpack(
            bits,
            &[(BlockKind::Verbatim, 40_000), (BlockKind::Aligned, 30_000)],
            u64::from(bits),
        );
    }
}

#[test]
fn the_intel_e8_header_translates_call_targets_back() {
    let mut raw = vec![b'x'; 40];
    // E8 with the absolute target 100 at 3: relative 100 - 3.
    raw[3] = 0xE8;
    raw[4..8].copy_from_slice(&100i32.to_le_bytes());
    // An absolute target past the translation size stays.
    raw[12] = 0xE8;
    raw[13..17].copy_from_slice(&5000i32.to_le_bytes());
    // A negative target within -position: plus the translation size.
    raw[20] = 0xE8;
    raw[21..25].copy_from_slice(&(-5i32).to_le_bytes());
    // Inside the last 10 bytes: not scanned.
    raw[33] = 0xE8;
    raw[34..38].copy_from_slice(&7i32.to_le_bytes());
    let tokens: Vec<Token> = raw.iter().map(|b| Token::Lit(*b)).collect();
    let enc = encode(15, &[(BlockKind::Uncompressed, 40)], &tokens, Some(1000));
    let mut lzx = Lzx::new(15).unwrap();
    let mut out = Vec::new();
    lzx.decode_frame(&enc.frames[0].0, 40, &mut out).unwrap();
    let mut want = raw.clone();
    want[4..8].copy_from_slice(&97i32.to_le_bytes());
    want[21..25].copy_from_slice(&995i32.to_le_bytes());
    assert_eq!(out, want);
}

#[test]
fn two_files_share_one_window() {
    // Two LZX folders in one cabinet would need a second block list; one folder with two files
    // whose second file matches into the first covers the shared window.
    let blocks = [(BlockKind::Verbatim, 50_000)];
    let tokens = gen_tokens(16, &blocks, 21);
    let enc = encode(16, &blocks, &tokens, None);
    let (a, b) = enc.data.split_at(20_000);
    let files = [
        CabFile {
            name: "one.one".into(),
            data: a.to_vec(),
            folder: 0,
        },
        CabFile {
            name: "two.one".into(),
            data: b.to_vec(),
            folder: 0,
        },
    ];
    let cab = build_cab(&files, Compress::Lzx(16, enc.frames), true);
    let mut w = Warnings::new(10);
    let out = read_cab(&cab, &Limits::default(), &mut w).unwrap();
    assert_eq!(out.len(), 2);
    assert!(out[0].data == a);
    assert!(out[1].data == b);
}

fn sample_cab() -> Vec<u8> {
    let blocks = [(BlockKind::Verbatim, 3_000), (BlockKind::Aligned, 2_000)];
    let tokens = gen_tokens(15, &blocks, 4);
    let enc = encode(15, &blocks, &tokens, None);
    let files = [CabFile {
        name: "a.one".into(),
        data: enc.data,
        folder: 0,
    }];
    build_cab(&files, Compress::Lzx(15, enc.frames), true)
}

#[test]
fn damaged_lzx_data_is_an_error_or_different_bytes_but_never_a_panic() {
    let cab = sample_cab();
    let mut errors = 0;
    for i in (60..cab.len()).step_by(7) {
        for flip in [0x01u8, 0x80, 0xFF] {
            let mut bad = cab.clone();
            bad[i] ^= flip;
            let mut w = Warnings::new(10);
            if read_cab(&bad, &Limits::default(), &mut w).is_err() {
                errors += 1;
            }
        }
    }
    assert!(errors > 10, "{errors}");
    // Truncation anywhere.
    for n in (0..cab.len()).step_by(11) {
        let mut w = Warnings::new(10);
        let _ = read_cab(&cab[..n], &Limits::default(), &mut w);
    }
}

#[test]
fn an_unsupported_method_or_window_is_an_error_not_an_empty_package() {
    // Quantum (type 2), an unknown type 5, and a window of 2^30 are all refused.
    for method in [0x0002u16, 0x0005, 0x1E03, 0x0003, 0x0E03] {
        let mut cab = sample_cab();
        // CFFOLDER: coffCabStart (4), cCFData (2), typeCompress (2) at offset 36.
        cab[42..44].copy_from_slice(&method.to_le_bytes());
        let mut w = Warnings::new(10);
        let e = read_cab(&cab, &Limits::default(), &mut w).unwrap_err();
        assert!(
            matches!(e.kind, ReadErrorKind::Unsupported | ReadErrorKind::BadCab),
            "{method:#06x}: {e}"
        );
    }
}

#[test]
fn output_beyond_the_package_cap_is_refused() {
    let cab = sample_cab();
    let limits = Limits {
        max_package_total: 1000,
        ..Limits::default()
    };
    let mut w = Warnings::new(10);
    assert!(read_cab(&cab, &limits, &mut w).is_err());
}

#[test]
fn direct_decoder_checks() {
    let mut lzx = Lzx::new(15).unwrap();
    let mut out = Vec::new();
    // Block type 0 does not exist.
    assert!(lzx
        .decode_frame(&[0, 0, 0, 0, 0, 0], 100, &mut out)
        .is_err());
    // A frame longer than 32768 bytes.
    let mut lzx = Lzx::new(15).unwrap();
    assert!(lzx.decode_frame(&[0; 8], 40_000, &mut out).is_err());
}
