#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Opt-in diagnostics writer (docs/onenote-write.md section 11): rewrites private sample files
//! with the writer so the structure can be compared with `onenote-dump --compare`. Set
//! `NOTECRAFT_ONENOTE_SAMPLES` (the samples) and `NOTECRAFT_WRITER_OUT` (where to write); unset,
//! the test returns at once. Nothing from the samples is committed.

use notecraft_onenote::write::cabw::{write_cab, Pack, PackEntry};
use notecraft_onenote::write::carry::source_spaces;
use notecraft_onenote::write::emit::{write_section_with, PageSource};
use notecraft_onenote::write::strict;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};
use std::path::PathBuf;

#[test]
fn rewrite_samples_for_comparison() {
    let (Some(dir), Some(out)) = (
        std::env::var_os("NOTECRAFT_ONENOTE_SAMPLES"),
        std::env::var_os("NOTECRAFT_WRITER_OUT"),
    ) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let opts = WriteOptions::default();
    // The real package, unpacked and packed again by our Cabinet writer (stored, MSZIP).
    if let Ok(pkg) = std::fs::read(dir.join("S13-notebook.onepkg")) {
        let mut w = notecraft_onenote::error::Warnings::new(64);
        let entries = notecraft_onenote::cab::read_cab(
            &pkg,
            &notecraft_onenote::error::Limits::default(),
            &mut w,
        )
        .unwrap();
        let sub = out.join("s13");
        std::fs::create_dir_all(&sub).unwrap();
        let mut pack: Vec<PackEntry> = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let ext = e.path.rsplit('.').next().unwrap_or("bin");
            std::fs::write(sub.join(format!("{i}.{ext}")), &e.data).unwrap();
            pack.push(PackEntry {
                path: e.path.clone(),
                data: e.data.clone(),
            });
        }
        if let Some(toc) = entries.iter().find(|e| e.path == "Open Notebook.onetoc2") {
            let t = notecraft_onenote::read_toc(&toc.data, &ReadOptions::default())
                .unwrap()
                .value;
            let w = notecraft_onenote::write::toc::write_toc(&t, &opts).unwrap();
            std::fs::write(sub.join("toc.regen.onetoc2"), &w.bytes).unwrap();
        }
        std::fs::write(
            out.join("A1-cab-stored-real.onepkg"),
            write_cab(&pack, Pack::None).unwrap(),
        )
        .unwrap();
        std::fs::write(
            out.join("A2-cab-mszip-real.onepkg"),
            write_cab(&pack, Pack::Mszip).unwrap(),
        )
        .unwrap();
    }
    for name in ["S16-tags.one", "S17-styles.one", "S1-ink-one-stroke.one"] {
        let Ok(bytes) = std::fs::read(dir.join(name)) else {
            continue;
        };
        let tree = read_section(&bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        let spaces = source_spaces(&bytes).unwrap();
        let copy: Vec<PageSource> = spaces.into_iter().map(PageSource::Copy).collect();
        let w = write_section_with(&tree, &copy, &opts).unwrap();
        let stem = name.trim_end_matches(".one");
        std::fs::write(out.join(format!("{stem}.copy.one")), &w.bytes).unwrap();
        let p = strict::check(&w.bytes);
        eprintln!("{name} copy: {} reader notes", p.len());
        let w = write_section_with(&tree, &[], &opts).unwrap();
        std::fs::write(out.join(format!("{stem}.regen.one")), &w.bytes).unwrap();
        let p = strict::check(&w.bytes);
        eprintln!("{name} regen: {} reader notes", p.len());
    }
}
