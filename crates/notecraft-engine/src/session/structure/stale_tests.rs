//! A page list is never written from a tree that is behind the folder (the hands-on report:
//! two headless sessions, the second opened from a stale index, dropped the first one's page
//! from `.section.toml`). The folder is the truth, so every write of the list merges in the
//! page files that are on disk.

use std::fs;
use std::path::Path;

use super::*;
use crate::open::{open_folder, open_folder_for_navigation};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A session over the notebook as `open_folder_for_navigation` reads it (from the index when
/// there is a usable one), the way a headless `run` or the desktop app opens it.
fn session_from_nav(dir: &Path) -> (Session, String) {
    let nav = open_folder_for_navigation(dir).unwrap();
    let id = nav.opened.notebook.id.clone();
    let mut session = Session::new();
    session.open_notebook(nav.opened.notebook);
    session.set_notebook_root(&id, dir);
    (session, id)
}

/// A session over the folder as it is read right now (it stays as it is when the folder
/// changes under it).
fn session_from_folder(dir: &Path) -> (Session, String) {
    let opened = open_folder(dir).unwrap();
    let id = opened.notebook.id.clone();
    let mut session = Session::new();
    session.open_notebook(opened.notebook);
    session.set_notebook_root(&id, dir);
    (session, id)
}

/// The files `.section.toml` of `section` lists, in order.
fn listed(dir: &Path, section: &str) -> Vec<String> {
    let (config, _) = read_section_config(&dir.join(section).join(".section.toml"));
    config.pages.into_iter().map(|p| p.file).collect()
}

/// The page titles the folder reader shows for `section`, in order.
fn shown(dir: &Path, section: &str) -> Vec<String> {
    open_folder(dir)
        .unwrap()
        .notebook
        .all_sections()
        .into_iter()
        .find(|s| s.name == section)
        .map(|s| s.pages.iter().map(|p| p.title.clone()).collect())
        .unwrap_or_default()
}

fn notebook_with_index() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    write(dir.path(), "S/A.md", "alpha");
    let db = notecraft_storage::index_path(dir.path());
    notecraft_storage::index::refresh_or_rebuild(dir.path(), &db).unwrap();
    dir
}

#[test]
fn two_sessions_from_a_stale_index_keep_each_others_pages() {
    // The exact report: index the notebook, then page.new "P7" in one session and page.new
    // "P8" in a second one. The index is never refreshed in between (a headless run has no
    // background thread), so the second session opens from rows that lack P7.
    let dir = notebook_with_index();
    let (mut first, nb) = session_from_nav(dir.path());
    first.create_page(&format!("{nb}/S"), Some("P7")).unwrap();
    drop(first);
    assert_eq!(listed(dir.path(), "S"), ["A.md", "P7.md"]);

    let (mut second, nb) = session_from_nav(dir.path());
    second.create_page(&format!("{nb}/S"), Some("P8")).unwrap();
    assert_eq!(listed(dir.path(), "S"), ["A.md", "P7.md", "P8.md"]);
    assert_eq!(shown(dir.path(), "S"), ["A", "P7", "P8"]);
    // The second session shows P7 too: its tree follows the folder, not the old index.
    let titles: Vec<String> = second
        .current_notebook()
        .unwrap()
        .section(&format!("{nb}/S"))
        .unwrap()
        .pages
        .iter()
        .map(|p| p.title.clone())
        .collect();
    assert_eq!(titles, ["A", "P7", "P8"]);
}

#[test]
fn opening_for_the_navigation_follows_the_folder_when_the_index_is_behind() {
    let dir = notebook_with_index();
    write(dir.path(), "S/Added outside.md", "new");
    write(dir.path(), "T/Other.md", "new section");
    fs::remove_file(dir.path().join("S/A.md")).unwrap();
    let nav = open_folder_for_navigation(dir.path()).unwrap();
    let names: Vec<String> = nav
        .opened
        .notebook
        .all_sections()
        .iter()
        .flat_map(|s| s.pages.iter().map(|p| format!("{}/{}", s.name, p.title)))
        .collect();
    assert_eq!(names, ["S/Added outside", "T/Other"]);
}

#[test]
fn a_current_index_is_still_used_for_the_tree_and_the_titles() {
    let dir = tempfile::TempDir::new().unwrap();
    write(dir.path(), "S/A.md", "alpha");
    let db = notecraft_storage::index_path(dir.path());
    let (mut index, _) = notecraft_storage::index::refresh_or_rebuild(dir.path(), &db).unwrap();
    // The title only the index knows (the background refresh reads it from the frontmatter).
    let id = format!("{}/S/A.md", open_folder(dir.path()).unwrap().notebook.id);
    index
        .set_frontmatter_titles(&[(id, Some("Shown title".to_owned()))])
        .unwrap();
    let nav = open_folder_for_navigation(dir.path()).unwrap();
    assert_eq!(
        nav.titles.values().map(String::as_str).collect::<Vec<_>>(),
        ["Shown title"]
    );
    let titles: Vec<&str> = nav
        .opened
        .notebook
        .all_sections()
        .iter()
        .flat_map(|s| s.pages.iter().map(|p| p.title.as_str()))
        .collect();
    assert_eq!(titles, ["Shown title"]);
}

#[test]
fn two_sessions_open_before_either_adds_a_page_keep_both() {
    let dir = notebook_with_index();
    let (mut one, nb) = session_from_folder(dir.path());
    let (mut two, _) = session_from_folder(dir.path());
    one.create_page(&format!("{nb}/S"), Some("From one"))
        .unwrap();
    // `two` still shows only A. Its edit must not drop the page `one` made.
    two.create_page(&format!("{nb}/S"), Some("From two"))
        .unwrap();
    assert_eq!(
        listed(dir.path(), "S"),
        ["A.md", "From one.md", "From two.md"]
    );
    assert!(dir.path().join("S/From one.md").is_file());
    // Undo in the second session puts back exactly what the folder held before its step,
    // which includes the first session's page.
    two.undo();
    assert_eq!(listed(dir.path(), "S"), ["A.md", "From one.md"]);
}

#[test]
fn a_page_file_added_outside_survives_every_kind_of_page_edit() {
    let dir = notebook_with_index();
    write(dir.path(), "S/B.md", "beta");
    let (mut s, nb) = session_from_folder(dir.path());
    let section = format!("{nb}/S");
    write(dir.path(), "S/Outside.md", "made in another editor");
    // A rename of A, a move inside the section, a level change, and a new page each rewrite
    // the list from the tree in memory, which has never heard of Outside.
    let renamed = s.rename_page(&format!("{nb}/S/A.md"), "Alpha").unwrap();
    assert!(listed(dir.path(), "S").contains(&"Outside.md".to_owned()));
    s.move_page_to(&format!("{nb}/S/B.md"), &section, 0)
        .unwrap();
    s.set_page_level(&renamed, 1).unwrap();
    s.create_page(&section, Some("New")).unwrap();
    let files = listed(dir.path(), "S");
    for want in ["Alpha.md", "B.md", "Outside.md", "New.md"] {
        assert!(files.contains(&want.to_owned()), "{want} in {files:?}");
    }
    assert_eq!(shown(dir.path(), "S").len(), 4);
}

#[test]
fn a_page_deleted_or_moved_in_the_step_is_not_brought_back() {
    let dir = notebook_with_index();
    write(dir.path(), "S/B.md", "beta");
    write(dir.path(), "S/C.md", "gamma");
    write(dir.path(), "T/D.md", "delta");
    let (mut s, nb) = session_from_folder(dir.path());
    s.delete_page(&format!("{nb}/S/B.md")).unwrap();
    assert!(!dir.path().join("S/B.md").exists());
    assert_eq!(listed(dir.path(), "S"), ["A.md", "C.md"]);
    s.move_page_to(&format!("{nb}/S/C.md"), &format!("{nb}/T"), 0)
        .unwrap();
    assert_eq!(listed(dir.path(), "S"), ["A.md"]);
    assert_eq!(listed(dir.path(), "T"), ["C.md", "D.md"]);
    // A rename does not list the old name beside the new one.
    s.rename_page(&format!("{nb}/S/A.md"), "Renamed").unwrap();
    assert_eq!(listed(dir.path(), "S"), ["Renamed.md"]);
}

#[test]
fn a_page_added_elsewhere_keeps_its_level_and_place_from_the_folders_list() {
    let dir = tempfile::TempDir::new().unwrap();
    write(dir.path(), "S/A.md", "alpha");
    write(dir.path(), "S/B.md", "beta");
    let (mut s, nb) = session_from_folder(dir.path());
    // Another program adds a subpage between A and B and lists it.
    write(dir.path(), "S/Sub.md", "child");
    write(
        dir.path(),
        "S/.section.toml",
        "pages = [\n  { file = \"A.md\", level = 0 },\n  { file = \"Sub.md\", level = 1 },\n  { file = \"B.md\", level = 0 },\n]\n",
    );
    s.create_page(&format!("{nb}/S"), Some("New")).unwrap();
    let (config, _) = read_section_config(&dir.path().join("S/.section.toml"));
    let listing: Vec<(String, u8)> = config
        .pages
        .into_iter()
        .map(|p| (p.file, p.level))
        .collect();
    assert_eq!(
        listing,
        [
            ("A.md".to_owned(), 0),
            ("Sub.md".to_owned(), 1),
            ("B.md".to_owned(), 0),
            ("New.md".to_owned(), 0),
        ]
    );
}

#[test]
fn an_unlisted_file_goes_last_in_name_order_and_other_files_are_not_pages() {
    let dir = tempfile::TempDir::new().unwrap();
    write(dir.path(), "S/A.md", "alpha");
    let (mut s, nb) = session_from_folder(dir.path());
    write(dir.path(), "S/zeta.md", "z");
    write(dir.path(), "S/Beta.notecraft", "b");
    write(dir.path(), "S/notes.txt", "not a page");
    write(dir.path(), "S/.hidden.md", "hidden");
    write(dir.path(), "S/attachments/pic.md", "an attachment");
    s.create_page(&format!("{nb}/S"), Some("New")).unwrap();
    assert_eq!(
        listed(dir.path(), "S"),
        ["A.md", "New.md", "Beta.notecraft", "zeta.md"]
    );
}

#[test]
fn a_section_added_elsewhere_keeps_its_place_in_the_order_file() {
    let dir = tempfile::TempDir::new().unwrap();
    write(dir.path(), "One/A.md", "a");
    let (mut s, nb) = session_from_folder(dir.path());
    write(dir.path(), "Outside/B.md", "b");
    s.create_section(&nb, None, Some("Two")).unwrap();
    let (config, _) = notecraft_storage::notebook_toml::read_notebook_config(
        &dir.path().join(".notecraft/notebook.toml"),
    );
    assert_eq!(config.sections, ["One", "Two", "Outside"]);
}
