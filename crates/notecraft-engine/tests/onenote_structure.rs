//! Structure changes, search, and the Recycle Bin in a notebook stored in OneNote format
//! (docs/onenote-write.md section 12, build_plan/05 PR 3.20). Every change goes through its
//! command, and the tree is read back from disk to prove the files say the same.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::Session;
use notecraft_model::SectionNode;
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .map_err(|e| e.to_string())
}

fn markdown_notebook(dir: &Path) {
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::create_dir_all(dir.join("Home")).unwrap();
    for (rel, text) in [
        ("Work/Plan.md", "# Plan\n\nThe tent is green.\n"),
        ("Work/Notes.md", "# Notes\n\nSecond page.\n"),
        ("Home/List.md", "# List\n\nMilk and bread.\n"),
    ] {
        fs::write(dir.join(rel), text).unwrap();
    }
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

/// A notebook switched to OneNote format, open in a session.
fn onenote_notebook(tmp: &Path) -> (std::path::PathBuf, Session) {
    let nb = tmp.join("nb");
    markdown_notebook(&nb);
    let mut session = open(&nb);
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    (nb, session)
}

fn lines(nodes: &[SectionNode], depth: usize, out: &mut Vec<String>) {
    for node in nodes {
        match node {
            SectionNode::Section(s) => {
                out.push(format!("{}S {}", "  ".repeat(depth), s.name));
                for p in &s.pages {
                    out.push(format!(
                        "{}P {} L{}",
                        "  ".repeat(depth + 1),
                        p.title,
                        p.level
                    ));
                }
            }
            SectionNode::Group(g) => {
                out.push(format!("{}G {}", "  ".repeat(depth), g.name));
                lines(&g.children, depth + 1, out);
            }
        }
    }
}

/// The tree as text, sections and groups with their pages and levels.
fn tree(session: &Session) -> Vec<String> {
    let mut out = Vec::new();
    for nb in session.notebooks() {
        lines(&nb.sections, 0, &mut out);
    }
    out
}

/// Open the notebook again from its files and check it shows what `session` shows.
fn same_on_disk(nb: &Path, session: &Session) -> Vec<String> {
    let again = open(nb);
    let now = tree(session);
    assert_eq!(tree(&again), now, "disk and memory differ");
    now
}

fn section_id(session: &Session, name: &str) -> String {
    session.notebooks()[0]
        .all_sections()
        .into_iter()
        .find(|s| s.name == name)
        .map(|s| s.id.clone())
        .unwrap_or_else(|| panic!("no section {name}"))
}

fn page_id(session: &Session, title: &str) -> String {
    session.notebooks()[0]
        .all_sections()
        .into_iter()
        .flat_map(|s| s.pages.iter())
        .find(|p| p.title == title)
        .map(|p| p.id.clone())
        .unwrap_or_else(|| panic!("no page {title}"))
}

fn id_of(value: &Value) -> String {
    value["id"].as_str().unwrap().to_owned()
}

#[test]
fn pages_are_added_renamed_indented_moved_and_deleted_in_the_files() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let home_before = fs::read(nb.join("Home.one")).unwrap();
    let work = section_id(&session, "Work");

    let added = run(
        &mut session,
        "page.new",
        json!({ "section": work, "title": "Budget" }),
    )
    .unwrap();
    let budget = id_of(&added);
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l.contains("P Budget L0")), "{t:?}");
    // A section that was not touched is the same file, byte for byte.
    assert_eq!(fs::read(nb.join("Home.one")).unwrap(), home_before);

    let renamed = run(
        &mut session,
        "page.rename",
        json!({ "id": budget, "name": "Budget 2027" }),
    )
    .unwrap();
    let budget = id_of(&renamed);
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l.contains("P Budget 2027")), "{t:?}");

    run(
        &mut session,
        "page.set_level",
        json!({ "id": budget, "level": 1 }),
    )
    .unwrap();
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l.contains("P Budget 2027 L1")), "{t:?}");

    // Move it to the other section, first in the list.
    let home = section_id(&session, "Home");
    let moved = run(
        &mut session,
        "page.move",
        json!({ "id": budget, "section": home, "index": 0 }),
    )
    .unwrap();
    let budget = id_of(&moved);
    let t = same_on_disk(&nb, &session);
    let home_at = t.iter().position(|l| l.ends_with("S Home")).unwrap();
    assert!(t[home_at + 1].contains("P Budget 2027"), "{t:?}");

    // Delete it: it leaves the tree, and the Recycle Bin holds it.
    run(&mut session, "page.delete", json!({ "id": budget })).unwrap();
    let t = same_on_disk(&nb, &session);
    assert!(!t.iter().any(|l| l.contains("Budget")), "{t:?}");
    run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    let items = bin["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{bin}");
    let slot = items[0]["slot"].as_str().unwrap().to_owned();

    // Restore: the page is back, in its place, from a copy of its own bytes.
    let back = run(
        &mut session,
        "history.recycle.restore",
        json!({ "slot": slot }),
    )
    .unwrap();
    assert!(back["id"].as_str().is_some(), "{back}");
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l.contains("P Budget 2027")), "{t:?}");
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    assert!(bin["items"].as_array().unwrap().is_empty(), "{bin}");
}

#[test]
fn a_page_kept_in_the_bin_keeps_its_text() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let plan = page_id(&session, "Plan");
    run(&mut session, "page.delete", json!({ "id": plan })).unwrap();
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    let slot = bin["items"][0]["slot"].as_str().unwrap().to_owned();
    run(
        &mut session,
        "history.recycle.restore",
        json!({ "slot": slot }),
    )
    .unwrap();
    let mut again = open(&nb);
    let id = page_id(&again, "Plan");
    again.select_page_by_id(&id);
    again.load_current_page();
    let text = again.page_text(&id).unwrap();
    assert!(text.contains("The tent is green."), "{text}");
}

#[test]
fn sections_and_groups_are_added_renamed_colored_moved_and_deleted_in_the_files() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let notebook = session.notebooks()[0].id.clone();

    let sec = id_of(
        &run(
            &mut session,
            "section.new",
            json!({ "notebook": notebook, "name": "Travel" }),
        )
        .unwrap(),
    );
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l == "S Travel"), "{t:?}");
    assert!(nb.join("Travel.one").is_file());

    let sec = id_of(
        &run(
            &mut session,
            "section.rename",
            json!({ "id": sec, "name": "Trips" }),
        )
        .unwrap(),
    );
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l == "S Trips"), "{t:?}");
    assert!(nb.join("Trips.one").is_file());
    assert!(!nb.join("Travel.one").exists());

    run(
        &mut session,
        "section.set_color",
        json!({ "id": sec, "color": "#CC3366" }),
    )
    .unwrap();
    same_on_disk(&nb, &session);
    let colored = session.notebooks()[0]
        .all_sections()
        .into_iter()
        .find(|s| s.name == "Trips")
        .map(|s| s.color)
        .unwrap();
    assert_eq!(colored, 0x00CC_3366);
    let again = open(&nb);
    let read_back = again.notebooks()[0]
        .all_sections()
        .into_iter()
        .find(|s| s.name == "Trips")
        .map(|s| s.color)
        .unwrap();
    assert_eq!(read_back, 0x00CC_3366);

    // A group, and the section moved into it.
    let group = id_of(
        &run(
            &mut session,
            "section.group_new",
            json!({ "notebook": notebook, "name": "Archive" }),
        )
        .unwrap(),
    );
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l == "G Archive"), "{t:?}");
    let moved = id_of(
        &run(
            &mut session,
            "section.move",
            json!({ "id": sec, "parent": group, "index": 0 }),
        )
        .unwrap(),
    );
    let t = same_on_disk(&nb, &session);
    let g = t.iter().position(|l| l == "G Archive").unwrap();
    assert_eq!(t[g + 1], "  S Trips", "{t:?}");

    // Delete the section, then bring it back from the Recycle Bin.
    run(&mut session, "section.delete", json!({ "id": moved })).unwrap();
    let t = same_on_disk(&nb, &session);
    assert!(!t.iter().any(|l| l.contains("Trips")), "{t:?}");
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    let slot = bin["items"][0]["slot"].as_str().unwrap().to_owned();
    run(
        &mut session,
        "history.recycle.restore",
        json!({ "slot": slot }),
    )
    .unwrap();
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l.contains("S Trips")), "{t:?}");

    // Delete the whole group with what is in it, and restore that too.
    let group = section_group_id(&session);
    run(&mut session, "section.delete", json!({ "id": group })).unwrap();
    let t = same_on_disk(&nb, &session);
    assert!(!t.iter().any(|l| l.contains("Archive")), "{t:?}");
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    let slot = bin["items"][0]["slot"].as_str().unwrap().to_owned();
    run(
        &mut session,
        "history.recycle.restore",
        json!({ "slot": slot }),
    )
    .unwrap();
    let t = same_on_disk(&nb, &session);
    assert!(t.iter().any(|l| l == "G Archive"), "{t:?}");
    assert!(t.iter().any(|l| l.contains("S Trips")), "{t:?}");
}

fn section_group_id(session: &Session) -> String {
    session.notebooks()[0]
        .sections
        .iter()
        .find_map(|n| match n {
            SectionNode::Group(g) => Some(g.id.clone()),
            SectionNode::Section(_) => None,
        })
        .expect("a group")
}

#[test]
fn search_covers_a_notebook_stored_in_onenote_format() {
    let tmp = tempfile::tempdir().unwrap();
    let (_nb, mut session) = onenote_notebook(tmp.path());
    let found = run(&mut session, "search.run", json!({ "query": "tent" })).unwrap();
    assert_eq!(found["count"], json!(1), "{found}");
    assert_eq!(found["hits"][0]["title"], json!("Plan"));
    let none = run(&mut session, "search.run", json!({ "query": "zebra" })).unwrap();
    assert_eq!(none["count"], json!(0));

    // A new page and a rename show in the next search without any rebuild step.
    let work = section_id(&session, "Work");
    run(
        &mut session,
        "page.new",
        json!({ "section": work, "title": "Zebra facts" }),
    )
    .unwrap();
    let found = run(&mut session, "search.run", json!({ "query": "zebra" })).unwrap();
    assert_eq!(found["count"], json!(1), "{found}");

    // A deleted page no longer matches.
    let plan = page_id(&session, "Plan");
    run(&mut session, "page.delete", json!({ "id": plan })).unwrap();
    let found = run(&mut session, "search.run", json!({ "query": "tent" })).unwrap();
    assert_eq!(found["count"], json!(0), "{found}");
}

#[test]
fn the_command_line_index_reads_a_notebook_stored_in_onenote_format() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, session) = onenote_notebook(tmp.path());
    drop(session);
    let summary = notecraft_engine::search::index_notebook(&nb, false).unwrap();
    // The three pages and the page of the conversion report.
    assert_eq!(summary.pages, 4);
    let roots = [notecraft_engine::search::SearchRoot {
        id: "x".to_owned(),
        name: "x".to_owned(),
        path: nb.clone(),
    }];
    let found = notecraft_engine::search::search(
        &roots,
        &notecraft_engine::session::Selection::default(),
        "milk",
        notecraft_engine::search::SearchScope::All,
        notecraft_engine::search::SearchSort::Relevance,
    );
    assert_eq!(found.hits.len(), 1);
}

#[test]
fn a_name_that_is_taken_gets_a_number_and_no_file_is_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let home_before = fs::read(nb.join("Home.one")).unwrap();
    let work = section_id(&session, "Work");
    run(
        &mut session,
        "section.rename",
        json!({ "id": work, "name": "Home" }),
    )
    .unwrap();
    let t = same_on_disk(&nb, &session);
    assert_eq!(
        t.iter().filter(|l| l.starts_with("S Home")).count(),
        2,
        "{t:?}"
    );
    assert_eq!(fs::read(nb.join("Home.one")).unwrap(), home_before);
    assert!(!nb.join("Work.one").exists());
}

#[test]
fn a_new_section_goes_before_the_groups_so_a_reopen_agrees() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    run(
        &mut session,
        "section.group_new",
        json!({ "name": "Folder" }),
    )
    .unwrap();
    run(&mut session, "section.new", json!({ "name": "Late" })).unwrap();
    let t = same_on_disk(&nb, &session);
    let late = t.iter().position(|l| l.ends_with("S Late")).unwrap();
    let folder = t.iter().position(|l| l.ends_with("G Folder")).unwrap();
    assert!(late < folder, "{t:?}");
}
