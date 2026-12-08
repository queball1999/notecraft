//! `export --format markdown` for a page, a section, and a notebook, from a Markdown notebook
//! and from one stored in OneNote format (docs/cli.md, docs/onenote-write.md section 26).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::Path;
use std::process::{Command, Output};

fn cli_in(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_notecraft-cli"))
        .env("NOTECRAFT_DATA_DIR", data)
        .env("NOTECRAFT_NO_PREFS", "1")
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A Markdown notebook: two sections, one page with an attachment.
fn notebook(dir: &Path) {
    std::fs::create_dir_all(dir.join("Work/attachments")).unwrap();
    std::fs::create_dir_all(dir.join("Home")).unwrap();
    std::fs::write(
        dir.join("Work/Plan.md"),
        "# Plan\n\nFirst page with **bold** and a [link](https://example.com).\n\n[budget.pdf](attachments/ab12cd-budget.pdf)\n",
    )
    .unwrap();
    std::fs::write(dir.join("Work/Notes.md"), "# Notes\n\nSecond page.\n").unwrap();
    std::fs::write(dir.join("Home/List.md"), "# List\n\nMilk.\n").unwrap();
    std::fs::write(
        dir.join("Work/attachments/ab12cd-budget.pdf"),
        b"%PDF-1.4 bytes",
    )
    .unwrap();
}

fn json_of(run: &Output) -> serde_json::Value {
    assert!(run.status.success(), "{}", text(&run.stderr));
    serde_json::from_str(text(&run.stdout).trim()).unwrap()
}

/// The whole matrix on the notebook at `nb`: a notebook, a section, and two pages.
fn exports_all_three(data: &Path, nb: &Path, out: &Path, source: &str) {
    let nb_arg = nb.to_str().unwrap();
    // The notebook.
    let all = out.join("all");
    let value = json_of(&cli_in(
        data,
        &[
            "--json",
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--out",
            all.to_str().unwrap(),
        ],
    ));
    assert_eq!(value["ok"], true);
    assert_eq!(value["format"], "markdown");
    assert_eq!(value["files"][0]["scope"], "notebook");
    assert_eq!(value["files"][0]["source"], source);
    assert!(all.join(".notecraft/notebook.toml").is_file());
    assert!(!all.join("notecraft.toml").exists());
    let plan = std::fs::read_dir(all.join("Work"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.starts_with("Plan"))
        .unwrap();
    let plan_text = std::fs::read_to_string(all.join("Work").join(&plan)).unwrap();
    assert!(plan_text.contains("**bold**"), "{plan_text}");
    assert!(plan_text.contains("[link](https://example.com)"));
    assert_eq!(
        std::fs::read_dir(all.join("Work/attachments"))
            .unwrap()
            .count(),
        1
    );

    // A section.
    let section = out.join("work");
    let run = cli_in(
        data,
        &[
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--section",
            "Work",
            "--out",
            section.to_str().unwrap(),
        ],
    );
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(text(&run.stdout).starts_with("Wrote "));
    assert!(section.join("attachments").is_dir());
    assert!(std::fs::read_dir(&section)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("Notes")));

    // A page with an attachment is a folder; a page without one is a file.
    let page = out.join("Plan.md");
    let value = json_of(&cli_in(
        data,
        &[
            "--json",
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--page",
            "Plan",
            "--out",
            page.to_str().unwrap(),
        ],
    ));
    assert_eq!(value["files"][0]["scope"], "page");
    assert_eq!(value["files"][0]["folder"], true);
    assert!(out.join("Plan/attachments").is_dir());
    let one = out.join("List.md");
    let run = cli_in(
        data,
        &[
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--page",
            "List",
            "--out",
            one.to_str().unwrap(),
        ],
    );
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(std::fs::read_to_string(&one).unwrap().contains("Milk."));
}

#[test]
fn a_markdown_notebook_exports_a_notebook_a_section_and_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let nb = tmp.path().join("nb");
    notebook(&nb);
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    exports_all_three(&data, &nb, &out, "markdown");
}

#[test]
fn a_notebook_stored_in_onenote_format_exports_the_same_things_with_a_report() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let nb = tmp.path().join("nb");
    notebook(&nb);
    let run = cli_in(
        &data,
        &[
            "convert",
            nb.to_str().unwrap(),
            "--to",
            "onenote",
            "--yes",
            "--no-report-page",
        ],
    );
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(nb.join("Work.one").is_file());
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    exports_all_three(&data, &nb, &out, "onenote");
    // The text output lists what Markdown has no form for.
    let again = tmp.path().join("again");
    let run = cli_in(
        &data,
        &[
            "export",
            nb.to_str().unwrap(),
            "--format",
            "markdown",
            "--out",
            again.to_str().unwrap(),
        ],
    );
    assert!(run.status.success(), "{}", text(&run.stderr));
    let shown = text(&run.stdout);
    assert!(shown.contains("Wrote "), "{shown}");
    assert!(shown.contains("not written to Markdown"), "{shown}");
    // The notebook itself is unchanged: still OneNote format.
    assert!(nb.join("Work.one").is_file());
    assert!(!nb.join("Work/Plan.md").exists());
}

#[test]
fn bad_combinations_are_exit_2_and_a_missing_section_or_page_is_exit_3() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let nb = tmp.path().join("nb");
    notebook(&nb);
    let nb_arg = nb.to_str().unwrap();
    for args in [
        vec!["export", nb_arg, "--format", "zip", "--page", "Plan"],
        vec![
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--page",
            "Plan",
            "--section",
            "Work",
        ],
    ] {
        let run = cli_in(&data, &args);
        assert_eq!(run.status.code(), Some(2), "{args:?}");
    }
    let out = tmp.path().join("x");
    for args in [
        vec![
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--section",
            "Nope",
            "--out",
            out.to_str().unwrap(),
        ],
        vec![
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--page",
            "Nope",
            "--out",
            out.to_str().unwrap(),
        ],
    ] {
        let run = cli_in(&data, &args);
        assert_eq!(run.status.code(), Some(3), "{args:?}");
    }
    assert!(!out.exists());
}

#[test]
fn report_writes_the_report_file_and_names_it_and_without_it_there_is_none() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let nb = tmp.path().join("nb");
    notebook(&nb);
    let nb_arg = nb.to_str().unwrap();
    // A Markdown page loses nothing: the file is still written, and says so.
    let page = tmp.path().join("Notes.md");
    let report = tmp.path().join("report.txt");
    let value = json_of(&cli_in(
        &data,
        &[
            "--json",
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--page",
            "Notes",
            "--out",
            page.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
        ],
    ));
    assert_eq!(
        value["files"][0]["report_path"],
        serde_json::json!(report.to_str().unwrap())
    );
    assert_eq!(
        std::fs::read_to_string(&report).unwrap(),
        "Nothing was left out.\n"
    );
    // Without --report: no file, and report_path is null.
    let other = tmp.path().join("Other.md");
    let value = json_of(&cli_in(
        &data,
        &[
            "--json",
            "export",
            nb_arg,
            "--format",
            "markdown",
            "--page",
            "Notes",
            "--out",
            other.to_str().unwrap(),
        ],
    ));
    assert!(value["files"][0]["report_path"].is_null());
    // The OneNote formats take it too; zip, html, and pdf do not.
    let one = tmp.path().join("Work.one");
    let one_report = tmp.path().join("one-report.txt");
    let value = json_of(&cli_in(
        &data,
        &[
            "--json",
            "export",
            nb_arg,
            "--format",
            "onenote-section",
            "--section",
            "Work",
            "--out",
            one.to_str().unwrap(),
            "--report",
            one_report.to_str().unwrap(),
        ],
    ));
    assert_eq!(
        value["files"][0]["report_path"],
        serde_json::json!(one_report.to_str().unwrap())
    );
    assert!(one_report.is_file());
    let run = cli_in(
        &data,
        &["export", nb_arg, "--format", "zip", "--report", "r.txt"],
    );
    assert_eq!(run.status.code(), Some(2));
}
