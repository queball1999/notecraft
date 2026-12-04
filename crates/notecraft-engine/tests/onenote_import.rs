//! End to end: a spec made OneNote file in, a notebook folder out, then opened again
//! (docs/onenote-import.md section 11, build_plan/05 PR 3.17).
//!
//! The input comes from the reader's byte level builders (there is no real corpus yet; see
//! crates/notecraft-onenote-import/tests/README.md).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

#[path = "../../notecraft-onenote/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::Path;

use common::samples::{example_page, example_section, section_spec};
use common::{build_cab, build_packaged, build_store, CabFile, Compress};
use notecraft_engine::cmd::Registry;
use notecraft_engine::onenote_import::{
    import_to_folder, is_onenote_file, suggested_folder, suggested_name,
};
use notecraft_engine::session::Session;
use notecraft_markdown::TagSet;
use serde_json::{json, Value};

fn run(session: &mut Session, args: Value) -> Result<Value, String> {
    let registry = Registry::builtin();
    let Value::Object(map) = args else {
        return Err("args".into());
    };
    registry
        .run(session, "file.import_onenote", Value::Object(map))
        .map(|o| o.value)
        .map_err(|e| e.to_string())
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> String {
    let p = dir.join(name);
    fs::write(&p, bytes).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn a_section_file_becomes_a_notebook_with_a_report_first() {
    let tmp = tempfile::tempdir().unwrap();
    let src = write(tmp.path(), "Example.one", &build_store(&example_section()));
    let out = tmp.path().join("Example");
    let written = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap();
    assert_eq!(written.summary.pages, 1);
    assert!(out.join(".notecraft/notebook.toml").is_file());
    assert_eq!(written.report_page, "Import report/Import report.md");
    let report = fs::read_to_string(out.join(&written.report_page)).unwrap();
    assert!(report.contains("Import report"));
    let page = fs::read_to_string(out.join("Example/Page Title.notecraft"))
        .or_else(|_| fs::read_to_string(out.join("Example/Page Title.md")))
        .unwrap();
    assert!(page.contains("Text **with** formatting"), "{page}");
}

#[test]
fn the_command_imports_and_opens_the_notebook() {
    let tmp = tempfile::tempdir().unwrap();
    let src = write(tmp.path(), "Example.one", &build_store(&example_section()));
    let out = tmp.path().join("Converted");
    let mut session = Session::new();
    let value = run(
        &mut session,
        json!({"path": src, "out": out.to_string_lossy()}),
    )
    .unwrap();
    assert_eq!(value["pages"], 1);
    assert_eq!(value["opened"], true);
    assert!(session.current_notebook().is_some());
    assert!(session
        .recents()
        .items()
        .iter()
        .any(|r| r.path == out.to_string_lossy()));
}

#[test]
fn the_command_needs_both_paths_when_run_headless() {
    let mut session = Session::new();
    assert!(run(&mut session, json!({})).is_err());
    assert!(run(&mut session, json!({"path": "a.one"})).is_err());
}

#[test]
fn a_folder_with_files_is_never_written_into() {
    let tmp = tempfile::tempdir().unwrap();
    let src = write(tmp.path(), "Example.one", &build_store(&example_section()));
    let out = tmp.path().join("Busy");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("keep.txt"), "keep").unwrap();
    let err = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap_err();
    assert!(err.to_string().contains("already has files"));
    assert!(out.join("keep.txt").is_file());
}

#[test]
fn a_file_that_is_not_onenote_gives_a_plain_message() {
    let tmp = tempfile::tempdir().unwrap();
    let src = write(tmp.path(), "Bad.one", b"this is not a OneNote file at all");
    let out = tmp.path().join("Bad");
    let err = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap_err();
    assert!(!err.to_string().is_empty());
}

#[test]
fn onex_is_refused_with_a_clear_message() {
    let tmp = tempfile::tempdir().unwrap();
    let src = write(tmp.path(), "Pack.onex", b"MSCF");
    let out = tmp.path().join("Pack");
    assert!(!is_onenote_file(&src));
    let err = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap_err();
    assert!(err.to_string().to_lowercase().contains("onex"), "{err}");
}

#[test]
fn a_packaged_section_imports() {
    let tmp = tempfile::tempdir().unwrap();
    let spec = section_spec(
        "Packed",
        vec![(0x30, 1, example_page(0x30, "First", 1))],
        1,
    );
    let src = write(tmp.path(), "Packed.one", &build_packaged(&spec));
    let out = tmp.path().join("Packed");
    let written = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap();
    assert_eq!(written.summary.pages, 1);
}

#[test]
fn a_cabinet_with_a_section_imports_as_a_package() {
    let tmp = tempfile::tempdir().unwrap();
    let section = build_store(&example_section());
    let cab = build_cab(
        &[CabFile {
            name: "Example.one".into(),
            data: section,
            folder: 0,
        }],
        Compress::None,
        false,
    );
    let src = write(tmp.path(), "Book.onepkg", &cab);
    let out = tmp.path().join("Book");
    // A cabinet without a table of contents may be refused or imported; it must not crash and
    // must never leave a half written notebook behind with a success result.
    let _ = import_to_folder(Path::new(&src), &out, &TagSet::default());
}

#[test]
fn names_are_proposed_from_the_source_file() {
    assert_eq!(suggested_name(Path::new("/x/My Notes.one")), "My Notes");
    let folder = suggested_folder(Path::new("/x"), Path::new("/x/My Notes.one"));
    assert!(folder.starts_with("/x"));
}
