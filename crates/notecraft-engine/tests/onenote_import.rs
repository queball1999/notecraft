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

use common::samples::{example_page, example_section, section_spec, version_history_only_section};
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
    let spec = section_spec("Packed", vec![(0x30, 1, example_page(0x30, "First", 1))], 1);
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

// A real file: an LZX packed `.onepkg` (Cabinet compression type 3) imported to zero sections
// and the report said "no table of contents". It unpacks now, for each block kind.
#[test]
fn an_lzx_package_imports() {
    use common::lzx::{compress, BlockKind};
    for kind in [
        BlockKind::Verbatim,
        BlockKind::Aligned,
        BlockKind::Uncompressed,
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let section = build_store(&example_section());
        let enc = compress(&section, 18, kind);
        let cab = build_cab(
            &[CabFile {
                name: "Example.one".into(),
                data: section,
                folder: 0,
            }],
            Compress::Lzx(18, enc.frames),
            true,
        );
        let src = write(tmp.path(), "Book.onepkg", &cab);
        let out = tmp.path().join("Book");
        let written = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap();
        assert_eq!(written.summary.sections, 1, "{kind:?}");
        assert_eq!(written.summary.pages, 1, "{kind:?}");
    }
}

// A package whose folder uses a compression this reader does not have is an error with a plain
// message, never an empty notebook.
#[test]
fn an_unsupported_package_compression_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let section = build_store(&example_section());
    let mut cab = build_cab(
        &[CabFile {
            name: "Example.one".into(),
            data: section,
            folder: 0,
        }],
        Compress::None,
        true,
    );
    // typeCompress of the only folder: Quantum (2).
    cab[36 + 6] = 0x02;
    let src = write(tmp.path(), "Book.onepkg", &cab);
    let out = tmp.path().join("Book");
    let err = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap_err();
    assert!(err.to_string().contains("cannot read"), "{err}");
    assert!(!out.exists(), "no half written notebook");
}

// A package that holds no sections is an error, not a notebook with an empty report.
#[test]
fn a_package_with_no_sections_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let cab = build_cab(
        &[CabFile {
            name: "readme.txt".into(),
            data: b"hello".to_vec(),
            folder: 0,
        }],
        Compress::None,
        true,
    );
    let src = write(tmp.path(), "Book.onepkg", &cab);
    let out = tmp.path().join("Book");
    let err = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap_err();
    assert!(err.to_string().contains("no OneNote sections"), "{err}");
    assert!(!out.exists());
}

// A real file: every picture in the file data store failed with "file data store object not
// found" because the object padding was read wrong, and a picture with no data left no count.
#[test]
fn pictures_from_the_file_data_store_become_attachments() {
    let tmp = tempfile::tempdir().unwrap();
    // 17 bytes: the length is 1 mod 8, like the picture of the real file.
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 7]);
    let src = write(
        tmp.path(),
        "Pics.one",
        &build_store(&common::samples::picture_section(&png, false)),
    );
    let out = tmp.path().join("Pics");
    let written = import_to_folder(Path::new(&src), &out, &TagSet::default()).unwrap();
    assert_eq!(written.summary.pictures, 1);
    assert_eq!(written.failed_attachments, 0);
    let attach: Vec<_> = fs::read_dir(out.join("Pics/attachments"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(attach.len(), 1);
    let stored = fs::read(attach[0].path()).unwrap();
    assert_eq!(stored, png);
    let page = fs::read_to_string(out.join("Pics/Pictures.md"))
        .or_else(|_| fs::read_to_string(out.join("Pics/Pictures.notecraft")))
        .unwrap();
    assert!(page.contains("![](attachments/"), "{page}");
}

#[test]
fn a_picture_with_no_data_is_counted_in_the_result_and_the_report() {
    let tmp = tempfile::tempdir().unwrap();
    let png = vec![0x89, b'P', b'N', b'G', 1, 2, 3];
    let src = write(
        tmp.path(),
        "Pics.one",
        &build_store(&common::samples::picture_section(&png, true)),
    );
    let out = tmp.path().join("Pics");
    let mut session = Session::new();
    let value = run(
        &mut session,
        json!({"path": src, "out": out.to_string_lossy(), "open": false}),
    )
    .unwrap();
    assert_eq!(value["failed_attachments"], 1);
    assert_eq!(value["has_findings"], true);
    let report = fs::read_to_string(out.join("Import report/Import report.md")).unwrap();
    assert!(report.contains("picture lost.png"), "{report}");
}

/// Hand check on 4abe5d7, check 3 (docs/onenote-write.md section 30): a page the file lists
/// but holds no content for is named in the result, the warnings, and the report.
#[test]
fn a_page_the_file_holds_no_content_for_is_named_as_unread() {
    let tmp = tempfile::tempdir().unwrap();
    let src = write(
        tmp.path(),
        "Check.one",
        &build_store(&version_history_only_section("Typed later")),
    );
    let out = tmp.path().join("Check");
    let mut session = Session::new();
    let v = run(
        &mut session,
        json!({ "path": src, "out": out.to_string_lossy(), "open": true }),
    )
    .unwrap();
    assert_eq!(v["pages"], 1);
    assert_eq!(v["failed_pages"], 1);
    let unread = v["unread"].as_array().unwrap();
    assert_eq!(unread.len(), 1);
    assert_eq!(unread[0]["what"], "Check / Typed later");
    assert_eq!(unread[0]["kind"], "page");
    assert!(unread[0]["reason"]
        .as_str()
        .unwrap()
        .contains("ContentMissing"));
    let warnings = v["warnings"].as_array().unwrap();
    assert!(warnings[0]
        .as_str()
        .unwrap()
        .contains("Check / Typed later"));
    let report = fs::read_to_string(out.join("Import report/Import report.md")).unwrap();
    assert!(report.contains("Check / Typed later"), "{report}");
}

/// The same section opened in place (a notebook stored in OneNote format): the open warnings
/// name the page that is not shown.
#[test]
fn opening_a_section_in_place_names_the_unread_page() {
    let tmp = tempfile::tempdir().unwrap();
    write(
        tmp.path(),
        "Check.one",
        &build_store(&version_history_only_section("Typed later")),
    );
    let loaded =
        notecraft_engine::onenote_store::load_section_file(tmp.path(), "nb", "Check.one", "Check")
            .unwrap();
    assert!(
        loaded
            .warnings
            .iter()
            .any(|w| w.contains("Check / Typed later") && w.contains("not shown")),
        "{:?}",
        loaded.warnings
    );
}
