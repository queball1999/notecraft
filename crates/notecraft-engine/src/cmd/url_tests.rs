//! notecraft:// links: copy link to page, opening a link, and the pasted link offer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::cmd::Registry;
use crate::recent::{RecentItem, RecentKind};
use crate::session::Session;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A notebook folder named `name` whose `notebook.toml` id is `id`.
fn notebook(dir: &Path, name: &str, id: &str, pages: &[(&str, &str)]) -> PathBuf {
    let root = dir.join(name);
    write(
        &root,
        ".notecraft/notebook.toml",
        &format!("id = \"{id}\"\nname = \"{name}\"\n"),
    );
    for (rel, text) in pages {
        write(&root, rel, text);
    }
    root
}

fn open_in(session: &mut Session, root: &Path) {
    let opened = crate::open::open_folder(root).unwrap();
    let id = opened.notebook.id.clone();
    session.open_notebook(opened.notebook);
    session.set_notebook_root(&id, root);
    session.load_current_page();
}

fn try_run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|out| out.value)
        .map_err(|err| err.to_string())
}

fn run(session: &mut Session, id: &str, args: Value) -> Value {
    try_run(session, id, args).unwrap_or_else(|err| panic!("{id}: {err}"))
}

fn page_id(session: &Session, suffix: &str) -> String {
    session
        .notebooks()
        .iter()
        .flat_map(|nb| nb.all_sections())
        .flat_map(|s| s.pages.iter())
        .find(|p| p.id.ends_with(suffix))
        .map(|p| p.id.clone())
        .unwrap_or_else(|| panic!("no page {suffix}"))
}

fn select(session: &mut Session, suffix: &str) {
    let id = page_id(session, suffix);
    run(session, "nav.page.select", json!({ "id": id }));
}

fn text(session: &Session, suffix: &str) -> String {
    session
        .page_text(&page_id(session, suffix))
        .unwrap_or_default()
        .to_owned()
}

fn url_of(value: &Value) -> String {
    value["url"].as_str().unwrap().to_owned()
}

#[test]
fn copy_link_gives_a_md_page_an_id_and_keeps_its_body() {
    let dir = tempfile::tempdir().unwrap();
    let root = notebook(
        dir.path(),
        "One",
        "nb_one",
        &[("Work/Plan.md", "# Plan\n\nBody text\n")],
    );
    let mut session = Session::new();
    open_in(&mut session, &root);
    let out = run(&mut session, "page.copy_link", json!({}));
    let url = url_of(&out);
    let on_disk = std::fs::read_to_string(root.join("Work/Plan.md")).unwrap();
    assert!(on_disk.starts_with("---\n"), "{on_disk}");
    assert!(on_disk.ends_with("# Plan\n\nBody text\n"), "{on_disk}");
    let id = on_disk
        .lines()
        .find_map(|l| l.trim().strip_prefix("id: "))
        .unwrap()
        .to_owned();
    assert!(id.starts_with("pg_"), "{id}");
    assert_eq!(url, format!("notecraft://open?notebook=nb_one&page={id}"));
    // The page stays a `.md` page and has no other keys added.
    assert!(!on_disk.contains("created:"), "{on_disk}");
    assert!(root.join("Work/Plan.md").is_file());
    // A second copy gives the same link and writes nothing more.
    let again = run(&mut session, "page.copy_link", json!({}));
    assert_eq!(url_of(&again), url);
    assert_eq!(
        std::fs::read_to_string(root.join("Work/Plan.md")).unwrap(),
        on_disk
    );
    assert!(!session.has_unsaved_changes());
}

#[test]
fn copy_link_on_a_notecraft_page_uses_the_first_save_stamps() {
    let dir = tempfile::tempdir().unwrap();
    let root = notebook(
        dir.path(),
        "One",
        "nb_one",
        &[("Work/Canvas.notecraft", "Hello\n")],
    );
    let mut session = Session::new();
    open_in(&mut session, &root);
    let url = url_of(&run(&mut session, "page.copy_link", json!({})));
    let on_disk = std::fs::read_to_string(root.join("Work/Canvas.notecraft")).unwrap();
    assert!(on_disk.contains("created:"), "{on_disk}");
    assert!(on_disk.contains("modified:"), "{on_disk}");
    let id = on_disk
        .lines()
        .find_map(|l| l.trim().strip_prefix("id: "))
        .unwrap();
    assert!(url.ends_with(&format!("&page={id}")), "{url}");
}

#[test]
fn copy_link_reaches_a_page_that_is_not_shown_or_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = notebook(
        dir.path(),
        "One",
        "nb_one",
        &[
            ("Work/A.md", "# A\n"),
            ("Work/B.md", "---\nnotecraft:\n  id: pg_FIXED\n---\n# B\n"),
        ],
    );
    let mut session = Session::new();
    open_in(&mut session, &root);
    let b = page_id(&session, "Work/B.md");
    let out = run(&mut session, "page.copy_link", json!({ "id": b }));
    assert_eq!(
        url_of(&out),
        "notecraft://open?notebook=nb_one&page=pg_FIXED"
    );
    // A page without an id that is not shown gets one too.
    let a = page_id(&session, "Work/A.md");
    let out = run(&mut session, "page.copy_link", json!({ "id": a }));
    assert!(url_of(&out).contains("&page=pg_"));
    assert!(std::fs::read_to_string(root.join("Work/A.md"))
        .unwrap()
        .starts_with("---\n"));
    assert!(try_run(&mut session, "page.copy_link", json!({ "id": "nope" })).is_err());
}

#[test]
fn copy_link_refuses_without_a_notebook_folder_or_for_a_loose_page() {
    let mut session = Session::new();
    session.set_notebooks(crate::mock::notebooks());
    let err = try_run(&mut session, "page.copy_link", json!({})).unwrap_err();
    assert!(err.contains("cannot make a link"), "{err}");
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Solo.md", "# Solo\n");
    let mut loose = Session::new();
    run(
        &mut loose,
        "file.open",
        json!({ "path": dir.path().join("Solo.md").to_str().unwrap() }),
    );
    let err = try_run(&mut loose, "page.copy_link", json!({})).unwrap_err();
    assert!(err.contains("outside a notebook"), "{err}");
}

/// Two notebooks on disk; only "One" is open. "Two" is in the recent list.
fn two_notebooks() -> (tempfile::TempDir, Session, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let one = notebook(dir.path(), "One", "nb_one", &[("Work/A.md", "# A\n")]);
    let two = notebook(
        dir.path(),
        "Two",
        "nb_two",
        &[
            (
                "Camp/Gear.md",
                "---\nnotecraft:\n  id: pg_GEAR\n---\n# Gear\n",
            ),
            ("Camp/Food.md", "# Food\n"),
        ],
    );
    let mut session = Session::new();
    open_in(&mut session, &one);
    session
        .recents_mut()
        .push(RecentItem::new(RecentKind::Notebook, two.to_str().unwrap()).unwrap());
    (dir, session, two)
}

#[test]
fn opening_a_link_to_a_recent_notebook_opens_it_and_shows_the_page() {
    let (_dir, mut session, _two) = two_notebooks();
    assert_eq!(session.notebooks().len(), 1);
    let out = run(
        &mut session,
        "link.open_url",
        json!({ "url": "notecraft://open?notebook=nb_two&page=pg_GEAR" }),
    );
    assert_eq!(out["opened_notebook"], true);
    assert_eq!(session.notebooks().len(), 2);
    let gear = page_id(&session, "Camp/Gear.md");
    assert_eq!(session.selection().page.as_deref(), Some(gear.as_str()));
    assert_eq!(session.selection().notebook.as_deref(), Some("nb_two"));
    assert!(session.page_text(&gear).unwrap().contains("# Gear"));
}

#[test]
fn a_recent_page_counts_for_its_notebook() {
    let dir = tempfile::tempdir().unwrap();
    let two = notebook(
        dir.path(),
        "Two",
        "nb_two",
        &[(
            "Camp/Gear.md",
            "---\nnotecraft:\n  id: pg_GEAR\n---\n# Gear\n",
        )],
    );
    let mut session = Session::new();
    session.recents_mut().push(
        RecentItem::new(RecentKind::Page, two.join("Camp/Gear.md").to_str().unwrap()).unwrap(),
    );
    let out = run(
        &mut session,
        "link.open_url",
        json!({ "url": "notecraft://open?notebook=nb_two&page=pg_GEAR" }),
    );
    assert_eq!(out["opened_notebook"], true);
    assert!(session
        .selection()
        .page
        .as_deref()
        .unwrap()
        .ends_with("Camp/Gear.md"));
}

#[test]
fn a_link_in_an_open_notebook_selects_the_page_without_the_index() {
    let (_dir, mut session, _two) = two_notebooks();
    run(
        &mut session,
        "link.open_url",
        json!({ "url": "notecraft://open?notebook=nb_two&page=pg_GEAR" }),
    );
    select(&mut session, "Work/A.md");
    let out = run(
        &mut session,
        "link.open_url",
        json!({ "url": "NoteCraft://open/?page=pg_GEAR&notebook=nb_two" }),
    );
    assert_eq!(out["opened_notebook"], false);
    assert!(session
        .selection()
        .page
        .as_deref()
        .unwrap()
        .ends_with("Camp/Gear.md"));
}

#[test]
fn a_link_finds_a_page_through_the_notebook_index() {
    let (_dir, mut session, two) = two_notebooks();
    let db = notecraft_storage::index_path(&two);
    let (mut index, _) = notecraft_storage::index::refresh_or_rebuild(&two, &db).unwrap();
    let pending = index.pages_needing_fm_id().unwrap();
    let ids: Vec<(String, Option<String>)> = pending
        .into_iter()
        .map(|(id, path)| {
            let text = std::fs::read_to_string(two.join(&path)).unwrap();
            let fm = notecraft_markdown::parse_frontmatter(&text)
                .and_then(|fm| fm.notecraft("id").map(str::to_owned))
                .unwrap_or_default();
            (id, Some(fm))
        })
        .collect();
    index.set_frontmatter_ids(&ids).unwrap();
    drop(index);
    let out = run(
        &mut session,
        "link.open_url",
        json!({ "url": "notecraft://open?notebook=nb_two&page=pg_GEAR" }),
    );
    assert_eq!(out["opened_notebook"], true);
    assert!(session
        .selection()
        .page
        .as_deref()
        .unwrap()
        .ends_with("Camp/Gear.md"));
}

#[test]
fn a_link_without_a_page_shows_the_notebook() {
    let (_dir, mut session, _two) = two_notebooks();
    let out = run(
        &mut session,
        "link.open_url",
        json!({ "url": "notecraft://open?notebook=nb_two" }),
    );
    assert_eq!(out["opened_notebook"], true);
    assert_eq!(session.selection().notebook.as_deref(), Some("nb_two"));
    assert!(session.selection().page.is_some());
}

#[test]
fn links_that_cannot_be_placed_say_why() {
    let (_dir, mut session, _two) = two_notebooks();
    let before = session.selection().clone();
    let bad = try_run(
        &mut session,
        "link.open_url",
        json!({ "url": "https://example.com" }),
    )
    .unwrap_err();
    assert!(bad.contains("not a NoteCraft link"), "{bad}");
    let unknown = try_run(
        &mut session,
        "link.open_url",
        json!({ "url": "notecraft://open?notebook=nb_nobody&page=pg_X" }),
    )
    .unwrap_err();
    assert!(unknown.contains("does not know that notebook"), "{unknown}");
    let missing = try_run(
        &mut session,
        "link.open_url",
        json!({ "url": "notecraft://open?notebook=nb_one&page=pg_GONE" }),
    )
    .unwrap_err();
    assert!(missing.contains("was not found"), "{missing}");
    assert_eq!(*session.selection(), before);
    // The recent notebook folder is gone: it is not found, and nothing opens.
    let (dir, mut session, two) = two_notebooks();
    std::fs::remove_dir_all(&two).unwrap();
    let gone = try_run(
        &mut session,
        "link.open_url",
        json!({ "url": "notecraft://open?notebook=nb_two&page=pg_GEAR" }),
    )
    .unwrap_err();
    assert!(gone.contains("does not know that notebook"), "{gone}");
    drop(dir);
}

/// Notebook "One" with pages A and B (B has an id), A shown.
fn paste_session() -> (tempfile::TempDir, Session, String) {
    let dir = tempfile::tempdir().unwrap();
    let one = notebook(
        dir.path(),
        "One",
        "nb_one",
        &[
            ("Work/A.md", "Start\n"),
            ("Work/B.md", "---\nnotecraft:\n  id: pg_BEE\n---\n# B\n"),
        ],
    );
    let mut session = Session::new();
    open_in(&mut session, &one);
    select(&mut session, "Work/A.md");
    (
        dir,
        session,
        "notecraft://open?notebook=nb_one&page=pg_BEE".to_owned(),
    )
}

#[test]
fn pasting_a_link_to_a_page_of_this_notebook_offers_a_page_link() {
    let (_dir, mut session, url) = paste_session();
    run(&mut session, "text.set_caret", json!({ "at": 6 }));
    run(&mut session, "edit.paste", json!({ "text": url }));
    assert_eq!(text(&session, "Work/A.md"), format!("Start\n{url}"));
    let offer = session.url_paste_offer().expect("an offer").clone();
    assert!(offer.target.ends_with("Work/B.md"));
    let out = run(&mut session, "links.convert_pasted_url", json!({}));
    assert_eq!(out["applied"], true);
    assert_eq!(text(&session, "Work/A.md"), "Start\n[[B]]");
    assert!(session.url_paste_offer().is_none());
    // One undo step puts the pasted text back.
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(text(&session, "Work/A.md"), format!("Start\n{url}"));
}

#[test]
fn the_offer_survives_the_first_save_that_adds_frontmatter() {
    let dir = tempfile::tempdir().unwrap();
    let one = notebook(
        dir.path(),
        "One",
        "nb_one",
        &[
            ("Work/A.notecraft", "Start\n"),
            ("Work/B.md", "---\nnotecraft:\n  id: pg_BEE\n---\n# B\n"),
        ],
    );
    let mut session = Session::new();
    open_in(&mut session, &one);
    select(&mut session, "Work/A.notecraft");
    let url = "notecraft://open?notebook=nb_one&page=pg_BEE";
    run(&mut session, "text.set_caret", json!({ "at": 6 }));
    run(&mut session, "edit.paste", json!({ "text": url }));
    assert!(session.url_paste_offer().is_some());
    let page = page_id(&session, "Work/A.notecraft");
    session.save_page(&page);
    assert!(text(&session, "Work/A.notecraft").starts_with("---\n"));
    assert!(session.url_paste_offer().is_some(), "frontmatter grew");
    run(&mut session, "links.convert_pasted_url", json!({}));
    assert!(text(&session, "Work/A.notecraft").contains("Start\n[[B]]"));
}

#[test]
fn other_pastes_offer_nothing() {
    let (_dir, mut session, url) = paste_session();
    run(&mut session, "text.set_caret", json!({ "at": 6 }));
    // Plain text, a link to another notebook, and a link to a page that is not there.
    for pasted in [
        "just words".to_owned(),
        "notecraft://open?notebook=nb_other&page=pg_BEE".to_owned(),
        "notecraft://open?notebook=nb_one&page=pg_NOPE".to_owned(),
        "notecraft://open?notebook=nb_one".to_owned(),
        format!("see {url} and more"),
    ] {
        run(&mut session, "edit.paste", json!({ "text": pasted }));
        assert!(session.url_paste_offer().is_none(), "{pasted}");
    }
    let out = run(&mut session, "links.convert_pasted_url", json!({}));
    assert_eq!(out["applied"], false);
}

#[test]
fn keeping_the_link_or_editing_it_ends_the_offer() {
    let (_dir, mut session, url) = paste_session();
    run(&mut session, "text.set_caret", json!({ "at": 6 }));
    run(&mut session, "edit.paste", json!({ "text": url }));
    assert!(session.url_paste_offer().is_some());
    assert_eq!(
        run(&mut session, "links.keep_pasted_url", json!({}))["applied"],
        true
    );
    assert!(session.url_paste_offer().is_none());
    assert_eq!(text(&session, "Work/A.md"), format!("Start\n{url}"));
    // Typing inside the pasted link ends the offer; converting then does nothing.
    run(&mut session, "edit.paste", json!({ "text": url }));
    assert!(session.url_paste_offer().is_some());
    run(&mut session, "text.set_caret", json!({ "at": 12 }));
    run(&mut session, "text.insert", json!({ "text": "x" }));
    assert!(session.url_paste_offer().is_none());
    assert_eq!(
        run(&mut session, "links.convert_pasted_url", json!({}))["applied"],
        false
    );
    // Changing page also ends it.
    run(&mut session, "text.set_caret", json!({ "at": 0 }));
    run(&mut session, "edit.paste", json!({ "text": url }));
    assert!(session.url_paste_offer().is_some());
    select(&mut session, "Work/B.md");
    assert!(session.url_paste_offer().is_none());
}

#[test]
fn a_bad_url_argument_is_an_error_not_a_panic() {
    let mut session = Session::new();
    for url in ["", "notecraft://", "notecraft://open?notebook=%ff", "\u{0}"] {
        assert!(try_run(&mut session, "link.open_url", json!({ "url": url })).is_err());
    }
    assert!(try_run(&mut session, "link.open_url", json!({})).is_err());
}
