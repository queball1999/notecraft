#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::cmd::Registry;
use crate::open::open_folder;
use crate::session::SaveOutcome;
use crate::stamp::{Clock, IdSource, Stamp};

/// 2026-11-07 09:00:00 UTC.
const T0: i64 = 1_794_042_000;
const MIN: i64 = 60;
const BASIC: &str = include_str!("../../../../testdata/notecraft/ink-basic.notecraft");

fn notebook(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// A session whose clock reads the returned counter, with the first page shown.
fn open(dir: &tempfile::TempDir) -> (Session, Arc<AtomicI64>) {
    let mut session = Session::new();
    let opened = open_folder(dir.path()).unwrap();
    let id = opened.notebook.id.clone();
    session.open_notebook(opened.notebook);
    session.set_notebook_root(&id, dir.path());
    session.load_current_page();
    let secs = Arc::new(AtomicI64::new(T0));
    let reading = Arc::clone(&secs);
    session.set_clock(Clock::new(move || {
        Stamp::from_unix(reading.load(Ordering::Relaxed))
    }));
    session.set_id_source(IdSource::new(|_| Some("pg_test".to_owned())));
    (session, secs)
}

fn current(session: &Session) -> String {
    session.selection().page.clone().unwrap()
}

fn append(session: &mut Session, text: &str) {
    let id = current(session);
    let at = session.page_text(&id).unwrap().len();
    assert!(session.edit_page_text(&id, at, 0, text, false));
}

fn save(session: &mut Session) -> SaveOutcome {
    let id = current(session);
    session.save_page(&id)
}

fn texts(session: &Session) -> Vec<String> {
    let id = current(session);
    let (root, key, _) = session.version_target(&id).unwrap();
    session
        .page_versions(&id)
        .iter()
        .map(|v| read_version(&root, &key, &v.file).unwrap())
        .collect()
}

fn run(session: &mut Session, id: &str, args: serde_json::Value) -> serde_json::Value {
    Registry::builtin().run(session, id, args).unwrap().value
}

#[test]
fn the_old_file_is_kept_before_the_first_overwrite_and_then_every_ten_minutes() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    let (mut s, secs) = open(&dir);
    assert!(s.page_versions(&current(&s)).is_empty());

    append(&mut s, "two\n");
    assert_eq!(save(&mut s), SaveOutcome::Saved);
    assert_eq!(texts(&s), ["one\n"]);

    // More saves inside ten minutes keep one copy.
    for n in 1..=3 {
        secs.store(T0 + n * 2 * MIN, Ordering::Relaxed);
        append(&mut s, "x");
        assert_eq!(save(&mut s), SaveOutcome::Saved);
    }
    assert_eq!(texts(&s), ["one\n"]);

    // At ten minutes the file as saved a moment ago is kept.
    secs.store(T0 + 10 * MIN, Ordering::Relaxed);
    append(&mut s, "y");
    assert_eq!(save(&mut s), SaveOutcome::Saved);
    assert_eq!(texts(&s), ["one\ntwo\nxxx", "one\n"]);
    // Newest first, with the time of the snapshot.
    let list = s.page_versions(&current(&s));
    assert_eq!(list[0].taken, T0 + 10 * MIN);
    assert_eq!(list[1].taken, T0);

    // Not again until ten minutes after that.
    secs.store(T0 + 19 * MIN, Ordering::Relaxed);
    append(&mut s, "z");
    save(&mut s);
    assert_eq!(s.page_versions(&current(&s)).len(), 2);
    secs.store(T0 + 20 * MIN, Ordering::Relaxed);
    append(&mut s, "w");
    save(&mut s);
    assert_eq!(s.page_versions(&current(&s)).len(), 3);
}

#[test]
fn the_newest_snapshot_on_disk_sets_the_clock_after_a_restart() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    let (mut s, _) = open(&dir);
    append(&mut s, "two\n");
    save(&mut s);
    // A new session (the app was restarted a few minutes later) does not add another copy.
    let (mut again, secs) = open(&dir);
    secs.store(T0 + 3 * MIN, Ordering::Relaxed);
    append(&mut again, "three\n");
    save(&mut again);
    assert_eq!(again.page_versions(&current(&again)).len(), 1);
    secs.store(T0 + 11 * MIN, Ordering::Relaxed);
    append(&mut again, "four\n");
    save(&mut again);
    assert_eq!(again.page_versions(&current(&again)).len(), 2);
}

#[test]
fn only_the_newest_fifty_are_kept_by_default_and_the_limit_can_change() {
    let dir = notebook(&[("Sec/A.md", "start\n")]);
    let (mut s, secs) = open(&dir);
    assert_eq!(s.versions_keep(), 50);
    for n in 0..55 {
        secs.store(T0 + n * 11 * MIN, Ordering::Relaxed);
        append(&mut s, "x");
        save(&mut s);
    }
    let list = s.page_versions(&current(&s));
    assert_eq!(list.len(), 50);
    assert_eq!(list[0].taken, T0 + 54 * 11 * MIN);
    assert_eq!(list[49].taken, T0 + 5 * 11 * MIN);

    s.set_versions_keep(3);
    secs.store(T0 + 100 * 11 * MIN, Ordering::Relaxed);
    append(&mut s, "x");
    save(&mut s);
    assert_eq!(s.page_versions(&current(&s)).len(), 3);
    s.set_versions_keep(0);
    assert_eq!(s.versions_keep(), 1);
}

#[test]
fn a_failure_to_keep_a_version_never_blocks_the_save() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    // A file where the history folder should be.
    std::fs::create_dir_all(dir.path().join(".notecraft")).unwrap();
    std::fs::write(dir.path().join(".notecraft/history"), "in the way").unwrap();
    let (mut s, _) = open(&dir);
    append(&mut s, "two\n");
    assert_eq!(save(&mut s), SaveOutcome::Saved);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Sec/A.md")).unwrap(),
        "one\ntwo\n"
    );
    assert!(s.page_versions(&current(&s)).is_empty());
}

#[test]
fn nothing_is_kept_without_a_clock_or_for_a_loose_page_or_an_unchanged_save() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    let (mut s, _) = open(&dir);
    s.set_clock(Clock::new(|| None));
    append(&mut s, "two\n");
    save(&mut s);
    assert!(s.page_versions(&current(&s)).is_empty());

    // A save that changes nothing is not a snapshot either.
    let (mut s, _) = open(&dir);
    let id = current(&s);
    s.mark_page_dirty(&id);
    assert_eq!(s.save_page(&id), SaveOutcome::Unchanged);
    assert!(s.page_versions(&id).is_empty());

    // A page opened on its own has no notebook folder to keep versions in.
    let loose = notebook(&[("Loose.md", "hello\n")]);
    let mut s = Session::new();
    let page = s.open_loose_page(&loose.path().join("Loose.md")).unwrap();
    s.load_current_page();
    assert!(s.edit_page_text(&page, 0, 0, "x", false));
    assert_eq!(s.save_page(&page), SaveOutcome::Saved);
    assert!(!loose.path().join(".notecraft").exists());
}

#[test]
fn a_canvas_page_is_kept_under_its_id_and_a_markdown_page_under_its_path() {
    let dir = notebook(&[("Sec/A.md", "md\n"), ("Sec/B.notecraft", BASIC)]);
    let (mut s, secs) = open(&dir);
    // The first page is the .md one.
    let md = current(&s);
    append(&mut s, "more\n");
    save(&mut s);
    let key = history_key(None, "Sec/A.md");
    assert_eq!(list_versions(dir.path(), &key, "md").len(), 1);
    assert!(key.starts_with("path-"));

    // The canvas page: the key becomes its id once it has one.
    let canvas = s
        .notebooks()
        .iter()
        .flat_map(|nb| nb.all_sections())
        .flat_map(|sec| sec.pages.iter())
        .find(|p| p.id.ends_with("B.notecraft"))
        .unwrap()
        .id
        .clone();
    run(&mut s, "nav.page.select", json!({ "id": canvas }));
    s.load_current_page();
    secs.store(T0 + 30 * MIN, Ordering::Relaxed);
    append(&mut s, "extra\n");
    assert_eq!(s.save_page(&canvas), SaveOutcome::Saved);
    let id_key = history_key(Some("pg_01J9Z4B2M7XR"), "Sec/B.notecraft");
    assert_eq!(id_key, "pg_01J9Z4B2M7XR");
    assert_eq!(list_versions(dir.path(), &id_key, "notecraft").len(), 1);
    assert_eq!(s.page_versions(&canvas).len(), 1);
    // The markdown page is unaffected, and has its own list.
    assert_eq!(s.page_versions(&md).len(), 1);
    // The snapshot is the file as it was before the save.
    let old = read_version(dir.path(), &id_key, &s.page_versions(&canvas)[0].file).unwrap();
    assert_eq!(old, BASIC);
}

#[test]
fn restoring_a_version_is_one_undoable_step_and_keeps_the_current_text() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    let (mut s, secs) = open(&dir);
    let id = current(&s);
    append(&mut s, "two\n");
    save(&mut s);
    secs.store(T0 + 15 * MIN, Ordering::Relaxed);
    append(&mut s, "three\n");
    // Unsaved text on the page is part of "now".
    let versions = s.page_versions(&id);
    assert_eq!(versions.len(), 1);
    let oldest = versions[0].file.clone();

    s.restore_version(&oldest).unwrap();
    assert_eq!(s.page_text(&id), Some("one\n"));
    assert!(s.is_page_dirty(&id));
    // The text the page had a moment ago is a version now.
    assert_eq!(texts(&s), ["one\ntwo\nthree\n", "one\n"]);
    let steps = s.history().undo_steps(Some(&id));
    assert_eq!(steps.len(), 3);
    assert_eq!(
        steps.last().map(|step| step.label.as_str()),
        Some("Restore version")
    );

    assert_eq!(s.undo().as_deref(), Some("Restore version"));
    assert_eq!(s.page_text(&id), Some("one\ntwo\nthree\n"));
    assert_eq!(s.redo().as_deref(), Some("Restore version"));
    assert_eq!(s.page_text(&id), Some("one\n"));

    // The restored text saves through the normal path.
    assert_eq!(s.save_page(&id), SaveOutcome::Saved);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Sec/A.md")).unwrap(),
        "one\n"
    );
}

#[test]
fn restoring_brings_back_ink_and_undo_takes_it_away() {
    let dir = notebook(&[("Sec/B.notecraft", BASIC)]);
    let (mut s, secs) = open(&dir);
    let id = current(&s);
    let strokes = |s: &Session| s.ink().layer(&id).map_or(0, |l| l.strokes().len());
    let original = strokes(&s);
    assert!(original > 0);
    run(&mut s, "draw.pen", json!({}));
    run(
        &mut s,
        "ink.add_stroke",
        json!({ "points": [[1, 2], [30, 40]] }),
    );
    assert_eq!(strokes(&s), original + 1);
    save(&mut s);
    let oldest = s.page_versions(&id)[0].file.clone();
    secs.store(T0 + 20 * MIN, Ordering::Relaxed);

    s.restore_version(&oldest).unwrap();
    assert_eq!(strokes(&s), original);
    assert_eq!(s.undo().as_deref(), Some("Restore version"));
    assert_eq!(strokes(&s), original + 1);
    assert_eq!(s.redo().as_deref(), Some("Restore version"));
    assert_eq!(strokes(&s), original);
}

#[test]
fn restore_refuses_a_read_only_page_a_conflict_and_a_bad_version() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    let (mut s, _) = open(&dir);
    let id = current(&s);
    append(&mut s, "two\n");
    save(&mut s);
    let file = s.page_versions(&id)[0].file.clone();

    assert!(s.restore_version("nope.md").is_err());
    assert!(s.restore_version("../../etc/passwd").is_err());
    // A file changed outside while the page has unsaved text: settle that first.
    append(&mut s, "unsaved\n");
    std::fs::write(dir.path().join("Sec/A.md"), "outside\n").unwrap();
    assert_eq!(save(&mut s), SaveOutcome::Conflict);
    let err = s.restore_version(&file).unwrap_err();
    assert!(err.0.contains("outside"), "{err}");
    assert!(s.page_text(&id).unwrap().ends_with("unsaved\n"));
    // Nothing was written over the outside file.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Sec/A.md")).unwrap(),
        "outside\n"
    );

    // A page that is not UTF-8 is read-only and stays so.
    let dir = notebook(&[]);
    std::fs::create_dir_all(dir.path().join("Sec")).unwrap();
    std::fs::write(dir.path().join("Sec/L.md"), b"caf\xE9\n").unwrap();
    let (mut s, _) = open(&dir);
    let id = current(&s);
    assert!(s.page_is_read_only(&id));
    assert!(s.restore_version("1.md").is_err());
    assert_eq!(
        std::fs::read(dir.path().join("Sec/L.md")).unwrap(),
        b"caf\xE9\n"
    );
}

#[test]
fn the_pane_lists_selects_previews_and_deletes() {
    let dir = notebook(&[("Sec/A.md", "---\ntitle: T\n---\nold body\n")]);
    let (mut s, secs) = open(&dir);
    let id = current(&s);
    append(&mut s, "new\n");
    save(&mut s);
    secs.store(T0 + 12 * MIN, Ordering::Relaxed);
    append(&mut s, "newer\n");
    save(&mut s);

    let out = run(&mut s, "history.page_versions", json!({}));
    assert!(s.versions().open);
    assert_eq!(out["versions"].as_array().unwrap().len(), 2);
    assert!(out["versions"][0]["time"]
        .as_str()
        .unwrap()
        .starts_with("11/7/2026"));
    assert_eq!(s.versions().rows.len(), 2);

    let oldest = s.versions().rows[1].file.clone();
    run(&mut s, "history.versions.select", json!({ "file": oldest }));
    assert_eq!(s.versions().selected.as_deref(), Some(oldest.as_str()));
    assert_eq!(s.versions().preview.as_deref(), Some("old body"));
    // Reading a version changes nothing on the page.
    assert!(!s.is_page_dirty(&id));

    // Opening another pane closes this one; a save refreshes the list while it is open.
    run(&mut s, "history.page_versions", json!({}));
    secs.store(T0 + 40 * MIN, Ordering::Relaxed);
    append(&mut s, "x");
    save(&mut s);
    s.refresh_panes();
    assert_eq!(s.versions().rows.len(), 3);

    run(&mut s, "history.versions.delete", json!({ "file": oldest }));
    assert_eq!(s.versions().rows.len(), 2);
    assert!(s.versions().selected.is_none());
    assert!(s.page_versions(&id).iter().all(|v| v.file != oldest));
    run(&mut s, "history.versions.close", json!({}));
    assert!(!s.versions().open);
}

/// The page whose id ends with `rel`.
fn id_of_rel(s: &Session, rel: &str) -> String {
    s.notebooks()
        .iter()
        .flat_map(|nb| nb.all_sections())
        .flat_map(|sec| sec.pages.iter())
        .find(|p| p.id.ends_with(rel))
        .unwrap_or_else(|| panic!("no page {rel}"))
        .id
        .clone()
}

/// The texts of the versions of `page`, newest first.
fn texts_of(session: &Session, page: &str) -> Vec<String> {
    let (root, key, _) = session.version_target(page).unwrap();
    session
        .page_versions(page)
        .iter()
        .map(|v| read_version(&root, &key, &v.file).unwrap())
        .collect()
}

#[test]
fn each_version_records_who_saved_the_text_it_holds() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    let (mut s, secs) = open(&dir);
    let id = current(&s);
    s.set_author(Some("  Ada  "));
    assert_eq!(s.author(), Some("Ada"));
    // The file as it stood was written by whoever saved it last: nobody is recorded yet, so
    // the first snapshot is taken to be this author's.
    append(&mut s, "two\n");
    save(&mut s);
    assert_eq!(s.page_versions(&id)[0].author.as_deref(), Some("Ada"));

    // Another person saves later; the snapshot of Ada's text still names Ada.
    s.set_author(Some("Grace"));
    secs.store(T0 + 12 * MIN, Ordering::Relaxed);
    append(&mut s, "three\n");
    save(&mut s);
    let list = s.page_versions(&id);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].author.as_deref(), Some("Ada"), "text Ada saved");
    assert_eq!(list[1].author.as_deref(), Some("Ada"));
    secs.store(T0 + 24 * MIN, Ordering::Relaxed);
    append(&mut s, "four\n");
    save(&mut s);
    assert_eq!(
        s.page_versions(&id)[0].author.as_deref(),
        Some("Grace"),
        "the text Grace saved is Grace's"
    );
    // The pane's rows and the command carry the author.
    let out = run(&mut s, "history.page_versions", json!({}));
    assert_eq!(out["versions"][0]["author"], "Grace");
    assert_eq!(s.versions().rows[0].author.as_deref(), Some("Grace"));
}

#[test]
fn old_snapshots_without_an_author_read_as_none_and_no_author_writes_no_sidecar() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    let key = history_key(None, "Sec/A.md");
    // A snapshot kept before authors existed.
    notecraft_storage::versions::write_version(dir.path(), &key, "md", T0 - 3600, "old\n", 50)
        .unwrap();
    let (mut s, secs) = open(&dir);
    let id = current(&s);
    assert_eq!(s.page_versions(&id)[0].author, None);
    // No author set: nothing is recorded, and saving still works.
    secs.store(T0 + 20 * MIN, Ordering::Relaxed);
    append(&mut s, "two\n");
    assert_eq!(save(&mut s), SaveOutcome::Saved);
    assert!(s.page_versions(&id).iter().all(|v| v.author.is_none()));
    let folder = notecraft_storage::versions::history_dir(dir.path(), &key);
    let names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(names.iter().all(|n| !n.ends_with(".author")), "{names:?}");
    s.set_author(Some("  \n "));
    assert_eq!(s.author(), None);
}

#[test]
fn the_keep_count_and_the_interval_have_bounds() {
    let dir = notebook(&[("Sec/A.md", "start\n")]);
    let (mut s, secs) = open(&dir);
    assert_eq!((s.versions_keep(), s.versions_interval_secs()), (50, 600));
    s.set_versions_keep(100_000);
    assert_eq!(s.versions_keep(), 500);
    s.set_versions_keep(0);
    assert_eq!(s.versions_keep(), 1);
    s.set_versions_interval_secs(0);
    assert_eq!(s.versions_interval_secs(), 60);
    s.set_versions_interval_secs(10_000_000);
    assert_eq!(s.versions_interval_secs(), 86_400);

    // A shorter interval keeps a version every two minutes.
    s.set_versions_keep(50);
    s.set_versions_interval_secs(120);
    let id = current(&s);
    for n in 0..4 {
        secs.store(T0 + n * 2 * MIN, Ordering::Relaxed);
        append(&mut s, "x");
        save(&mut s);
    }
    assert_eq!(s.page_versions(&id).len(), 4);
    // A longer one keeps fewer.
    s.set_versions_interval_secs(3600);
    secs.store(T0 + 20 * MIN, Ordering::Relaxed);
    append(&mut s, "y");
    save(&mut s);
    assert_eq!(s.page_versions(&id).len(), 4, "inside the hour");
    secs.store(T0 + 70 * MIN, Ordering::Relaxed);
    append(&mut s, "z");
    save(&mut s);
    assert_eq!(s.page_versions(&id).len(), 5);
}

#[test]
fn a_markdown_pages_versions_follow_a_rename_a_move_and_a_section_rename_and_undo() {
    let dir = notebook(&[("Aaa/A.md", "one\n"), ("Zzz/B.md", "b\n")]);
    let (mut s, _) = open(&dir);
    let id = current(&s);
    append(&mut s, "two\n");
    save(&mut s);
    assert_eq!(s.page_versions(&id).len(), 1);
    let old_key = history_key(None, "Aaa/A.md");
    let history = |key: &str| notecraft_storage::versions::history_dir(dir.path(), key);
    assert!(history(&old_key).is_dir());

    // Rename: one undo step brings the folder back as well.
    let renamed = s.rename_page(&id, "Renamed").unwrap();
    assert_eq!(
        s.page_versions(&renamed).len(),
        1,
        "versions follow a rename"
    );
    let new_key = history_key(None, "Aaa/Renamed.md");
    assert!(!history(&old_key).exists());
    assert!(history(&new_key).is_dir());
    assert_eq!(texts_of(&s, &renamed), ["one\n"]);
    assert!(s.undo().is_some());
    assert_eq!(s.page_versions(&id).len(), 1, "and an undo");
    assert!(history(&old_key).is_dir());
    assert!(!history(&new_key).exists());
    assert!(s.redo().is_some());
    assert_eq!(s.page_versions(&renamed).len(), 1);

    // Move to another section.
    let other = s
        .notebooks()
        .iter()
        .flat_map(|nb| nb.all_sections())
        .find(|sec| sec.id.ends_with("Zzz"))
        .unwrap()
        .id
        .clone();
    let moved = s.move_page_to(&renamed, &other, 0).unwrap();
    assert!(moved.ends_with("Zzz/Renamed.md"), "{moved}");
    assert_eq!(s.page_versions(&moved).len(), 1, "versions follow a move");
    assert!(s.undo().is_some());
    assert_eq!(s.page_versions(&renamed).len(), 1);
    assert!(s.redo().is_some());

    // Rename the section the page is in: every page below follows.
    s.rename_section(&other, "Elsewhere").unwrap();
    let after = id_of_rel(&s, "Elsewhere/Renamed.md");
    assert_eq!(
        s.page_versions(&after).len(),
        1,
        "versions follow a section"
    );
    assert!(s.undo().is_some());
    assert_eq!(s.page_versions(&id_of_rel(&s, "Zzz/Renamed.md")).len(), 1);
}

#[test]
fn a_taken_history_folder_is_never_overwritten_by_a_rename() {
    let dir = notebook(&[("Sec/A.md", "one\n")]);
    let (mut s, _) = open(&dir);
    let id = current(&s);
    append(&mut s, "two\n");
    save(&mut s);
    // Another page's old history sits at the new name's key.
    let taken = history_key(None, "Sec/Z.md");
    notecraft_storage::versions::write_version(dir.path(), &taken, "md", 5, "stale\n", 50).unwrap();
    let renamed = s.rename_page(&id, "Z").unwrap();
    assert!(renamed.ends_with("Sec/Z.md"));
    // The rename still happens; the stale folder is kept as it was.
    assert_eq!(
        read_version(dir.path(), &taken, "5.md").as_deref(),
        Some("stale\n")
    );
    let old = history_key(None, "Sec/A.md");
    assert!(notecraft_storage::versions::history_dir(dir.path(), &old).is_dir());
}

#[test]
fn selecting_a_version_reads_it_as_a_page_with_ink_shapes_and_places() {
    let dir = notebook(&[("Sec/B.notecraft", BASIC)]);
    let (mut s, secs) = open(&dir);
    let id = current(&s);
    run(&mut s, "draw.pen", json!({}));
    run(
        &mut s,
        "ink.add_stroke",
        json!({ "points": [[1, 2], [30, 40]] }),
    );
    save(&mut s);
    secs.store(T0 + 20 * MIN, Ordering::Relaxed);
    let file = s.page_versions(&id)[0].file.clone();
    run(&mut s, "history.page_versions", json!({}));
    run(&mut s, "history.versions.select", json!({ "file": file }));
    let view = s.versions().view.clone().expect("a version view");
    assert_eq!(view.ink.as_ref().map(|l| l.strokes().len()), Some(2));
    assert_eq!(view.shapes.as_ref().map(|l| l.shapes().len()), Some(1));
    assert_eq!(view.container("c1").pos.map(|p| p.x), Some(48.0));
    assert!(view.text.contains("Budget review"));
    assert_eq!(
        view.style.rule_lines,
        notecraft_canvas::RuleLines::College,
        "the style the version had"
    );
    // Reading it changed nothing on the page, and deleting it clears the view.
    assert!(!s.is_page_dirty(&id));
    assert_eq!(s.ink().layer(&id).map(|l| l.strokes().len()), Some(3));
    run(&mut s, "history.versions.delete", json!({ "file": file }));
    assert!(s.versions().view.is_none());
}
