//! End to end: a Markdown notebook exported as OneNote files, switched to OneNote format,
//! edited in place, switched back, and the failure cases (docs/onenote-write.md sections 3 to 5,
//! build_plan/05 PR 3.20).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::{SaveOutcome, Session};
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .map_err(|e| e.to_string())
}

fn markdown_notebook(dir: &Path) {
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::write(
        dir.join("Work/Plan.md"),
        "# Plan\n\nFirst page text with **bold** and a [link](https://example.com).\n",
    )
    .unwrap();
    fs::write(dir.join("Work/Notes.md"), "# Notes\n\nSecond page.\n").unwrap();
}

fn open(dir: &Path) -> Session {
    let mut session = Session::new();
    run(
        &mut session,
        "file.open_notebook",
        json!({ "path": dir.to_string_lossy() }),
    )
    .unwrap();
    session
}

/// Add `text` to the end of the page text, before the canvas block.
fn append(session: &mut Session, id: &str, text: &str) -> bool {
    let Some(now) = session.page_text(id).map(str::to_owned) else {
        return false;
    };
    let at = now.find("```notecraft-canvas").unwrap_or(now.len());
    session.edit_page_text(id, at, 0, text, false)
}

fn page_ids(session: &Session) -> Vec<String> {
    session
        .current_section()
        .map(|s| s.pages.iter().map(|p| p.id.clone()).collect())
        .unwrap_or_default()
}

fn convert_to_onenote(session: &mut Session) -> Value {
    let plan = run(session, "notebook.convert", json!({ "to": "onenote" })).unwrap();
    assert_eq!(plan["converted"], json!(false));
    assert_eq!(plan["needs_confirmation"], json!(true));
    run(
        session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap()
}

#[test]
fn the_export_commands_write_a_section_a_package_and_a_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let mut session = open(&nb);
    let one = tmp.path().join("Work.one");
    let out = run(
        &mut session,
        "file.export_onenote_section",
        json!({ "path": one.to_string_lossy() }),
    )
    .unwrap();
    assert_eq!(out["pages"], json!(2));
    assert!(fs::metadata(&one).unwrap().len() > 0);
    let pkg = tmp.path().join("nb.onepkg");
    let out = run(
        &mut session,
        "file.export_onenote_package",
        json!({ "path": pkg.to_string_lossy() }),
    )
    .unwrap();
    assert_eq!(out["scope"], json!("notebook"));
    assert!(pkg.is_file());
    let folder = tmp.path().join("nb-onenote");
    run(
        &mut session,
        "file.export_onenote_notebook",
        json!({ "path": folder.to_string_lossy() }),
    )
    .unwrap();
    assert!(folder.join("Work.one").is_file());
    // A second export into the same folder is refused.
    assert!(run(
        &mut session,
        "file.export_onenote_notebook",
        json!({ "path": folder.to_string_lossy() }),
    )
    .is_err());
}

#[test]
fn a_notebook_switches_to_onenote_format_is_edited_in_place_and_switches_back() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let mut session = open(&nb);
    let done = convert_to_onenote(&mut session);
    assert_eq!(done["converted"], json!(true));
    assert!(Path::new(done["backup"].as_str().unwrap()).is_file());
    assert!(nb.join("Work.one").is_file());
    assert!(!nb.join("Work/Plan.md").exists());
    let format = run(&mut session, "notebook.format", Value::Null).unwrap();
    assert_eq!(format["format"], json!("onenote"));
    let ids = page_ids(&session);
    assert_eq!(ids.len(), 2, "{ids:?}");
    let first = ids[0].clone();
    session.load_current_page();
    let text = session.page_text(&first).unwrap().to_owned();
    assert!(
        text.contains("Second page") || text.contains("First page text"),
        "{text}"
    );

    // Edit and save: the section file is written, and a new session reads the edit.
    assert!(append(&mut session, &first, "Added line.\n\n"));
    assert_eq!(session.save_page(&first), SaveOutcome::Saved);
    let again = open(&nb);
    let ids = page_ids(&again);
    let mut again = again;
    for id in &ids {
        again.select_page_by_id(id);
        again.load_current_page();
    }
    let joined: String = ids
        .iter()
        .filter_map(|id| again.page_text(id))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("Added line."), "{joined}");
    assert!(joined.contains("Second page."), "{joined}");

    // And back to Markdown.
    let back = run(
        &mut session,
        "notebook.convert",
        json!({ "to": "markdown", "yes": true }),
    )
    .unwrap();
    assert_eq!(back["converted"], json!(true));
    let format = run(&mut session, "notebook.format", Value::Null).unwrap();
    assert_eq!(format["format"], json!("markdown"));
    let all: String = fs::read_dir(nb.join("Work"))
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .collect();
    assert!(all.contains("Added line."), "{all}");
    assert!(all.contains("Second page."), "{all}");
}

#[test]
fn a_section_changed_by_another_program_is_a_conflict_and_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let mut mine = open(&nb);
    convert_to_onenote(&mut mine);
    let ids = page_ids(&mine);
    let first = ids[0].clone();
    mine.load_current_page();

    // Another session saves the same page of the same section first. (A change to another
    // page only is merged without asking: docs/onenote-write.md section 32.)
    let mut other = open(&nb);
    assert!(other.select_page_by_id(&first));
    other.load_current_page();
    assert!(append(&mut other, &first, "Outside edit.\n\n"));
    assert_eq!(other.save_page(&first), SaveOutcome::Saved);
    let on_disk = fs::read(nb.join("Work.one")).unwrap();

    assert!(append(&mut mine, &first, "Mine.\n\n"));
    assert_eq!(mine.save_page(&first), SaveOutcome::Conflict);
    assert_eq!(fs::read(nb.join("Work.one")).unwrap(), on_disk);
}

#[test]
fn drawing_works_in_onenote_format() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let mut session = open(&nb);
    convert_to_onenote(&mut session);
    run(
        &mut session,
        "ink.add_stroke",
        json!({ "points": [[0.0, 0.0], [10.0, 10.0]] }),
    )
    .unwrap();
    run(&mut session, "draw.pen", Value::Null).unwrap();
}

#[test]
fn save_as_copies_a_notebook_in_each_format() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let mut session = open(&nb);
    let copy = tmp.path().join("copy");
    run(
        &mut session,
        "file.save_as",
        json!({ "path": copy.to_string_lossy(), "format": "markdown" }),
    )
    .unwrap();
    assert!(copy.join("Work/Plan.md").is_file());
    let pkg = tmp.path().join("copy.onepkg");
    run(
        &mut session,
        "file.save_as",
        json!({ "path": pkg.to_string_lossy(), "format": "onenote-package" }),
    )
    .unwrap();
    assert!(pkg.is_file());
    assert!(run(
        &mut session,
        "file.save_as",
        json!({ "path": copy.to_string_lossy(), "format": "nonsense" }),
    )
    .is_err());
}

#[test]
fn unsaved_text_from_a_crash_is_offered_for_a_onenote_page() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let mut session = open(&nb);
    convert_to_onenote(&mut session);
    let first = page_ids(&session)[0].clone();
    session.load_current_page();
    let path = session.page_file_path(&first).unwrap();
    let stale = session.offer_recovery(vec![notecraft_storage::RecoveryEntry {
        path: path.clone(),
        text: "# Plan\n\nText that was never saved.\n".to_owned(),
    }]);
    assert!(stale.is_empty());
    assert_eq!(session.pending_recovery().len(), 1);
    assert_eq!(session.restore_recovery(), 1);
    assert!(session.is_page_dirty(&first));
    assert_eq!(session.save_page(&first), SaveOutcome::Saved);
}

fn section_names(session: &Session) -> Vec<String> {
    session
        .current_notebook()
        .map(|nb| nb.all_sections().iter().map(|s| s.name.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn a_conversion_adds_a_conversion_report_page_both_ways() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let mut session = open(&nb);
    let done = convert_to_onenote(&mut session);
    assert_eq!(done["report_page"], json!(true));
    let names = section_names(&session);
    assert!(names.contains(&"Conversion report".to_owned()), "{names:?}");
    // The report page is in the OneNote file and says where the backup is.
    let report = session
        .current_notebook()
        .unwrap()
        .all_sections()
        .into_iter()
        .find(|s| s.name == "Conversion report")
        .unwrap()
        .pages[0]
        .id
        .clone();
    session.select_page_by_id(&report);
    session.load_current_page();
    let text = session.page_text(&report).unwrap().to_owned();
    assert!(text.contains("Conversion report"), "{text}");
    assert!(text.contains("OneNote format"), "{text}");

    // And back (hand check A.6): the "Conversion report" section of the first conversion is
    // reused, not duplicated, and it is a full section folder with its `.section.toml`.
    let count = section_names(&session).len();
    let back = run(
        &mut session,
        "notebook.convert",
        json!({ "to": "markdown", "yes": true }),
    )
    .unwrap();
    assert_eq!(back["converted"], json!(true));
    assert!(!nb.join("Conversion report 2").exists());
    assert!(nb.join("Conversion report/.section.toml").is_file());
    assert_eq!(section_names(&session).len(), count);
    let reports: Vec<_> = fs::read_dir(nb.join("Conversion report"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .collect();
    assert_eq!(reports.len(), 1, "one report page");
    let page = fs::read_to_string(reports[0].path()).unwrap();
    assert!(page.contains("a Markdown folder"), "{page}");
    assert!(
        page.contains(".notecraft/history/convert/onenote-"),
        "{page}"
    );

    // Converting once more keeps one report section in OneNote format too.
    let mut third = open(&nb);
    run(
        &mut third,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    let names = section_names(&third);
    assert_eq!(names.len(), count, "{names:?}");
    let report = third
        .current_notebook()
        .unwrap()
        .all_sections()
        .into_iter()
        .find(|s| s.name == "Conversion report")
        .unwrap()
        .pages
        .clone();
    assert_eq!(report.len(), 1);
    run(
        &mut third,
        "notebook.convert",
        json!({ "to": "markdown", "yes": true }),
    )
    .unwrap();
    drop(third);

    // The page can be left out.
    let mut again = open(&nb);
    let before = section_names(&again);
    run(
        &mut again,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true, "report_page": false }),
    )
    .unwrap();
    assert_eq!(section_names(&again).len(), before.len());
}

#[test]
fn a_notebook_left_mid_conversion_is_repaired_when_it_is_opened() {
    use notecraft_engine::convert_files::{recover, run as swap_run, CrashAt, Swap, SwapError};
    use notecraft_storage::StorageKind;
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let swap = Swap {
        root: &nb,
        from: StorageKind::Markdown,
        to: StorageKind::OneNote,
        tag: "1",
        backup: None,
    };
    let stage = |dir: &Path| fs::write(dir.join("Work.one"), b"x").map_err(|e| e.to_string());
    let crashed = swap_run(&swap, stage, Some(CrashAt::MidIn(0)));
    assert_eq!(crashed, Err(SwapError::Crashed(CrashAt::MidIn(0))));
    assert!(!nb.join("Work").exists());
    // Opening the folder repairs it first and says so.
    let mut session = Session::new();
    let opened = run(
        &mut session,
        "file.open_notebook",
        json!({ "path": nb.to_string_lossy() }),
    )
    .unwrap();
    let warnings = opened["warnings"].to_string();
    assert!(warnings.contains("interrupted"), "{opened}");
    assert!(nb.join("Work/Plan.md").is_file());
    assert!(!nb.join("Work.one").exists());
    assert_eq!(recover(&nb), None);
    assert!(!section_names(&session).is_empty());
}

#[test]
fn notebook_properties_reports_name_color_folder_and_format() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    markdown_notebook(&nb);
    let mut session = open(&nb);
    let props = run(&mut session, "file.notebook_properties", json!({})).unwrap();
    assert_eq!(props["storage"], json!("markdown"));
    assert_eq!(props["folder_exists"], json!(true));
    assert_eq!(props["sections"], json!(1));
    assert_eq!(props["pages"], json!(2));
    assert!(props["path"].as_str().unwrap().ends_with("nb"));
    assert!(props["color"].as_str().unwrap().starts_with('#'));
    assert!(run(
        &mut session,
        "file.notebook_properties",
        json!({ "id": "nope" })
    )
    .is_err());
    convert_to_onenote(&mut session);
    let props = run(&mut session, "file.notebook_properties", json!({})).unwrap();
    assert_eq!(props["storage"], json!("onenote"));
}
