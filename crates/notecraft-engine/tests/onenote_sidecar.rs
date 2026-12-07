//! NoteCraft's own data of a notebook stored in OneNote format lives outside the notebook folder
//! (docs/onenote-write.md section 21): no `.notecraft` folder is made or left, one marker file
//! stays, and the Recycle Bin, search, and history work from the data folder. Every test injects
//! its own data folder; the real user folder is never touched.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_engine::cmd::Registry;
use notecraft_engine::onenote_ops::{read_folder_toc, write_folder_toc, TocEntry};
use notecraft_engine::session::{SaveOutcome, Session};
use notecraft_storage::meta::{
    marker_path, meta_dir, new_uuid, override_data_dir, read_marker, sidecar_dir, write_marker,
};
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

/// Open `dir`; the warnings of the open come back with the session.
fn open(dir: &Path) -> (Session, Vec<String>) {
    let mut session = Session::new();
    let out = run(
        &mut session,
        "file.open_notebook",
        json!({ "path": dir.to_string_lossy() }),
    )
    .unwrap();
    let warnings = out["warnings"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(|t| t.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    (session, warnings)
}

fn convert(session: &mut Session, to: &str) -> Value {
    run(
        session,
        "notebook.convert",
        json!({ "to": to, "yes": true }),
    )
    .unwrap()
}

/// A notebook converted through the engine to OneNote format.
fn onenote_notebook(tmp: &Path) -> (PathBuf, Session) {
    let nb = tmp.join("nb");
    markdown_notebook(&nb);
    let (mut session, _) = open(&nb);
    convert(&mut session, "onenote");
    (nb, session)
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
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

fn section_names(session: &Session) -> Vec<String> {
    let mut v: Vec<String> = session.notebooks()[0]
        .all_sections()
        .into_iter()
        .map(|s| s.name.clone())
        .collect();
    v.sort();
    v
}

fn group_names(session: &Session) -> Vec<String> {
    session.notebooks()[0]
        .sections
        .iter()
        .filter_map(|n| match n {
            notecraft_model::SectionNode::Group(g) => Some(g.name.clone()),
            notecraft_model::SectionNode::Section(_) => None,
        })
        .collect()
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn toc_names(nb: &Path) -> Vec<String> {
    read_folder_toc(nb, "")
        .map(|(_, t)| t.sections.into_iter().map(|s| s.file_name).collect())
        .unwrap_or_default()
}

#[test]
fn a_conversion_makes_no_notecraft_folder_and_only_one_marker_file() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, session) = onenote_notebook(tmp.path());

    let top = names(&nb);
    assert!(!top.iter().any(|n| n.starts_with('.')), "{top:?}");
    assert!(top.contains(&"notecraft.toml".to_owned()), "{top:?}");
    assert!(top.contains(&"Work.one".to_owned()), "{top:?}");
    // The table of contents lists the sections and nothing else.
    let toc = toc_names(&nb);
    assert!(toc.iter().all(|n| !n.starts_with('.')), "{toc:?}");
    // No folder inside the notebook is NoteCraft's.
    for entry in walk(&nb) {
        assert!(!entry.contains(".notecraft"), "{entry}");
    }
    // The marker says what the notebook is, and the data is in the data folder.
    let text = fs::read_to_string(marker_path(&nb)).unwrap();
    assert!(text.contains("storage = \"onenote\"") && text.contains("format = 2"));
    let marker = read_marker(&nb).unwrap();
    let side = sidecar_dir(&marker.uuid);
    assert_eq!(side, meta_dir(&nb));
    assert!(side.starts_with(data.path()));
    assert!(side.join("notebook.toml").is_file());
    let kept: Vec<String> = names(&side.join("history/convert"));
    assert!(kept.iter().any(|n| n.starts_with("markdown-")), "{kept:?}");
    assert_eq!(
        section_names(&session),
        vec!["Conversion report", "Home", "Work"]
    );
}

fn walk(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        out.push(name.clone());
        if entry.file_type().unwrap().is_dir() {
            for inner in walk(&entry.path()) {
                out.push(format!("{name}/{inner}"));
            }
        }
    }
    out
}

#[test]
fn the_recycle_bin_search_and_history_work_from_the_data_folder() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let side = meta_dir(&nb);

    // Search: the index is rebuilt in the data folder.
    let found = run(&mut session, "search.run", json!({ "query": "tent" })).unwrap();
    assert_eq!(found["count"], json!(1), "{found}");
    assert!(notecraft_storage::index_path(&nb).starts_with(data.path()));
    assert!(side.join("index.sqlite").is_file());

    // History: saving a page keeps a copy of the section file it replaces.
    let notes = page_id(&session, "Notes");
    session.select_page_by_id(&notes);
    session.load_current_page();
    let text = session.page_text(&notes).unwrap().to_owned();
    let at = text.find("```notecraft-canvas").unwrap_or(text.len());
    assert!(session.edit_page_text(&notes, at, 0, "More.\n\n", false));
    assert_eq!(session.save_page(&notes), SaveOutcome::Saved);
    assert!(
        fs::read_dir(side.join("history/sections"))
            .map(|d| d.count() > 0)
            .unwrap_or(false),
        "a copy of the replaced section file is kept"
    );

    // The Recycle Bin: a deleted page waits in the data folder and comes back.
    let plan = page_id(&session, "Plan");
    run(&mut session, "page.delete", json!({ "id": plan })).unwrap();
    assert!(side.join("trash").is_dir());
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    let items = bin["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{bin}");
    let slot = items[0]["slot"].as_str().unwrap().to_owned();
    assert!(side.join("trash").join(&slot).is_dir());
    run(
        &mut session,
        "history.recycle.restore",
        json!({ "slot": slot }),
    )
    .unwrap();
    let bin = run(&mut session, "history.recycle_bin", Value::Null).unwrap();
    assert!(bin["items"].as_array().unwrap().is_empty(), "{bin}");
    for entry in walk(&nb) {
        assert!(!entry.contains(".notecraft"), "{entry}");
    }
}

#[test]
fn converting_back_restores_the_notecraft_folder() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let side = meta_dir(&nb);
    let back = convert(&mut session, "markdown");
    assert_eq!(back["converted"], json!(true));
    assert!(nb.join(".notecraft/notebook.toml").is_file());
    assert!(!marker_path(&nb).exists());
    assert!(!side.exists(), "the data folder of the notebook is gone");
    // The markdown backup of the first conversion and the OneNote files kept aside are here.
    let kept = names(&nb.join(".notecraft/history/convert"));
    assert!(kept.iter().any(|n| n.starts_with("markdown-")), "{kept:?}");
    assert!(kept.iter().any(|n| n.starts_with("onenote-")), "{kept:?}");
    assert!(nb.join("Work/Plan.md").is_file() || !names(&nb.join("Work")).is_empty());
    // And it can go to OneNote format again, with no `.notecraft` left.
    let (mut again, _) = open(&nb);
    convert(&mut again, "onenote");
    assert!(!nb.join(".notecraft").exists());
    assert!(marker_path(&nb).is_file());
}

/// Turn a converted notebook into the older layout: `.notecraft` inside, with the table of
/// contents files OneNote wrote into it, and listed in the notebook's table of contents.
fn make_old_layout(nb: &Path) {
    let side = meta_dir(nb);
    let old = nb.join(".notecraft");
    copy_dir(&side, &old);
    fs::remove_file(old.join("location.toml")).unwrap();
    fs::remove_file(marker_path(nb)).unwrap();
    fs::remove_dir_all(&side).unwrap();
    let toc_bytes = fs::read(read_folder_toc(nb, "").unwrap().0).unwrap();
    fs::write(old.join("Open Notebook.onetoc2"), &toc_bytes).unwrap();
    fs::create_dir_all(old.join("history/convert")).unwrap();
    fs::write(old.join("history/Open Notebook.onetoc2"), &toc_bytes).unwrap();
    fs::write(
        old.join("history/convert/Open Notebook.onetoc2"),
        &toc_bytes,
    )
    .unwrap();
    write_folder_toc(
        nb,
        "",
        &[TocEntry {
            file_name: ".notecraft".to_owned(),
            guid: None,
            color: None,
        }],
        &[],
    )
    .unwrap();
}

#[test]
fn an_old_layout_is_moved_out_when_the_notebook_is_opened() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, session) = onenote_notebook(tmp.path());
    drop(session);
    make_old_layout(&nb);
    assert!(toc_names(&nb).iter().any(|n| n == ".notecraft"));
    assert!(!marker_path(&nb).exists());

    let (session, warnings) = open(&nb);
    // One message, and the notebook shows its sections and no group.
    let moved: Vec<&String> = warnings
        .iter()
        .filter(|w| w.contains(".notecraft"))
        .collect();
    assert_eq!(moved.len(), 1, "{warnings:?}");
    assert_eq!(
        section_names(&session),
        vec!["Conversion report", "Home", "Work"]
    );
    assert!(
        group_names(&session).is_empty(),
        "{:?}",
        group_names(&session)
    );
    // The folder is gone with the stray tables of contents, and the marker is there.
    assert!(!nb.join(".notecraft").exists());
    let marker = read_marker(&nb).expect("marker");
    let side = sidecar_dir(&marker.uuid);
    assert!(side.join("notebook.toml").is_file());
    assert!(side.join("history/convert").is_dir());
    for entry in walk(&side) {
        assert!(!entry.ends_with(".onetoc2"), "{entry}");
    }
    // The root table of contents no longer lists it.
    let toc = toc_names(&nb);
    assert!(toc.iter().all(|n| n != ".notecraft"), "{toc:?}");
    assert!(toc.iter().any(|n| n.starts_with("Work")), "{toc:?}");
    // The second open says nothing.
    let (_again, warnings) = open(&nb);
    assert!(
        warnings.iter().all(|w| !w.contains(".notecraft")),
        "{warnings:?}"
    );
}

#[test]
fn a_notebook_copied_from_another_computer_starts_a_fresh_sidecar() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    let elsewhere = tmp.path().join("copy");
    let uuid;
    {
        let data = tempfile::tempdir().unwrap();
        let _guard = override_data_dir(data.path());
        let (made, mut session) = onenote_notebook(tmp.path());
        assert_eq!(made, nb);
        let found = run(&mut session, "search.run", json!({ "query": "tent" })).unwrap();
        assert_eq!(found["count"], json!(1));
        uuid = read_marker(&nb).unwrap().uuid;
        copy_dir(&nb, &elsewhere);
    }
    // The other computer: a different data folder, which has never seen this uuid.
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    assert!(!sidecar_dir(&uuid).exists());
    let (mut session, warnings) = open(&elsewhere);
    assert!(
        warnings.iter().any(|w| w.contains("another computer")),
        "{warnings:?}"
    );
    assert_eq!(
        read_marker(&elsewhere).unwrap().uuid,
        uuid,
        "the uuid stays"
    );
    let side = sidecar_dir(&uuid);
    assert!(side.is_dir());
    assert!(!side.join("history").exists(), "an empty history");
    // The index is rebuilt on demand, and the notebook works.
    let found = run(&mut session, "search.run", json!({ "query": "tent" })).unwrap();
    assert_eq!(found["count"], json!(1), "{found}");
    assert!(side.join("index.sqlite").is_file());
    assert_eq!(
        section_names(&session),
        vec!["Conversion report", "Home", "Work"]
    );
    assert!(!elsewhere.join(".notecraft").exists());
}

#[test]
fn a_copy_on_the_same_computer_gets_its_own_uuid() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut first) = onenote_notebook(tmp.path());
    let uuid = read_marker(&nb).unwrap().uuid;
    let twin = tmp.path().join("twin");
    copy_dir(&nb, &twin);
    assert_eq!(read_marker(&twin).unwrap().uuid, uuid);

    let (mut second, warnings) = open(&twin);
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("copy of another notebook")),
        "{warnings:?}"
    );
    let twin_uuid = read_marker(&twin).unwrap().uuid;
    assert_ne!(twin_uuid, uuid);
    assert_eq!(
        read_marker(&nb).unwrap().uuid,
        uuid,
        "the first keeps its own"
    );
    assert_ne!(sidecar_dir(&twin_uuid), sidecar_dir(&uuid));
    // Their data is apart: deleting a page in the copy leaves the first one's Recycle Bin empty.
    let plan = page_id(&second, "Plan");
    run(&mut second, "page.delete", json!({ "id": plan })).unwrap();
    assert!(sidecar_dir(&twin_uuid).join("trash").is_dir());
    assert!(!sidecar_dir(&uuid).join("trash").exists());
    let bin = run(&mut first, "history.recycle_bin", Value::Null).unwrap();
    assert!(bin["items"].as_array().unwrap().is_empty(), "{bin}");
    // Opening the original again is quiet.
    let (_again, warnings) = open(&nb);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_hand_made_marker_cannot_point_outside_the_data_folder() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    fs::write(
        tmp.path().join("notecraft.toml"),
        "storage = \"onenote\"\nformat = 2\nuuid = \"../../etc\"\n",
    )
    .unwrap();
    assert!(read_marker(tmp.path()).is_none());
    assert_eq!(meta_dir(tmp.path()), tmp.path().join(".notecraft"));
    let fine = new_uuid();
    write_marker(tmp.path(), &fine).unwrap();
    assert_eq!(meta_dir(tmp.path()), sidecar_dir(&fine));
}

#[test]
fn dot_folders_and_the_recycle_bin_never_show_as_section_groups() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, session) = onenote_notebook(tmp.path());
    drop(session);
    let toc = fs::read(read_folder_toc(&nb, "").unwrap().0).unwrap();
    let section = fs::read(nb.join("Work.one")).unwrap();
    for dir in [".notecraft", ".hidden", "OneNote_RecycleBin"] {
        fs::create_dir_all(nb.join(dir)).unwrap();
        fs::write(nb.join(dir).join("Open Notebook.onetoc2"), &toc).unwrap();
        fs::write(nb.join(dir).join("Stray.one"), &section).unwrap();
    }
    let (session, _) = open(&nb);
    assert!(
        group_names(&session).is_empty(),
        "{:?}",
        group_names(&session)
    );
    assert_eq!(
        section_names(&session),
        vec!["Conversion report", "Home", "Work"]
    );
}
