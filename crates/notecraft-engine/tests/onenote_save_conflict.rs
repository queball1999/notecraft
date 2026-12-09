//! Saving in NoteCraft while OneNote has the section open (docs/onenote-write.md section 32,
//! the maintainer's hand check B on 4abe5d7). OneNote holds no handle on an open `.one`
//! file, so NoteCraft only learns of OneNote when OneNote rewrites the file. A second session
//! plays OneNote here: it saves the same section file.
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
    fs::write(dir.join("Work/Plan.md"), "# Plan\n\nFirst page text.\n").unwrap();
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
fn append(session: &mut Session, id: &str, text: &str) {
    let now = session.page_text(id).map(str::to_owned).unwrap();
    let at = now.find("```notecraft-canvas").unwrap_or(now.len());
    assert!(session.edit_page_text(id, at, 0, text, false));
}

fn page_ids(session: &Session) -> Vec<String> {
    session
        .current_section()
        .map(|s| s.pages.iter().map(|p| p.id.clone()).collect())
        .unwrap_or_default()
}

/// A notebook in OneNote format with two pages, open in `mine` with the first page shown.
fn onenote_notebook(nb: &Path) -> (Session, Vec<String>) {
    markdown_notebook(nb);
    let mut mine = open(nb);
    run(
        &mut mine,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true, "report_page": false }),
    )
    .unwrap();
    assert!(mine.current_is_onenote());
    let ids = page_ids(&mine);
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert!(mine.select_page_by_id(&ids[0]));
    mine.load_current_page();
    (mine, ids)
}

/// "OneNote" saves the section: `edits` are (page index, text) pairs.
fn outside_save(nb: &Path, edits: &[(usize, &str)]) {
    let mut other = open(nb);
    let ids = page_ids(&other);
    for (i, text) in edits {
        assert!(other.select_page_by_id(&ids[*i]));
        other.load_current_page();
        append(&mut other, &ids[*i], text);
        assert_eq!(other.save_page(&ids[*i]), SaveOutcome::Saved);
    }
}

/// The text of every page of the section as a fresh session reads it from the file.
fn texts_on_disk(nb: &Path) -> Vec<String> {
    let mut fresh = open(nb);
    let ids = page_ids(&fresh);
    ids.iter()
        .map(|id| {
            assert!(fresh.select_page_by_id(id));
            fresh.load_current_page();
            fresh.page_text(id).unwrap_or_default().to_owned()
        })
        .collect()
}

#[test]
fn keep_my_version_saves_the_page_and_keeps_onenotes_other_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    let (mut mine, ids) = onenote_notebook(&nb);
    append(&mut mine, &ids[0], "Mine.\n\n");

    // OneNote changes both pages and rewrites the section file.
    outside_save(
        &nb,
        &[(0, "Outside first.\n\n"), (1, "Outside second.\n\n")],
    );
    assert!(mine.note_onenote_file_change(&nb.join("Work.one")));
    assert!(mine.current_conflict().is_some());
    // The file was rewritten, not moved or deleted: no such line under the title.
    let notice = mine.current_page_notice().map(|n| n.text.clone());
    assert!(
        !notice
            .as_deref()
            .unwrap_or_default()
            .contains("moved or deleted"),
        "{notice:?}"
    );

    run(&mut mine, "file.keep_my_version", json!({})).unwrap();
    assert!(mine.current_conflict().is_none());
    let out = run(&mut mine, "file.sync_onenote", json!({})).unwrap();
    assert_eq!(out["saved"], json!(1), "{out}");
    assert_eq!(out["not_written"], json!(0), "{out}");
    // No loop: the conflict does not come back, and nothing is left unsaved.
    assert!(mine.current_conflict().is_none());
    assert!(!mine.has_unsaved_changes());
    let again = run(&mut mine, "file.sync_onenote", json!({})).unwrap();
    assert_eq!(again["not_written"], json!(0), "{again}");

    let disk = texts_on_disk(&nb);
    assert!(disk[0].contains("Mine."), "{disk:?}");
    assert!(!disk[0].contains("Outside first."), "{disk:?}");
    // The other page keeps what OneNote wrote.
    assert!(disk[1].contains("Outside second."), "{disk:?}");
}

#[test]
fn a_save_after_onenote_changed_only_other_pages_merges_without_asking() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    let (mut mine, ids) = onenote_notebook(&nb);
    append(&mut mine, &ids[0], "Mine.\n\n");
    outside_save(&nb, &[(1, "Outside second.\n\n")]);

    // No watcher event (the command line has none): the save finds the change itself.
    let out = run(&mut mine, "file.sync_onenote", json!({})).unwrap();
    assert_eq!(out["saved"], json!(1), "{out}");
    assert!(mine.current_conflict().is_none());
    let disk = texts_on_disk(&nb);
    assert!(disk[0].contains("Mine."), "{disk:?}");
    assert!(disk[1].contains("Outside second."), "{disk:?}");
}

#[test]
fn sync_says_why_a_page_was_not_written() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    let (mut mine, ids) = onenote_notebook(&nb);
    append(&mut mine, &ids[0], "Mine.\n\n");
    outside_save(&nb, &[(0, "Outside first.\n\n")]);
    let before = fs::read(nb.join("Work.one")).unwrap();

    let out = run(&mut mine, "file.sync_onenote", json!({})).unwrap();
    assert_eq!(out["saved"], json!(0), "{out}");
    assert_eq!(out["waiting_for_answer"], json!(1), "{out}");
    assert_eq!(out["not_written"], json!(1), "{out}");
    assert_eq!(out["waiting"][0]["page"], json!(ids[0]), "{out}");
    let reason = out["waiting"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("OneNote"), "{reason}");
    assert!(reason.contains("file.keep_my_version"), "{reason}");
    assert!(
        out["message"]
            .as_str()
            .unwrap()
            .starts_with("1 page was not written"),
        "{out}"
    );
    assert_eq!(fs::read(nb.join("Work.one")).unwrap(), before);
}

#[test]
fn an_unreadable_section_file_is_a_failed_save_with_the_reason_not_a_deleted_page() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    let (mut mine, ids) = onenote_notebook(&nb);
    append(&mut mine, &ids[0], "Mine.\n\n");
    // OneNote is part way through writing the file.
    fs::write(nb.join("Work.one"), b"not a section file yet").unwrap();
    assert!(mine.note_onenote_file_change(&nb.join("Work.one")));
    assert!(mine.current_page_notice().is_none());
    assert!(mine.current_conflict().is_none());

    let out = run(&mut mine, "file.sync_onenote", json!({})).unwrap();
    assert_eq!(out["saved"], json!(0), "{out}");
    let failed = out["failed"][0].as_str().unwrap();
    assert!(failed.contains("cannot be read"), "{out}");
    assert!(failed.contains("try again"), "{out}");
    assert!(mine.has_unsaved_changes());
}

#[test]
fn a_deleted_section_file_says_moved_or_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    let (mut mine, ids) = onenote_notebook(&nb);
    append(&mut mine, &ids[0], "Mine.\n\n");
    fs::rename(nb.join("Work.one"), tmp.path().join("Work.one")).unwrap();
    assert!(mine.note_onenote_file_change(&nb.join("Work.one")));
    let notice = mine.current_page_notice().map(|n| n.text.clone()).unwrap();
    assert!(notice.contains("moved or deleted"), "{notice}");
    assert!(notice.contains("section file"), "{notice}");
    let out = run(&mut mine, "file.sync_onenote", json!({})).unwrap();
    assert_eq!(out["not_written"], json!(1), "{out}");
    let reason = out["waiting"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("moved or deleted"), "{reason}");
}

#[test]
fn a_page_deleted_in_onenote_says_so_and_keep_my_version_writes_it_back() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    let (mut mine, ids) = onenote_notebook(&nb);
    append(&mut mine, &ids[0], "Mine.\n\n");
    // OneNote deletes the first page.
    let mut other = open(&nb);
    let other_ids = page_ids(&other);
    assert!(other.select_page_by_id(&other_ids[0]));
    run(&mut other, "page.delete", json!({})).unwrap();
    assert_eq!(page_ids(&other).len(), 1);
    assert!(mine.note_onenote_file_change(&nb.join("Work.one")));
    let notice = mine.current_page_notice().map(|n| n.text.clone()).unwrap();
    assert!(notice.contains("no longer in its section file"), "{notice}");
    assert!(!notice.contains("moved or deleted outside"), "{notice}");
    run(&mut mine, "file.keep_my_version", json!({})).unwrap();
    let out = run(&mut mine, "file.sync_onenote", json!({})).unwrap();
    assert_eq!(out["saved"], json!(1), "{out}");
    let disk = texts_on_disk(&nb);
    assert!(disk.iter().any(|t| t.contains("Mine.")), "{disk:?}");
}

/// The side observation of the hand check: `text.set_caret { at }` counts bytes of the page
/// source (front matter and container markers included, docs/control-protocol.md), and a
/// leading space typed into a paragraph survives the save to OneNote format and the read back.
#[test]
fn caret_offsets_are_bytes_of_the_page_source_and_a_leading_space_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    fs::create_dir_all(nb.join("Work")).unwrap();
    fs::write(
        nb.join("Work/Shopping.md"),
        "# Shopping\n\nGroceries for the week\n",
    )
    .unwrap();
    let mut s = open(&nb);
    run(
        &mut s,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true, "report_page": false }),
    )
    .unwrap();
    s.load_current_page();
    let id = s.selection().page.clone().unwrap();
    let line = "Groceries for the week";
    let end = s.page_text(&id).unwrap().find(line).unwrap() + line.len();
    run(&mut s, "text.set_caret", json!({ "at": end })).unwrap();
    run(&mut s, "text.insert", json!({ "text": " EDIT-B" })).unwrap();
    assert!(s
        .page_text(&id)
        .unwrap()
        .contains("Groceries for the week EDIT-B\n"));
    // A paragraph that starts with a typed space keeps it.
    let start = s.page_text(&id).unwrap().find(line).unwrap();
    run(&mut s, "text.set_caret", json!({ "at": start })).unwrap();
    run(&mut s, "text.insert", json!({ "text": " " })).unwrap();
    let out = run(&mut s, "file.sync_onenote", json!({})).unwrap();
    assert_eq!(out["saved"], json!(1), "{out}");
    let disk = texts_on_disk(&nb);
    assert!(
        disk[0].contains("\n Groceries for the week EDIT-B\n"),
        "{disk:?}"
    );
}
