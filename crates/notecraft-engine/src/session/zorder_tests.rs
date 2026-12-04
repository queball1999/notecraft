#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The `z` list through load and save (docs/markdown.md section 3.4): read from a page, kept
//! byte for byte when nothing changed, written by Arrange with a minimal diff, cleaned of
//! objects that are gone, and followed through a rename.

use serde_json::json;

use super::*;
use crate::cmd::Registry;
use crate::open::open_folder;
use crate::selection::ObjectRef;

const PAGE_TEXT: &str = "<!-- notecraft:container id=c1 -->\nText one.\n\n![A](attachments/a.png)\n\n<!-- notecraft:container id=c2 -->\nText two.\n";

fn canvas(z: &str) -> String {
    format!(
        "{PAGE_TEXT}\n```notecraft-canvas\n{{\n  \"format\": 1,\n  \"units\": \"px96\",\n  \"containers\": {{ \"c1\": {{ \"x\": 48, \"y\": 96, \"w\": 300 }}, \"c2\": {{ \"x\": 400, \"y\": 96, \"w\": 300 }} }},\n  \"images\": [\n    {{ \"id\": \"i1\", \"src\": \"attachments/a.png\", \"x\": 100, \"y\": 300 }}\n  ],\n  \"shapes\": [\n    {{ \"id\": \"sh1\", \"kind\": \"rectangle\", \"x\": 10, \"y\": 10, \"w\": 50, \"h\": 40, \"stroke\": \"#333333\", \"width\": 1.5 }}\n  ],\n  \"ink\": [\n    {{ \"id\": \"s1\", \"tool\": \"pen\", \"color\": \"#1F3A93\", \"width\": 2, \"points\": [[10, 10, 0.5], [20, 20, 0.5]] }}\n  ]{z}\n}}\n```\n"
    )
}

fn open(text: &str) -> (tempfile::TempDir, Session) {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("Sec/A.notecraft");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    let mut session = Session::new();
    let opened = open_folder(dir.path()).unwrap();
    let id = opened.notebook.id.clone();
    session.open_notebook(opened.notebook);
    session.set_notebook_root(&id, dir.path());
    session.load_current_page();
    session.set_clock(crate::stamp::Clock::new(|| None));
    session.set_id_source(crate::stamp::IdSource::new(|_| None));
    (dir, session)
}

fn page(session: &Session) -> String {
    session.selection().page.clone().unwrap()
}

fn run(session: &mut Session, id: &str, args: serde_json::Value) {
    Registry::builtin().run(session, id, args).unwrap();
}

fn picture() -> ObjectRef {
    ObjectRef::Picture {
        src: "attachments/a.png".to_owned(),
        nth: 0,
    }
}

#[test]
fn a_page_with_no_z_loads_in_default_order_and_saves_byte_for_byte() {
    let text = canvas("");
    let (_dir, session) = open(&text);
    let id = page(&session);
    assert!(session.page_z(&id).is_empty());
    assert_eq!(
        session.paint_order(),
        [
            ObjectRef::Container("c1".into()),
            ObjectRef::Container("c2".into()),
            picture(),
            ObjectRef::Shape("sh1".into()),
            ObjectRef::Stroke("s1".into()),
        ]
    );
    assert_eq!(session.file_text(&id).unwrap().unwrap(), text);
}

#[test]
fn a_stored_z_sets_the_order_and_survives_a_save_unchanged() {
    let text = canvas(",\n  \"z\": [\"s1\", \"c1\", \"i1\", \"sh1\", \"c2\"]");
    let (_dir, session) = open(&text);
    let id = page(&session);
    assert_eq!(
        session.paint_order(),
        [
            ObjectRef::Stroke("s1".into()),
            ObjectRef::Container("c1".into()),
            picture(),
            ObjectRef::Shape("sh1".into()),
            ObjectRef::Container("c2".into()),
        ]
    );
    assert_eq!(session.file_text(&id).unwrap().unwrap(), text);
}

#[test]
fn arrange_writes_z_with_a_minimal_diff_and_it_reads_back() {
    let text = canvas("");
    let (_dir, mut session) = open(&text);
    let id = page(&session);
    run(
        &mut session,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": "s1" }] }),
    );
    run(&mut session, "draw.send_to_back", json!({}));
    let saved = session.file_text(&id).unwrap().unwrap();
    assert_ne!(saved, text);
    // Only a z key was added after the ink list.
    let (head, tail) = saved.split_once("\"z\"").unwrap();
    assert!(tail.contains("\"s1\""));
    assert_eq!(head.trim_end_matches([' ', '\n', ',']), {
        let mut base = text.clone();
        base.truncate(base.find("\n}\n```").unwrap());
        base.trim_end_matches([' ', '\n', ',']).to_owned()
    });
    // A fresh session reads the same order back.
    let (_dir2, session2) = open(&saved);
    assert_eq!(session2.paint_order(), session.paint_order());
    assert_eq!(
        session2.paint_order().first(),
        Some(&ObjectRef::Stroke("s1".into()))
    );
    // Undo goes back to the original file text.
    session.undo();
    assert_eq!(session.file_text(&id).unwrap().unwrap(), text);
}

#[test]
fn a_z_with_unknown_and_deleted_ids_is_read_leniently_and_cleaned_on_save() {
    let text = canvas(",\n  \"z\": [\"gone\", \"s1\", 7, \"c1\", \"sh1\", \"nope\"]");
    let (_dir, mut session) = open(&text);
    let id = page(&session);
    // Unknown ids are ignored; the rest follow the list, and the objects it does not name
    // (c2 and the picture) paint on top.
    assert_eq!(
        session.paint_order(),
        [
            ObjectRef::Stroke("s1".into()),
            ObjectRef::Container("c1".into()),
            ObjectRef::Shape("sh1".into()),
            ObjectRef::Container("c2".into()),
            picture(),
        ]
    );
    // Deleting the stroke drops its id (and the unknown ones) from the saved list.
    run(
        &mut session,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": "s1" }] }),
    );
    run(&mut session, "select.delete", json!({}));
    let saved = session.file_text(&id).unwrap().unwrap();
    assert!(saved.contains("\"z\": [\"c1\", \"sh1\"]"), "{saved}");
}

#[test]
fn a_z_that_is_not_a_list_is_no_order_and_the_page_still_opens() {
    let text = canvas(",\n  \"z\": { \"a\": 1 }");
    let (_dir, session) = open(&text);
    assert!(session.page_z(&page(&session)).is_empty());
    assert_eq!(session.paint_order().len(), 5);
    assert!(session.current_page_notice().is_none());
}

#[test]
fn the_order_follows_a_page_through_a_rename() {
    let text = canvas(",\n  \"z\": [\"s1\", \"c1\", \"i1\", \"sh1\", \"c2\"]");
    let (_dir, mut session) = open(&text);
    let id = page(&session);
    let new = format!("{}-moved", id);
    session.rekey_page(&id, &new);
    assert!(session.page_z(&id).is_empty());
    assert_eq!(session.page_z(&new).len(), 5);
}

#[test]
fn z_is_part_of_loading_a_page_file_so_a_restore_brings_it_back() {
    let text = canvas(",\n  \"z\": [\"c2\", \"c1\", \"i1\", \"sh1\", \"s1\"]");
    let (_dir, mut session) = open(&canvas(""));
    let id = page(&session);
    assert!(session.page_z(&id).is_empty());
    session.load_page_file(&id, &text);
    assert_eq!(
        session.paint_order().first(),
        Some(&ObjectRef::Container("c2".into()))
    );
}
