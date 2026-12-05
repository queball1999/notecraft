//! Outside edits of a section file of a notebook stored in OneNote format (`io.rs` watchers).

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::*;
use crate::cmd::Registry;

fn run(session: &mut Session, id: &str, args: Value) {
    Registry::builtin().run(session, id, args).expect("command");
}

fn open(root: &Path) -> Session {
    let mut session = Session::new();
    run(
        &mut session,
        "file.open_notebook",
        json!({ "path": root.to_string_lossy() }),
    );
    session
}

fn pages(session: &Session) -> Vec<String> {
    session
        .current_section()
        .map(|s| s.pages.iter().map(|p| p.id.clone()).collect())
        .unwrap_or_default()
}

/// Add `text` to the end of page `id`, before the canvas block.
fn append(session: &mut Session, id: &str, text: &str) {
    session.select_page_by_id(id);
    session.load_current_page();
    let now = session.page_text(id).expect("text").to_owned();
    let at = now.find("```notecraft-canvas").unwrap_or(now.len());
    assert!(session.edit_page_text(id, at, 0, text, false));
}

fn pump_until(
    io: &mut SessionIo,
    session: &mut Session,
    what: &str,
    done: impl Fn(&Session) -> bool,
) {
    let start = Instant::now();
    while !done(session) {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        io.pump(session, Instant::now(), true);
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn notebook() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().expect("temp dir");
    std::fs::create_dir_all(dir.path().join("Work")).expect("mkdir");
    std::fs::write(dir.path().join("Work/Plan.md"), "# Plan\n\nPlan text.\n").expect("page");
    std::fs::write(dir.path().join("Work/Notes.md"), "# Notes\n\nNotes text.\n").expect("page");
    let mut session = open(dir.path());
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true, "backup": false }),
    );
    dir
}

fn io() -> SessionIo {
    SessionIo::new(None, || {})
        .with_debounce(Duration::from_millis(100))
        .with_save_delays(Duration::from_secs(3600), Duration::from_secs(3600))
}

#[test]
fn an_outside_change_to_a_section_file_reloads_a_clean_page_and_flags_an_unsaved_one() {
    let dir = notebook();
    let mut mine = open(dir.path());
    let mut watch = io();
    let ids = pages(&mine);
    assert_eq!(ids.len(), 2, "{ids:?}");
    pump_until(&mut watch, &mut mine, "watching", |s| {
        s.onenote_folders().count() == 1
    });
    // The watcher starts on the first pump; give it a moment to be listening.
    watch.pump(&mut mine, Instant::now(), true);
    std::thread::sleep(Duration::from_millis(300));

    // Another program (here, a second session) saves the section.
    let mut other = open(dir.path());
    append(&mut other, &ids[1], "Outside edit.\n\n");
    assert_eq!(other.save_page(&ids[1]), SaveOutcome::Saved);
    pump_until(&mut watch, &mut mine, "reload", |s| {
        s.page_text(&ids[1])
            .is_some_and(|t| t.contains("Outside edit."))
    });
    assert!(!mine.is_page_dirty(&ids[1]));

    // With unsaved text the page keeps it and the conflict bar offers the outside version.
    append(&mut mine, &ids[0], "Mine.\n\n");
    append(&mut other, &ids[0], "Theirs.\n\n");
    assert_eq!(other.save_page(&ids[0]), SaveOutcome::Saved);
    pump_until(&mut watch, &mut mine, "conflict", |s| {
        s.current_conflict().is_some()
    });
    assert!(mine.is_page_dirty(&ids[0]));
}
