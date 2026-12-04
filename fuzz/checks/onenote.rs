//! Checks run by the OneNote reader fuzz targets and by their stable property-test twins in
//! `crates/notecraft-onenote/tests/fuzz_props.rs` (PR 3.16, docs/onenote-import.md section 8).
//! Each takes arbitrary bytes, never panics, and asserts the contract of the reader: every
//! error carries an offset inside the input, warnings stay capped, and the same bytes give the
//! same result.

#![allow(dead_code)]

use notecraft_onenote::{
    read_package, read_section, read_toc, sniff, Limits, NoFiles, ReadError, ReadOptions,
};

/// Small caps so a fuzz input cannot spend minutes or gigabytes: the limits of the reader are
/// the real ones scaled down.
fn opts() -> ReadOptions {
    ReadOptions {
        limits: Limits {
            max_input: 8 * 1024 * 1024,
            max_package: 8 * 1024 * 1024,
            max_blob: 4 * 1024 * 1024,
            max_entry_size: 4 * 1024 * 1024,
            max_package_total: 16 * 1024 * 1024,
            max_file_data_total: 16 * 1024 * 1024,
            max_total_objects: 200_000,
            max_nodes_per_space: 200_000,
            max_objects_per_revision: 100_000,
            max_entries: 1_000,
            ..Limits::default()
        },
    }
}

fn check_error(e: &ReadError, len: usize) {
    assert!(
        e.offset <= len as u64,
        "error offset {} past input length {len}: {e}",
        e.offset
    );
}

/// `read_section`: either layout, any bytes.
pub fn check_section(data: &[u8]) {
    let _ = sniff(data);
    let first = read_section(data, &NoFiles, &opts());
    match &first {
        Err(e) => check_error(e, data.len()),
        Ok(r) => {
            assert!(r.warnings.len() <= opts().limits.max_warnings + 1);
            for p in &r.value.pages {
                if let Some(e) = &p.unreadable {
                    check_error(e, data.len());
                }
            }
        }
    }
    let second = read_section(data, &NoFiles, &opts());
    match (first, second) {
        (Ok(a), Ok(b)) => assert!(a == b, "same bytes, different tree"),
        (Err(a), Err(b)) => assert!(a == b, "same bytes, different error"),
        _ => panic!("same bytes, different outcome"),
    }
}

/// `read_toc`: either layout, any bytes.
pub fn check_toc(data: &[u8]) {
    match read_toc(data, &opts()) {
        Err(e) => check_error(&e, data.len()),
        Ok(r) => assert!(r.warnings.len() <= opts().limits.max_warnings + 1),
    }
}

/// `read_package`: a Cabinet with sections inside, any bytes.
pub fn check_package(data: &[u8]) {
    match read_package(data, &opts()) {
        Err(e) => check_error(&e, data.len()),
        Ok(r) => assert!(r.warnings.len() <= opts().limits.max_warnings + 1),
    }
}
