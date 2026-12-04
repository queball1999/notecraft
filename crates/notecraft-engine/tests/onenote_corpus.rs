//! Opt-in check of real OneNote files (docs/onenote-import.md section 7a).
//!
//! Set `NOTECRAFT_ONENOTE_CORPUS` to a folder that holds `.one`, `.onetoc2`, or `.onepkg`
//! files (the maintainer's private ones, never committed) and run this test. Without the
//! variable it passes at once. It checks structure only and prints counts, never text:
//!
//! - the file imports (no error, at least one section and page),
//! - no file or folder name made of object replacement or control characters,
//! - pictures and files are in the notebook as attachments, or counted as failed,
//! - the import report has no object replacement characters.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::Path;

use notecraft_engine::onenote_import::{import_to_folder, is_onenote_file};
use notecraft_markdown::TagSet;

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[test]
fn real_files_import_without_losing_pictures() {
    let Some(dir) = std::env::var_os("NOTECRAFT_ONENOTE_CORPUS") else {
        return;
    };
    let mut files = Vec::new();
    walk(Path::new(&dir), &mut files);
    files.retain(|p| is_onenote_file(&p.to_string_lossy()));
    files.sort();
    for src in files {
        // `.onetoc2` files import a whole notebook: they need their sibling sections.
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        let started = std::time::Instant::now();
        let written = import_to_folder(&src, &out, &TagSet::default())
            .unwrap_or_else(|e| panic!("{}: {e}", src.display()));
        let s = &written.summary;
        assert!(
            s.sections > 0 && s.pages > 0,
            "{}: nothing imported",
            src.display()
        );
        let mut all = Vec::new();
        walk(&out, &mut all);
        let mut attachments = 0usize;
        for p in &all {
            let rel = p.strip_prefix(&out).unwrap();
            for part in rel.components() {
                let name = part.as_os_str().to_string_lossy();
                assert!(
                    !name.contains('\u{FFFC}') && !name.chars().any(char::is_control),
                    "{}: odd file name {name:?}",
                    src.display()
                );
            }
            if rel.components().any(|c| c.as_os_str() == "attachments") {
                attachments += 1;
            }
        }
        let wanted = s.pictures + s.files;
        assert!(
            (wanted == 0) == (attachments == 0) || written.failed_attachments > 0,
            "{}: {wanted} pictures and files, {attachments} stored",
            src.display()
        );
        let report = fs::read_to_string(out.join(&written.report_page)).unwrap();
        assert!(!report.contains('\u{FFFC}'));
        eprintln!(
            "{}: {} sections, {} pages, {} pictures, {} files, {} stored, {} failed, {:.1} s",
            src.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
            s.sections,
            s.pages,
            s.pictures,
            s.files,
            attachments,
            written.failed_attachments,
            started.elapsed().as_secs_f32()
        );
    }
}
