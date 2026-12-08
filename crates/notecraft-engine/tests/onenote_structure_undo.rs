//! Undo and redo of structure changes, and templates, in a notebook stored in OneNote format
//! (docs/onenote-write.md section 23, build_plan/05 PR 3.21 step c). Each change goes through its
//! command, then `edit.undo` and `edit.redo` run, and the tree is read back from the files after
//! every step. The `.one` and `.onetoc2` files are hashed so an undo is checked down to the byte.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::Session;
use notecraft_model::SectionNode;
use notecraft_storage::meta::override_data_dir;
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .map_err(|e| e.to_string())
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

fn onenote_notebook(tmp: &Path) -> (std::path::PathBuf, Session) {
    let nb = tmp.join("nb");
    fs::create_dir_all(nb.join("Work")).unwrap();
    fs::create_dir_all(nb.join("Home")).unwrap();
    for (rel, text) in [
        ("Work/Plan.md", "# Plan\n\nThe tent is green.\n"),
        ("Work/Notes.md", "# Notes\n\nSecond page.\n"),
        ("Home/List.md", "# List\n\nMilk and bread.\n"),
    ] {
        fs::write(nb.join(rel), text).unwrap();
    }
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
                out.push(format!(
                    "{}S {} #{:06X}",
                    "  ".repeat(depth),
                    s.name,
                    s.color
                ));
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

/// Every OneNote file of the notebook (not the hidden folders), by path, with its hash.
fn files(nb: &Path) -> BTreeMap<String, u64> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, u64>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let bytes = fs::read(&path).unwrap();
                let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                    (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
                });
                out.insert(rel, hash);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(nb, nb, &mut out);
    out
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

/// A state after a change: the tree as text and the files.
#[derive(Clone, Debug, PartialEq)]
struct State {
    tree: Vec<String>,
    files: BTreeMap<String, u64>,
}

fn state(nb: &Path, session: &Session) -> State {
    State {
        tree: tree(session),
        files: files(nb),
    }
}

fn diff(a: &State, b: &State) -> String {
    let mut out = String::new();
    for (k, v) in &a.files {
        match b.files.get(k) {
            None => out.push_str(&format!("missing {k}\n")),
            Some(w) if w != v => out.push_str(&format!("changed {k}\n")),
            _ => {}
        }
    }
    for k in b.files.keys() {
        if !a.files.contains_key(k) {
            out.push_str(&format!("extra {k}\n"));
        }
    }
    out
}

/// The files must be the ones of `want`, byte for byte. The exceptions are the steps that put a
/// page into a section again (undoing a delete, either way of a move between sections): the
/// page comes back with the same text, order, level, and OneNote identity, but the section file's
/// internal object ids are new, so the section files it touches may differ, and from then on
/// differ from the recorded ones (`diverged`).
fn check_files(label: &str, what: &str, want: &State, now: &State, diverged: &mut Vec<String>) {
    let may: &[&str] = match (label, what) {
        ("page.delete", "undoing") => &["Home.one"],
        ("page.move", _) => &["Home.one", "Work.one"],
        _ => &[],
    };
    let changed: Vec<String> = diff(want, now)
        .lines()
        .filter_map(|l| l.split_once(' ').map(|(_, f)| f.to_owned()))
        .filter(|f| !diverged.contains(f))
        .collect();
    for file in changed {
        assert!(
            may.contains(&file.as_str()),
            "{file} changed after {what} {label}"
        );
        diverged.push(file);
    }
}

#[test]
fn every_structure_change_undoes_and_redoes_through_the_files() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let notebook = session.notebooks()[0].id.clone();
    // The first time NoteCraft writes a table of contents it writes it in its own form (the
    // converter's differs by one GUID), so the baseline is taken after one change that is
    // made and deleted again. From then on every write is byte for byte reproducible.
    let warm = id_of(
        &run(
            &mut session,
            "section.new",
            json!({ "notebook": notebook, "name": "Warm up" }),
        )
        .unwrap(),
    );
    run(&mut session, "section.delete", json!({ "id": warm })).unwrap();
    run(
        &mut session,
        "history.recycle.empty",
        json!({ "confirm": true }),
    )
    .unwrap();
    let mut states = vec![state(&nb, &session)];
    let mut labels: Vec<&str> = vec![];

    let work = section_id(&session, "Work");
    let home = section_id(&session, "Home");

    // Pages: new, rename, indent, move to another section, delete.
    let budget = id_of(
        &run(
            &mut session,
            "page.new",
            json!({ "section": work, "title": "Budget" }),
        )
        .unwrap(),
    );
    states.push(state(&nb, &session));
    labels.push("page.new");

    let budget = id_of(
        &run(
            &mut session,
            "page.rename",
            json!({ "id": budget, "name": "Budget 2027" }),
        )
        .unwrap(),
    );
    states.push(state(&nb, &session));
    labels.push("page.rename");

    run(
        &mut session,
        "page.set_level",
        json!({ "id": budget, "level": 1 }),
    )
    .unwrap();
    states.push(state(&nb, &session));
    labels.push("page.set_level");

    let budget = id_of(
        &run(
            &mut session,
            "page.move",
            json!({ "id": budget, "section": home, "index": 0 }),
        )
        .unwrap(),
    );
    states.push(state(&nb, &session));
    labels.push("page.move");

    run(&mut session, "page.delete", json!({ "id": budget })).unwrap();
    states.push(state(&nb, &session));
    labels.push("page.delete");

    // Sections and groups: new, rename, color, group, move into it, delete section, delete group.
    let sec = id_of(
        &run(
            &mut session,
            "section.new",
            json!({ "notebook": notebook, "name": "Travel" }),
        )
        .unwrap(),
    );
    states.push(state(&nb, &session));
    labels.push("section.new");

    let sec = id_of(
        &run(
            &mut session,
            "section.rename",
            json!({ "id": sec, "name": "Trips" }),
        )
        .unwrap(),
    );
    states.push(state(&nb, &session));
    labels.push("section.rename");

    run(
        &mut session,
        "section.set_color",
        json!({ "id": sec, "color": "#CC3366" }),
    )
    .unwrap();
    states.push(state(&nb, &session));
    labels.push("section.set_color");

    let group = id_of(
        &run(
            &mut session,
            "section.group_new",
            json!({ "notebook": notebook, "name": "Archive" }),
        )
        .unwrap(),
    );
    states.push(state(&nb, &session));
    labels.push("section.group_new");

    let moved = id_of(
        &run(
            &mut session,
            "section.move",
            json!({ "id": sec, "parent": group, "index": 0 }),
        )
        .unwrap(),
    );
    states.push(state(&nb, &session));
    labels.push("section.move");

    run(&mut session, "section.delete", json!({ "id": moved })).unwrap();
    states.push(state(&nb, &session));
    labels.push("section.delete");

    run(&mut session, "section.delete", json!({ "id": group })).unwrap();
    states.push(state(&nb, &session));
    labels.push("group.delete");

    // The tree changed with every change.
    for pair in states.windows(2) {
        assert_ne!(
            pair[0].files, pair[1].files,
            "a change left the files as they were"
        );
    }

    let mut diverged: Vec<String> = Vec::new();
    // Undo all the way back: each step gives the state before the change, in memory and on disk.
    for k in (0..labels.len()).rev() {
        let label = run(&mut session, "edit.undo", Value::Null)
            .unwrap_or_else(|e| panic!("undo of {}: {e}", labels[k]));
        let _ = label;
        let now = state(&nb, &session);
        assert_eq!(now.tree, states[k].tree, "tree after undoing {}", labels[k]);
        check_files(labels[k], "undoing", &states[k], &now, &mut diverged);
        same_on_disk(&nb, &session);
    }
    assert_eq!(state(&nb, &session).tree, states[0].tree);

    // Redo all the way forward.
    for k in 0..labels.len() {
        run(&mut session, "edit.redo", Value::Null)
            .unwrap_or_else(|e| panic!("redo of {}: {e}", labels[k]));
        let now = state(&nb, &session);
        assert_eq!(
            now.tree,
            states[k + 1].tree,
            "tree after redoing {}",
            labels[k]
        );
        check_files(labels[k], "redoing", &states[k + 1], &now, &mut diverged);
        same_on_disk(&nb, &session);
    }

    // And back once more, from the redone state.
    for k in (0..labels.len()).rev() {
        run(&mut session, "edit.undo", Value::Null).unwrap();
        assert_eq!(
            tree(&session),
            states[k].tree,
            "second undo of {}",
            labels[k]
        );
    }
    same_on_disk(&nb, &session);
}

#[test]
fn undoing_a_delete_brings_the_page_back_with_its_text_from_the_bin() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let plan = page_id(&session, "Plan");
    run(&mut session, "page.delete", json!({ "id": plan })).unwrap();
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    assert_eq!(bin["items"].as_array().unwrap().len(), 1, "{bin}");

    run(&mut session, "edit.undo", Value::Null).unwrap();
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    assert!(bin["items"].as_array().unwrap().is_empty(), "{bin}");
    let mut again = open(&nb);
    let id = page_id(&again, "Plan");
    again.select_page_by_id(&id);
    again.load_current_page();
    assert!(again.page_text(&id).unwrap().contains("The tent is green."));

    // Redo deletes it again, and it is in the bin again.
    run(&mut session, "edit.redo", Value::Null).unwrap();
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    assert_eq!(bin["items"].as_array().unwrap().len(), 1, "{bin}");
}

#[test]
fn a_step_whose_bin_item_is_gone_is_dropped_and_the_notebook_stays_openable() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let plan = page_id(&session, "Plan");
    run(&mut session, "page.delete", json!({ "id": plan })).unwrap();
    let before = state(&nb, &session);
    run(
        &mut session,
        "history.recycle.empty",
        json!({ "confirm": true }),
    )
    .unwrap();
    // Nothing to put back: the step is dropped, not applied half way.
    assert!(run(&mut session, "edit.undo", Value::Null).is_err() || tree(&session) == before.tree);
    assert_eq!(files(&nb), before.files);
    same_on_disk(&nb, &session);
}

#[test]
fn a_restore_from_the_bin_is_an_undo_step_too() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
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
    assert!(tree(&session).iter().any(|l| l.contains("P Plan")));
    // Undo the restore: the page is deleted again. Undo that: it is back.
    run(&mut session, "edit.undo", Value::Null).unwrap();
    assert!(!tree(&session).iter().any(|l| l.contains("P Plan")));
    same_on_disk(&nb, &session);
    run(&mut session, "edit.undo", Value::Null).unwrap();
    assert!(tree(&session).iter().any(|l| l.contains("P Plan")));
    same_on_disk(&nb, &session);
}
