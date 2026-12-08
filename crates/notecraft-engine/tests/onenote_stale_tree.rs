//! The stale tree flaw in a notebook stored in OneNote format (docs/onenote-write.md section 23,
//! build_plan/05 PR 3.21 step c). The markdown store once wrote a page order or a section list
//! from a tree that was behind the folder (another session, the command line, or a file made by
//! another program had added something), and dropped what it did not know. These tests do the
//! same with `.one` and `.onetoc2` files: a second session (the app and the command line are two
//! sessions) changes the notebook, then the first, whose tree is stale, changes it too. Nothing
//! on disk may be lost.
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

fn onenote_notebook(tmp: &Path) -> std::path::PathBuf {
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
    nb
}

fn names(nodes: &[SectionNode], out: &mut Vec<String>) {
    for node in nodes {
        match node {
            SectionNode::Section(s) => {
                out.push(format!("S {}", s.name));
                out.extend(s.pages.iter().map(|p| format!("P {}/{}", s.name, p.title)));
            }
            SectionNode::Group(g) => {
                out.push(format!("G {}", g.name));
                names(&g.children, out);
            }
        }
    }
}

fn tree(session: &Session) -> Vec<String> {
    let mut out = Vec::new();
    for nb in session.notebooks() {
        names(&nb.sections, &mut out);
    }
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

fn id_of(value: &Value) -> String {
    value["id"].as_str().unwrap().to_owned()
}

fn has(tree: &[String], line: &str) -> bool {
    tree.iter().any(|l| l == line)
}

#[test]
fn a_page_added_by_another_session_is_kept_when_this_one_adds_a_page() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let mut app = open(&nb);
    let mut cli = open(&nb);

    let work = section_id(&cli, "Work");
    run(
        &mut cli,
        "page.new",
        json!({ "section": work, "title": "From the CLI" }),
    )
    .unwrap();

    // The app's tree is behind the file. Its change must not drop the CLI's page.
    let work = section_id(&app, "Work");
    run(
        &mut app,
        "page.new",
        json!({ "section": work, "title": "From the app" }),
    )
    .unwrap();

    let t = tree(&open(&nb));
    assert!(has(&t, "P Work/From the CLI"), "{t:?}");
    assert!(has(&t, "P Work/From the app"), "{t:?}");
    assert!(has(&t, "P Work/Plan"), "{t:?}");
    // And the app shows both too.
    let shown = tree(&app);
    assert!(has(&shown, "P Work/From the CLI"), "{shown:?}");
    assert!(has(&shown, "P Work/From the app"), "{shown:?}");
}

#[test]
fn a_page_deleted_or_moved_from_a_stale_tree_keeps_the_other_sessions_page() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let mut app = open(&nb);
    let mut cli = open(&nb);

    let work = section_id(&cli, "Work");
    run(
        &mut cli,
        "page.new",
        json!({ "section": work, "title": "From the CLI" }),
    )
    .unwrap();

    let plan = app.notebooks()[0]
        .all_sections()
        .into_iter()
        .flat_map(|s| s.pages.iter())
        .find(|p| p.title == "Plan")
        .map(|p| p.id.clone())
        .unwrap();
    run(
        &mut app,
        "page.rename",
        json!({ "id": plan, "name": "Plan B" }),
    )
    .unwrap();
    let t = tree(&open(&nb));
    assert!(has(&t, "P Work/From the CLI"), "{t:?}");
    assert!(has(&t, "P Work/Plan B"), "{t:?}");
    run(&mut app, "page.delete", json!({ "id": plan })).unwrap();
    let t = tree(&open(&nb));
    assert!(has(&t, "P Work/From the CLI"), "{t:?}");
    assert!(!has(&t, "P Work/Plan B"), "{t:?}");
    assert!(has(&t, "P Work/Notes"), "{t:?}");
}

#[test]
fn a_section_added_by_another_session_is_kept_when_this_one_adds_a_section() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let mut app = open(&nb);
    let mut cli = open(&nb);
    let notebook = app.notebooks()[0].id.clone();

    run(
        &mut cli,
        "section.new",
        json!({ "notebook": notebook, "name": "From the CLI" }),
    )
    .unwrap();
    run(
        &mut app,
        "section.new",
        json!({ "notebook": notebook, "name": "From the app" }),
    )
    .unwrap();

    let t = tree(&open(&nb));
    assert!(has(&t, "S From the CLI"), "{t:?}");
    assert!(has(&t, "S From the app"), "{t:?}");
    assert!(has(&t, "S Work") && has(&t, "S Home"), "{t:?}");
    assert!(nb.join("From the CLI.one").is_file());
    assert!(nb.join("From the app.one").is_file());
}

#[test]
fn a_group_and_a_rename_from_a_stale_tree_keep_the_other_sessions_section() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let mut app = open(&nb);
    let mut cli = open(&nb);
    let notebook = app.notebooks()[0].id.clone();

    run(
        &mut cli,
        "section.new",
        json!({ "notebook": notebook, "name": "From the CLI" }),
    )
    .unwrap();
    // Each of these writes the table of contents of the top folder from the app's tree.
    let group = id_of(
        &run(
            &mut app,
            "section.group_new",
            json!({ "notebook": notebook, "name": "Archive" }),
        )
        .unwrap(),
    );
    let work = section_id(&app, "Work");
    run(
        &mut app,
        "section.move",
        json!({ "id": work, "parent": group, "index": 0 }),
    )
    .unwrap();
    let home = section_id(&app, "Home");
    run(
        &mut app,
        "section.rename",
        json!({ "id": home, "name": "House" }),
    )
    .unwrap();
    let house = section_id(&app, "House");
    run(
        &mut app,
        "section.set_color",
        json!({ "id": house, "color": "#CC3366" }),
    )
    .unwrap();

    let t = tree(&open(&nb));
    assert!(has(&t, "S From the CLI"), "{t:?}");
    assert!(has(&t, "G Archive"), "{t:?}");
    assert!(has(&t, "S House"), "{t:?}");
    assert!(has(&t, "S Work"), "{t:?}");
    assert!(nb.join("From the CLI.one").is_file());
}

#[test]
fn a_section_file_added_by_another_program_is_not_dropped_by_a_table_of_contents_write() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let mut app = open(&nb);
    let notebook = app.notebooks()[0].id.clone();

    // Another program (OneNote) adds a section while the notebook is open: a new file, and its
    // entry in the table of contents. Here the file is a copy of Home.one with a table of
    // contents entry written by a second session.
    let mut other = open(&nb);
    run(
        &mut other,
        "section.new",
        json!({ "notebook": notebook, "name": "Added elsewhere" }),
    )
    .unwrap();
    // A file that no table of contents lists at all.
    fs::copy(nb.join("Home.one"), nb.join("Dropped in.one")).unwrap();

    run(
        &mut app,
        "section.new",
        json!({ "notebook": notebook, "name": "Mine" }),
    )
    .unwrap();
    let work = section_id(&app, "Work");
    run(
        &mut app,
        "section.rename",
        json!({ "id": work, "name": "Jobs" }),
    )
    .unwrap();

    assert!(nb.join("Added elsewhere.one").is_file());
    assert!(nb.join("Dropped in.one").is_file());
    let t = tree(&open(&nb));
    assert!(has(&t, "S Added elsewhere"), "{t:?}");
    // The file nobody listed is a section of its own. It is a copy of Home, so the display name
    // inside it says Home; OneNote names a section after its file, and so does NoteCraft when
    // the two disagree (docs/onenote-write.md 27).
    assert_eq!(t.iter().filter(|l| *l == "S Home").count(), 1, "{t:?}");
    assert!(has(&t, "S Dropped in"), "{t:?}");
    assert!(has(&t, "S Mine"), "{t:?}");
    assert!(has(&t, "S Jobs"), "{t:?}");
}

#[test]
fn a_section_file_changed_by_another_program_is_merged_not_overwritten() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let mut app = open(&nb);

    // Another session writes Work.one (OneNote saving a page would do the same to the file).
    let mut other = open(&nb);
    let work_other = section_id(&other, "Work");
    run(
        &mut other,
        "page.new",
        json!({ "section": work_other, "title": "Written elsewhere" }),
    )
    .unwrap();
    let before = fs::read(nb.join("Work.one")).unwrap();

    // The first session changes the order of its (stale) list: new, indent, move.
    let work = section_id(&app, "Work");
    run(
        &mut app,
        "page.new",
        json!({ "section": work, "title": "Mine" }),
    )
    .unwrap();
    let t = tree(&open(&nb));
    assert!(has(&t, "P Work/Written elsewhere"), "{t:?}");
    assert!(has(&t, "P Work/Mine"), "{t:?}");
    assert_ne!(fs::read(nb.join("Work.one")).unwrap(), before);
}

#[test]
fn a_section_deleted_by_another_session_is_not_brought_back_by_a_stale_table_of_contents_write() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = onenote_notebook(tmp.path());
    let mut app = open(&nb);
    let mut cli = open(&nb);
    let notebook = app.notebooks()[0].id.clone();

    let home = section_id(&cli, "Home");
    run(&mut cli, "section.delete", json!({ "id": home })).unwrap();
    // The app still lists Home. A table of contents write from its tree must not list a file
    // that is not there, and the deleted section stays in the Recycle Bin.
    run(
        &mut app,
        "section.new",
        json!({ "notebook": notebook, "name": "Mine" }),
    )
    .unwrap();
    let again = open(&nb);
    let t = tree(&again);
    assert!(has(&t, "S Mine"), "{t:?}");
    assert!(has(&t, "S Work"), "{t:?}");
    assert!(!has(&t, "S Home"), "{t:?}");
    let bin = notecraft_storage::trash::list_trash(&nb);
    assert_eq!(bin.len(), 1, "{bin:?}");
}
