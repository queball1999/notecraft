//! Extra windows, Back and Forward, and the Quick Access Toolbar commands.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{json, Value};

use crate::cmd::Registry;
use crate::quick_access::{QuickAccess, DEFAULTS};
use crate::session::{Selection, Session};
use crate::undo::tests::session_with_pages;

fn try_run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|out| out.value)
        .map_err(|err| err.to_string())
}

fn run(session: &mut Session, id: &str, args: Value) -> Value {
    try_run(session, id, args).unwrap_or_else(|err| panic!("{id}: {err}"))
}

fn shown(session: &Session) -> Option<&str> {
    session.selection().page.as_deref()
}

fn select(session: &mut Session, page: &str) {
    run(session, "nav.page.select", json!({ "id": page }));
}

#[test]
fn new_window_shows_the_page_and_goes_its_own_way() {
    let mut session = session_with_pages();
    select(&mut session, "p2");
    let out = run(&mut session, "view.new_window", json!({}));
    let id = u32::try_from(out["window"].as_u64().unwrap()).unwrap();
    assert_eq!(session.windows().len(), 1);
    assert_eq!(session.windows()[0].selection.page.as_deref(), Some("p2"));
    // The window moves to another page; the main window stays where it was.
    let main = session.enter_window(id).unwrap();
    select(&mut session, "p3");
    session.leave_window(id, main);
    assert_eq!(shown(&session), Some("p2"));
    assert_eq!(session.windows()[0].selection.page.as_deref(), Some("p3"));
    assert!(!session.in_extra_window());
}

#[test]
fn both_windows_edit_the_same_text() {
    let mut session = session_with_pages();
    session.set_page_source("p1", "one\n");
    session.set_page_source("p3", "three\n");
    select(&mut session, "p1");
    let out = run(&mut session, "view.new_window", json!({ "page": "p3" }));
    let id = u32::try_from(out["window"].as_u64().unwrap()).unwrap();
    let main = session.enter_window(id).unwrap();
    run(&mut session, "text.set_caret", json!({ "at": 5 }));
    run(&mut session, "text.insert", json!({ "text": "!" }));
    session.leave_window(id, main);
    assert_eq!(session.page_text("p3"), Some("three!\n"));
    assert_eq!(session.page_text("p1"), Some("one\n"));
    // The main window types into its own page; the other window's page is not touched.
    run(&mut session, "text.set_caret", json!({ "at": 3 }));
    run(&mut session, "text.insert", json!({ "text": "?" }));
    assert_eq!(session.page_text("p1"), Some("one?\n"));
    assert_eq!(session.page_text("p3"), Some("three!\n"));
    // One undo history for the session.
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(session.page_text("p1"), Some("one\n"));
}

#[test]
fn closing_a_window_leaves_the_main_one_alone() {
    let mut session = session_with_pages();
    let first = run(&mut session, "view.new_window", json!({}))["window"]
        .as_u64()
        .unwrap();
    let second = run(&mut session, "view.new_window", json!({}))["window"]
        .as_u64()
        .unwrap();
    assert_ne!(first, second);
    let before = session.selection().clone();
    assert_eq!(
        run(&mut session, "window.close", json!({ "id": first }))["closed"],
        true
    );
    assert_eq!(
        run(&mut session, "window.close", json!({ "id": first }))["closed"],
        false
    );
    assert_eq!(session.windows().len(), 1);
    assert_eq!(*session.selection(), before);
    assert!(!session.notebooks().is_empty());
}

#[test]
fn windows_are_bounded_and_need_a_page() {
    let mut empty = Session::new();
    let err = try_run(&mut empty, "view.new_window", json!({})).unwrap_err();
    assert!(err.contains("open a notebook"), "{err}");
    let mut session = session_with_pages();
    for _ in 0..crate::session::MAX_EXTRA_WINDOWS {
        run(&mut session, "view.new_window", json!({}));
    }
    let err = try_run(&mut session, "view.new_window", json!({})).unwrap_err();
    assert!(err.contains("at most"), "{err}");
    assert!(try_run(&mut session, "view.new_window", json!({ "page": "nope" })).is_err());
    assert!(try_run(&mut session, "window.close", json!({ "id": "x" })).is_err());
}

#[test]
fn a_window_cannot_be_entered_twice() {
    let mut session = session_with_pages();
    select(&mut session, "p3");
    let id = u32::try_from(
        run(&mut session, "view.new_window", json!({}))["window"]
            .as_u64()
            .unwrap(),
    )
    .unwrap();
    let main = session.enter_window(id).unwrap();
    assert_eq!(shown(&session), Some("p3"));
    assert!(session.in_extra_window());
    assert!(session.enter_window(id).is_none());
    assert!(try_run(&mut session, "view.new_window", json!({})).is_err());
    session.leave_window(id, main);
    assert!(session.enter_window(9999).is_none());
    assert!(!session.in_extra_window());
}

#[test]
fn a_window_on_a_deleted_page_moves_to_the_main_page() {
    let mut session = session_with_pages();
    select(&mut session, "p2");
    let id = u32::try_from(
        run(&mut session, "view.new_window", json!({}))["window"]
            .as_u64()
            .unwrap(),
    )
    .unwrap();
    // Replace the notebook with one that has no p2.
    let mut notebooks = session.notebooks().to_vec();
    if let Some(notecraft_model::SectionNode::Section(section)) =
        notebooks.first_mut().and_then(|nb| nb.sections.first_mut())
    {
        section.pages.retain(|p| p.id != "p2");
    }
    let keep = Selection {
        notebook: Some("nb".into()),
        section: Some("s1".into()),
        page: Some("p1".into()),
    };
    session.set_notebooks(notebooks);
    *session.selection_mut() = keep;
    let main = session.enter_window(id).unwrap();
    assert_eq!(shown(&session), Some("p1"));
    session.leave_window(id, main);
}

#[test]
fn back_and_forward_walk_the_pages_shown() {
    let mut session = session_with_pages();
    assert!(!session.can_go_back());
    select(&mut session, "p2");
    select(&mut session, "p3");
    assert!(session.can_go_back());
    assert!(!session.can_go_forward());
    assert_eq!(run(&mut session, "nav.back", json!({}))["page"], "p2");
    assert_eq!(shown(&session), Some("p2"));
    assert_eq!(run(&mut session, "nav.back", json!({}))["page"], "p1");
    assert_eq!(
        run(&mut session, "nav.back", json!({}))["page"],
        Value::Null
    );
    assert!(session.can_go_forward());
    assert_eq!(run(&mut session, "nav.forward", json!({}))["page"], "p2");
    assert_eq!(run(&mut session, "nav.forward", json!({}))["page"], "p3");
    assert_eq!(
        run(&mut session, "nav.forward", json!({}))["page"],
        Value::Null
    );
    // Going somewhere new drops what was ahead.
    run(&mut session, "nav.back", json!({}));
    select(&mut session, "p1");
    assert!(!session.can_go_forward());
    assert_eq!(run(&mut session, "nav.back", json!({}))["page"], "p2");
}

#[test]
fn back_skips_pages_that_are_gone_and_history_is_bounded() {
    let mut session = session_with_pages();
    select(&mut session, "p2");
    select(&mut session, "p3");
    // p2 goes away.
    let mut notebooks = session.notebooks().to_vec();
    if let Some(notecraft_model::SectionNode::Section(section)) =
        notebooks.first_mut().and_then(|nb| nb.sections.first_mut())
    {
        section.pages.retain(|p| p.id != "p2");
    }
    let keep = session.selection().clone();
    session.set_notebooks(notebooks);
    *session.selection_mut() = keep;
    assert_eq!(run(&mut session, "nav.back", json!({}))["page"], "p1");
    // Flipping between two pages many times keeps the history within its cap.
    for i in 0..(crate::session::MAX_HISTORY * 3) {
        select(&mut session, if i % 2 == 0 { "p3" } else { "p1" });
    }
    let mut steps = 0;
    while run(&mut session, "nav.back", json!({}))["page"] != Value::Null {
        steps += 1;
    }
    assert!(steps <= crate::session::MAX_HISTORY, "{steps}");
    assert!(steps > 0);
}

#[test]
fn the_toolbar_starts_with_undo_redo_and_back() {
    let session = Session::new();
    assert_eq!(session.quick_access().commands(), DEFAULTS);
}

#[test]
fn qat_commands_add_remove_and_reset() {
    let mut session = Session::new();
    assert_eq!(
        run(&mut session, "qat.add", json!({ "command": "page.new" }))["added"],
        true
    );
    assert_eq!(
        run(&mut session, "qat.add", json!({ "command": "page.new" }))["added"],
        false
    );
    assert_eq!(
        session.quick_access().commands().last().map(String::as_str),
        Some("page.new")
    );
    assert!(try_run(
        &mut session,
        "qat.add",
        json!({ "command": "no.such_thing" })
    )
    .is_err());
    assert!(try_run(&mut session, "qat.add", json!({})).is_err());
    assert_eq!(
        run(
            &mut session,
            "qat.remove",
            json!({ "command": "edit.undo" })
        )["removed"],
        true
    );
    assert_eq!(
        run(
            &mut session,
            "qat.remove",
            json!({ "command": "edit.undo" })
        )["removed"],
        false
    );
    assert!(!session.quick_access().contains("edit.undo"));
    assert_eq!(run(&mut session, "qat.reset", json!({}))["changed"], true);
    assert_eq!(session.quick_access().commands(), DEFAULTS);
    assert_eq!(run(&mut session, "qat.reset", json!({}))["changed"], false);
}

#[test]
fn qat_move_reorders_and_refuses_what_is_not_there() {
    let mut session = Session::new();
    assert_eq!(
        run(
            &mut session,
            "qat.move",
            json!({ "command": "nav.back", "to": 0 })
        )["moved"],
        true
    );
    assert_eq!(
        session.quick_access().commands(),
        ["nav.back", "edit.undo", "edit.redo"]
    );
    assert_eq!(
        run(
            &mut session,
            "qat.move",
            json!({ "command": "nav.back", "to": 0 })
        )["moved"],
        false
    );
    run(
        &mut session,
        "qat.move",
        json!({ "command": "nav.back", "to": 99 }),
    );
    assert_eq!(session.quick_access().commands(), DEFAULTS);
    assert!(try_run(
        &mut session,
        "qat.move",
        json!({ "command": "page.new", "to": 0 })
    )
    .is_err());
    assert!(try_run(
        &mut session,
        "qat.move",
        json!({ "command": "nav.back", "to": -1 })
    )
    .is_err());
    assert!(try_run(&mut session, "qat.move", json!({ "command": "nav.back" })).is_err());
}

#[test]
fn qat_position_puts_the_toolbar_above_or_below_and_reset_keeps_it() {
    let mut session = Session::new();
    assert!(!session.quick_access().below());
    assert_eq!(
        run(&mut session, "qat.position", json!({ "position": "below" }))["changed"],
        true
    );
    assert!(session.quick_access().below());
    assert_eq!(
        run(&mut session, "qat.position", json!({ "position": "below" }))["changed"],
        false
    );
    run(&mut session, "qat.add", json!({ "command": "page.new" }));
    run(&mut session, "qat.reset", json!({}));
    assert!(session.quick_access().below());
    // Restoring the list from the settings keeps the position already read.
    session.set_quick_access(Some(vec!["page.new".into()]));
    assert!(session.quick_access().below());
    assert!(try_run(&mut session, "qat.position", json!({ "position": "left" })).is_err());
    assert!(try_run(&mut session, "qat.position", json!({})).is_err());
    run(&mut session, "qat.position", json!({ "position": "above" }));
    assert!(!session.quick_access().below());
}

#[test]
fn a_control_can_stand_on_the_toolbar() {
    let mut session = Session::new();
    assert_eq!(
        run(
            &mut session,
            "qat.add",
            json!({ "command": "control:font_size" })
        )["added"],
        true
    );
    assert!(session.quick_access().contains("control:font_size"));
    assert!(try_run(
        &mut session,
        "qat.add",
        json!({ "command": "control:no_such" })
    )
    .is_err());
}

#[test]
fn qat_add_refuses_a_coming_soon_command() {
    let mut session = Session::new();
    let soon = Registry::builtin()
        .specs()
        .find(|spec| spec.status == crate::cmd::Status::ComingSoon)
        .map(|spec| spec.id.as_str().to_owned())
        .expect("a Coming Soon command");
    let err = try_run(&mut session, "qat.add", json!({ "command": soon })).unwrap_err();
    assert!(err.to_string().contains("Coming Soon"), "{err}");
    assert!(!session.quick_access().contains(&soon));
    // A command that works is still accepted.
    assert_eq!(
        run(&mut session, "qat.add", json!({ "command": "page.new" }))["added"],
        json!(true)
    );
}

#[test]
fn the_toolbar_is_capped() {
    let mut session = Session::new();
    let all: Vec<&str> = crate::cmd::ids::ALL.iter().map(|id| id.as_str()).collect();
    let mut added = 0;
    for id in all {
        // Coming Soon commands are refused; the rest fill the toolbar up to the cap.
        if let Ok(out) = try_run(&mut session, "qat.add", json!({ "command": id })) {
            added += usize::from(out["added"] == true);
        }
    }
    assert_eq!(
        session.quick_access().commands().len(),
        crate::quick_access::MAX_ITEMS
    );
    assert!(added > 0);
}

#[test]
fn the_toolbar_round_trips_through_saved_settings() {
    let mut session = Session::new();
    run(
        &mut session,
        "qat.add",
        json!({ "command": "view.new_window" }),
    );
    run(&mut session, "qat.remove", json!({ "command": "nav.back" }));
    let saved: Vec<String> = session.quick_access().commands().to_vec();
    let mut restored = Session::new();
    restored.set_quick_access(Some(saved.clone()));
    assert_eq!(restored.quick_access().commands(), saved.as_slice());
    assert_eq!(*restored.quick_access(), *session.quick_access());
    restored.set_quick_access(None);
    assert_eq!(*restored.quick_access(), QuickAccess::default());
}
