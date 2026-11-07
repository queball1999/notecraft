#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::cmd::Registry;
use crate::open::open_folder;
use crate::stamp::{Clock, Stamp};

/// 2026-11-07 09:00:00 UTC.
const T0: i64 = 1_794_042_000;
const DAY: i64 = 86_400;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn open_in(dir: &tempfile::TempDir, secs: i64) -> (Session, String, Arc<AtomicI64>) {
    let mut session = Session::new();
    let clock = Arc::new(AtomicI64::new(secs));
    let reading = Arc::clone(&clock);
    session.set_clock(Clock::new(move || {
        Stamp::from_unix(reading.load(Ordering::Relaxed))
    }));
    let opened = open_folder(dir.path()).unwrap();
    let id = opened.notebook.id.clone();
    session.open_notebook(opened.notebook);
    session.set_notebook_root(&id, dir.path());
    (session, id, clock)
}

fn sample() -> (tempfile::TempDir, Session, String, Arc<AtomicI64>) {
    let dir = tempfile::TempDir::new().unwrap();
    for (rel, text) in [
        ("Work/A.md", "alpha"),
        ("Work/B.md", "beta"),
        ("Work/C.md", "gamma"),
        ("Home/D.md", "delta"),
        ("Projects/.section.toml", "kind = \"group\"\n"),
        ("Projects/Alpha/E.md", "echo"),
        ("Projects/Beta/F.md", "foxtrot"),
    ] {
        write(dir.path(), rel, text);
    }
    let (session, id, clock) = open_in(&dir, T0);
    (dir, session, id, clock)
}

fn run(
    s: &mut Session,
    id: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, crate::cmd::CommandError> {
    Registry::builtin().run(s, id, args).map(|out| out.value)
}

fn titles(s: &Session, section: &str) -> Vec<String> {
    s.current_notebook()
        .unwrap()
        .section(section)
        .map(|sec| sec.pages.iter().map(|p| p.title.clone()).collect())
        .unwrap_or_default()
}

fn slot_of(s: &Session, title: &str) -> String {
    s.recycle_items()
        .into_iter()
        .find(|item| item.title() == title)
        .unwrap_or_else(|| panic!("{title} is not in the bin"))
        .slot
}

#[test]
fn a_deleted_page_is_listed_and_restored_where_it_was() {
    let (dir, mut s, nb, _) = sample();
    let work = format!("{nb}/Work");
    run(
        &mut s,
        "page.delete",
        json!({ "id": format!("{nb}/Work/B.md") }),
    )
    .unwrap();
    assert_eq!(titles(&s, &work), ["A", "C"]);

    let items = s.recycle_items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title(), "B");
    assert_eq!(items[0].original, "Work/B.md");
    assert_eq!(items[0].kind, TrashKind::Page);
    assert_eq!(items[0].index, 1);
    // Dated by the session clock.
    assert_eq!(items[0].deleted, u64::try_from(T0).unwrap());
    assert!(s
        .time_text(i64::try_from(items[0].deleted).unwrap())
        .starts_with("11/7/2026"));

    let restored = s.restore_trash_item(&items[0].slot).unwrap();
    assert_eq!(restored.path, "Work/B.md");
    assert!(restored.in_place);
    assert_eq!(titles(&s, &work), ["A", "B", "C"]);
    assert_eq!(
        fs::read_to_string(dir.path().join("Work/B.md")).unwrap(),
        "beta"
    );
    assert!(s.recycle_items().is_empty());
    // No empty slot folder is left behind.
    assert!(fs::read_dir(dir.path().join(".notecraft/trash"))
        .unwrap()
        .next()
        .is_none());

    // One undo step: Undo puts it back in the bin, with its note; Redo restores it again.
    assert_eq!(s.undo().as_deref(), Some("Restore page"));
    assert_eq!(titles(&s, &work), ["A", "C"]);
    assert_eq!(s.recycle_items().len(), 1);
    assert!(!dir.path().join("Work/B.md").exists());
    assert_eq!(s.redo().as_deref(), Some("Restore page"));
    assert_eq!(titles(&s, &work), ["A", "B", "C"]);
    assert!(s.recycle_items().is_empty());
}

#[test]
fn a_subpage_goes_back_at_its_level() {
    let (_dir, mut s, nb, _) = sample();
    let work = format!("{nb}/Work");
    run(
        &mut s,
        "page.set_level",
        json!({ "id": format!("{nb}/Work/B.md"), "level": 1 }),
    )
    .unwrap();
    run(
        &mut s,
        "page.delete",
        json!({ "id": format!("{nb}/Work/B.md") }),
    )
    .unwrap();
    let slot = slot_of(&s, "B");
    s.restore_trash_item(&slot).unwrap();
    let levels: Vec<u8> = s
        .current_notebook()
        .unwrap()
        .section(&work)
        .unwrap()
        .pages
        .iter()
        .map(|p| p.level)
        .collect();
    assert_eq!(levels, [0, 1, 0]);
}

#[test]
fn a_page_whose_section_is_gone_goes_to_the_section_shown_and_a_taken_name_is_numbered() {
    let (dir, mut s, nb, _) = sample();
    run(
        &mut s,
        "page.delete",
        json!({ "id": format!("{nb}/Home/D.md") }),
    )
    .unwrap();
    run(
        &mut s,
        "section.delete",
        json!({ "id": format!("{nb}/Home") }),
    )
    .unwrap();
    // Work is shown now; it has a page named D.md already.
    write(dir.path(), "Work/D.md", "new D");
    let mut s2 = open_in(&dir, T0).0;
    let work = format!("{nb}/Work");
    run(&mut s2, "nav.section.select", json!({ "id": work })).unwrap();
    let slot = slot_of(&s2, "D");
    let restored = s2.restore_trash_item(&slot).unwrap();
    assert_eq!(restored.path, "Work/D 2.md");
    assert!(!restored.in_place);
    assert_eq!(titles(&s2, &work), ["A", "B", "C", "D", "D 2"]);
    assert_eq!(
        fs::read_to_string(dir.path().join("Work/D.md")).unwrap(),
        "new D"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("Work/D 2.md")).unwrap(),
        "delta"
    );
    // The deleted section is in the bin too, and restores on its own.
    let home = slot_of(&s2, "Home");
    let restored = s2.restore_trash_item(&home).unwrap();
    assert_eq!(restored.path, "Home");
    assert!(dir.path().join("Home").is_dir());
}

#[test]
fn sections_and_groups_go_back_to_their_group_or_the_top() {
    let (dir, mut s, nb, _) = sample();
    run(
        &mut s,
        "section.delete",
        json!({ "id": format!("{nb}/Projects/Alpha") }),
    )
    .unwrap();
    run(
        &mut s,
        "section.delete",
        json!({ "id": format!("{nb}/Work") }),
    )
    .unwrap();
    let alpha = slot_of(&s, "Alpha");
    let restored = s.restore_trash_item(&alpha).unwrap();
    assert_eq!(restored.path, "Projects/Alpha");
    assert!(restored.in_place);
    assert_eq!(
        fs::read_to_string(dir.path().join("Projects/Alpha/E.md")).unwrap(),
        "echo"
    );
    // Alpha was first in its group, and goes back first.
    let order = fs::read_to_string(dir.path().join("Projects/.section.toml")).unwrap();
    assert!(
        order.find("Alpha").unwrap() < order.find("Beta").unwrap(),
        "{order}"
    );

    let work = slot_of(&s, "Work");
    s.restore_trash_item(&work).unwrap();
    assert!(dir.path().join("Work/A.md").is_file());

    // A section whose group was deleted too goes to the top level.
    run(
        &mut s,
        "section.delete",
        json!({ "id": format!("{nb}/Projects/Alpha") }),
    )
    .unwrap();
    run(
        &mut s,
        "section.delete",
        json!({ "id": format!("{nb}/Projects") }),
    )
    .unwrap();
    let alpha = slot_of(&s, "Alpha");
    let restored = s.restore_trash_item(&alpha).unwrap();
    assert_eq!(restored.path, "Alpha");
    assert!(!restored.in_place);
    assert!(dir.path().join("Alpha/E.md").is_file());
    // Undo of the restore keeps everything.
    assert_eq!(s.undo().as_deref(), Some("Restore section"));
    assert!(!dir.path().join("Alpha").exists());
    assert!(s.recycle_items().iter().any(|item| item.title() == "Alpha"));
}

#[test]
fn delete_permanently_and_empty_remove_files_and_are_not_undoable() {
    let (dir, mut s, nb, _) = sample();
    run(
        &mut s,
        "page.delete",
        json!({ "id": format!("{nb}/Work/A.md") }),
    )
    .unwrap();
    run(
        &mut s,
        "page.delete",
        json!({ "id": format!("{nb}/Work/B.md") }),
    )
    .unwrap();
    run(
        &mut s,
        "section.delete",
        json!({ "id": format!("{nb}/Home") }),
    )
    .unwrap();
    let out = run(&mut s, "history.recycle_bin", json!({})).unwrap();
    assert_eq!(out["items"].as_array().unwrap().len(), 3);
    assert!(s.recycle().open);

    let slot = slot_of(&s, "A");
    run(&mut s, "history.recycle.delete", json!({ "slot": slot })).unwrap();
    assert_eq!(s.recycle().items.len(), 2);
    assert!(!dir.path().join(".notecraft/trash").join(&slot).exists());
    assert!(run(&mut s, "history.recycle.delete", json!({ "slot": slot })).is_err());
    assert!(run(&mut s, "history.recycle.delete", json!({ "slot": "../x" })).is_err());

    // Empty asks first; canceling keeps everything.
    let out = run(&mut s, "history.recycle.empty", json!({})).unwrap();
    assert_eq!(out["needs_confirm"], true);
    assert!(s.recycle().confirm_empty);
    assert_eq!(s.recycle_items().len(), 2);
    run(&mut s, "history.recycle.cancel", json!({})).unwrap();
    assert!(!s.recycle().confirm_empty);
    let out = run(&mut s, "history.recycle.empty", json!({ "confirm": true })).unwrap();
    assert_eq!(out["count"], 2);
    assert!(s.recycle().items.is_empty());
    assert!(s.recycle_items().is_empty());
    // Asking about an empty bin asks nothing.
    let out = run(&mut s, "history.recycle.empty", json!({})).unwrap();
    assert_eq!(out["needs_confirm"], false);

    // Undo steps that needed the purged files fail cleanly and are dropped.
    let before = s.notebooks().to_vec();
    assert_eq!(s.undo(), None);
    assert_eq!(s.notebooks(), before.as_slice());
    assert!(!dir.path().join("Work/B.md").exists());
}

#[test]
fn items_older_than_sixty_days_leave_the_bin_when_the_notebook_opens() {
    let (dir, mut s, nb, _) = sample();
    run(
        &mut s,
        "page.delete",
        json!({ "id": format!("{nb}/Work/A.md") }),
    )
    .unwrap();
    // A week later another page is deleted.
    let (mut later, _, clock) = open_in(&dir, T0 + 7 * DAY);
    run(
        &mut later,
        "page.delete",
        json!({ "id": format!("{nb}/Work/B.md") }),
    )
    .unwrap();
    assert_eq!(later.recycle_items().len(), 2);
    drop((s, later));

    // 59 days after the first delete: both are kept.
    let (s59, _, _) = open_in(&dir, T0 + 59 * DAY);
    assert_eq!(s59.recycle_items().len(), 2);
    // 61 days after the first: only the first goes.
    let (s61, _, _) = open_in(&dir, T0 + 61 * DAY);
    let left: Vec<String> = s61.recycle_items().iter().map(TrashItem::title).collect();
    assert_eq!(left, ["B"]);
    // Opening again later removes the rest.
    let (s70, _, _) = open_in(&dir, T0 + 68 * DAY + 1);
    assert!(s70.recycle_items().is_empty());
    let _ = clock;
}

#[test]
fn restoring_needs_a_section_and_a_notebook_folder() {
    let (_dir, mut s, nb, _) = sample();
    run(
        &mut s,
        "page.delete",
        json!({ "id": format!("{nb}/Home/D.md") }),
    )
    .unwrap();
    assert!(s.restore_trash_item("1-0").is_err());
    assert!(s.restore_trash_item("../../x").is_err());
    // A sample notebook has no bin, and says so.
    let mut sample_session = Session::new();
    sample_session.set_notebooks(crate::mock::notebooks());
    assert!(sample_session.restore_trash_item("1-0").is_err());
    assert!(sample_session.recycle_items().is_empty());
    assert!(run(&mut sample_session, "history.recycle_bin", json!({})).is_ok());
}

#[test]
fn undone_creates_are_not_listed_in_the_bin() {
    let (_dir, mut s, nb, _) = sample();
    run(&mut s, "page.new", json!({ "title": "Fresh" })).unwrap();
    assert!(s.undo().is_some());
    assert!(s.recycle_items().is_empty());
    let _ = nb;
}
