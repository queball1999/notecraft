//! `import-onenote`: a spec made OneNote file in, a notebook folder out
//! (docs/onenote-import.md section 11; the real corpus goldens come later).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

#[path = "../../../crates/notecraft-onenote/tests/common/mod.rs"]
mod common;

use std::process::{Command, Output};

use common::build_store;
use common::samples::example_section;

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_section_file_becomes_a_notebook_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("Example.one");
    std::fs::write(&src, build_store(&example_section())).unwrap();
    let out = tmp.path().join("Converted");
    let run = cli(&[
        "--json",
        "import-onenote",
        src.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    let value: serde_json::Value = serde_json::from_str(text(&run.stdout).trim()).unwrap();
    assert_eq!(value["ok"], true);
    assert_eq!(value["pages"], 1);
    assert!(out.join(".notecraft/notebook.toml").is_file());
    assert!(out.join("Import report").is_dir());
    // The new folder is a notebook the CLI can read.
    let info = cli(&["--notebook", out.to_str().unwrap(), "info"]);
    assert!(info.status.success(), "{}", text(&info.stderr));
}

#[test]
fn missing_arguments_are_bad_arguments() {
    assert_eq!(cli(&["import-onenote"]).status.code(), Some(2));
    assert_eq!(cli(&["import-onenote", "a.one"]).status.code(), Some(2));
}

#[test]
fn a_busy_folder_is_refused_and_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("Example.one");
    std::fs::write(&src, build_store(&example_section())).unwrap();
    let out = tmp.path().join("Busy");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("keep.txt"), "keep").unwrap();
    let run = cli(&[
        "import-onenote",
        src.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(!run.status.success());
    assert!(out.join("keep.txt").is_file());
}

/// Hand check on 4abe5d7, check 3 (docs/onenote-write.md section 30): an import that leaves a
/// page out is not a success. The notebook is written, each unread page is named on stderr, and
/// the exit code is 7 (partial result).
#[test]
fn an_unread_page_is_named_on_stderr_and_exits_partial() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("Check.one");
    std::fs::write(
        &src,
        build_store(&common::samples::version_history_only_section(
            "Typed later",
        )),
    )
    .unwrap();
    let out = tmp.path().join("Converted");
    let run = cli(&[
        "import-onenote",
        src.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(run.status.code(), Some(7), "{}", text(&run.stderr));
    let stderr = text(&run.stderr);
    assert!(
        stderr.contains("warning: the page Check / Typed later"),
        "{stderr}"
    );
    assert!(out.join(".notecraft/notebook.toml").is_file());
    let json_out = tmp.path().join("Json");
    let run = cli(&[
        "--json",
        "import-onenote",
        src.to_str().unwrap(),
        "--out",
        json_out.to_str().unwrap(),
    ]);
    assert_eq!(run.status.code(), Some(7));
    let value: serde_json::Value = serde_json::from_str(text(&run.stdout).trim()).unwrap();
    assert_eq!(value["partial"], true);
    assert_eq!(value["unread"][0]["what"], "Check / Typed later");
    // A file with every page read still exits 0.
    let ok = tmp.path().join("Ok.one");
    std::fs::write(&ok, build_store(&example_section())).unwrap();
    let ok_out = tmp.path().join("OkOut");
    let run = cli(&[
        "import-onenote",
        ok.to_str().unwrap(),
        "--out",
        ok_out.to_str().unwrap(),
    ]);
    assert_eq!(run.status.code(), Some(0));
}
