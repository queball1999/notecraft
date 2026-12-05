//! `export --format onenote-*`, `export-onenote`, and `convert` (docs/onenote-write.md section 5).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::Path;
use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn notebook(dir: &Path) {
    std::fs::create_dir_all(dir.join("Work")).unwrap();
    std::fs::write(
        dir.join("Work/Plan.md"),
        "# Plan\n\nFirst page with a [link](https://example.com).\n",
    )
    .unwrap();
}

#[test]
fn a_notebook_exports_as_a_package_a_section_and_a_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    notebook(&nb);
    let nb_arg = nb.to_str().unwrap();
    let pkg = tmp.path().join("out.onepkg");
    let run = cli(&[
        "--json",
        "export",
        nb_arg,
        "--format",
        "onenote-package",
        "--out",
        pkg.to_str().unwrap(),
    ]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    let value: serde_json::Value = serde_json::from_str(text(&run.stdout).trim()).unwrap();
    assert_eq!(value["ok"], true);
    assert_eq!(value["format"], "onenote-package");
    assert!(pkg.is_file());

    let one = tmp.path().join("Work.one");
    let run = cli(&[
        "export",
        nb_arg,
        "--format",
        "onenote-section",
        "--section",
        "Work",
        "--out",
        one.to_str().unwrap(),
    ]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(one.is_file());

    // The alias writes a package by default.
    let alias = tmp.path().join("alias.onepkg");
    let run = cli(&["export-onenote", nb_arg, "--out", alias.to_str().unwrap()]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(alias.is_file());

    let folder = tmp.path().join("folder");
    let run = cli(&[
        "export",
        nb_arg,
        "--format",
        "onenote-notebook",
        "--out",
        folder.to_str().unwrap(),
    ]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(folder.join("Work.one").is_file());
}

#[test]
fn a_section_option_with_a_package_is_a_bad_argument() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    notebook(&nb);
    let run = cli(&[
        "export",
        nb.to_str().unwrap(),
        "--format",
        "onenote-package",
        "--section",
        "Work",
    ]);
    assert_eq!(run.status.code(), Some(2));
}

#[test]
fn convert_needs_yes_then_switches_both_ways() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    notebook(&nb);
    let nb_arg = nb.to_str().unwrap();

    let plan = cli(&["convert", nb_arg, "--to", "onenote"]);
    assert_eq!(plan.status.code(), Some(3), "{}", text(&plan.stderr));
    assert!(nb.join("Work/Plan.md").is_file(), "nothing may change");

    let run = cli(&["--json", "convert", nb_arg, "--to", "onenote", "--yes"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(nb.join("Work.one").is_file());
    assert!(!nb.join("Work/Plan.md").exists());

    let info = cli(&["--json", "--notebook", nb_arg, "info"]);
    assert!(info.status.success(), "{}", text(&info.stderr));
    let value: serde_json::Value = serde_json::from_str(text(&info.stdout).trim()).unwrap();
    assert_eq!(value["storage"], "onenote");
    // The page of the notebook and the "Conversion report" page the switch added.
    assert_eq!(value["pages"], 2);

    // Other commands refuse a OneNote-format notebook with a pointer to convert.
    let refused = cli(&["--notebook", nb_arg, "check"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(text(&refused.stderr).contains("convert"));

    let back = cli(&[
        "convert",
        nb_arg,
        "--to",
        "markdown",
        "--yes",
        "--no-backup",
    ]);
    assert!(back.status.success(), "{}", text(&back.stderr));
    let info = cli(&["--json", "--notebook", nb_arg, "info"]);
    let value: serde_json::Value = serde_json::from_str(text(&info.stdout).trim()).unwrap();
    assert_eq!(value["storage"], "markdown");
}
