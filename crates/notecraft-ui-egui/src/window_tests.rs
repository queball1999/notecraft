//! Harness tests for notecraft:// links on the canvas, Copy Link to Page, the pasted link bar,
//! and View > New Window (the second window is drawn inside the harness window, as egui does
//! where it cannot open native windows).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::Queryable;
use notecraft_engine::cmd::Value;
use serde_json::json;

use crate::{AppShell, FilePicker};

const WINDOW: egui::Vec2 = egui::vec2(1280.0, 800.0);
const URL_TO_B: &str = "notecraft://open?notebook=nb_one&page=pg_BEE";

#[derive(Debug, Default, Clone)]
struct Fake {
    folder: Option<String>,
}

impl FilePicker for Fake {
    fn pick_folder(&mut self, _title: &str) -> Option<String> {
        self.folder.clone()
    }
    fn pick_file(&mut self, _title: &str) -> Option<String> {
        None
    }
}

struct Setup {
    _dir: tempfile::TempDir,
    harness: egui_kittest::Harness<'static, AppShell>,
}

/// Notebook "nb_one" with pages Notes/A.md and Notes/B.md (id `pg_BEE`); A is shown.
fn setup(a_text: &str) -> Setup {
    let dir = tempfile::TempDir::new().unwrap();
    for (rel, text) in [
        (
            ".notecraft/notebook.toml",
            "id = \"nb_one\"\nname = \"One\"\n",
        ),
        ("Notes/A.md", a_text),
        (
            "Notes/B.md",
            "---\nnotecraft:\n  id: pg_BEE\n---\nthe bee page\n",
        ),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let fake = Fake {
        folder: Some(dir.path().to_string_lossy().into_owned()),
    };
    let shell = AppShell::empty().with_picker(Box::new(fake));
    let mut harness = egui_kittest::Harness::builder()
        .with_size(WINDOW)
        .build_ui_state(
            |ui, shell: &mut AppShell| {
                shell.logic(ui.ctx());
                shell.ui(ui);
            },
            shell,
        );
    harness.run();
    harness.get_by_label("Open Notebook").click();
    harness.run();
    let mut s = Setup { _dir: dir, harness };
    select(&mut s, "Notes/A.md");
    s
}

fn select(s: &mut Setup, path: &str) {
    s.harness
        .state_mut()
        .dispatch("nav.page.select", json!({ "id": format!("nb_one/{path}") }));
    s.harness.run_steps(8);
}

fn dispatch(s: &mut Setup, id: &str, args: Value) -> bool {
    let ok = s.harness.state_mut().dispatch(id, args);
    s.harness.run_steps(4);
    ok
}

fn current(s: &Setup) -> String {
    s.harness
        .state()
        .session()
        .selection()
        .page
        .clone()
        .unwrap_or_default()
}

fn toasts_text(s: &Setup) -> String {
    format!("{:?}", s.harness.state().toasts())
}

fn click_page(s: &mut Setup, x: f32, y: f32) {
    let at = s.harness.get_by_label("Canvas").rect().min + egui::vec2(x, y);
    s.harness.hover_at(at);
    s.harness.step();
    s.harness.drag_at(at);
    s.harness.step();
    s.harness.drop_at(at);
    s.harness.step();
    s.harness.step();
}

/// The first line of text starts at the top left of the text column: x 48, y 124.
const ON_FIRST_WORD: (f32, f32) = (62.0, 134.0);

#[test]
fn clicking_a_written_notecraft_link_opens_its_page() {
    let mut s = setup(&format!("{URL_TO_B} and more\n"));
    click_page(&mut s, ON_FIRST_WORD.0, ON_FIRST_WORD.1);
    assert_eq!(current(&s), "nb_one/Notes/B.md");
}

#[test]
fn clicking_a_markdown_link_to_an_unknown_notebook_says_so_in_a_toast() {
    let mut s = setup("[go](notecraft://open?notebook=nb_other&page=pg_X) now\n");
    click_page(&mut s, ON_FIRST_WORD.0, ON_FIRST_WORD.1);
    assert_eq!(current(&s), "nb_one/Notes/A.md");
    let toasts = toasts_text(&s);
    assert!(toasts.contains("does not know that notebook"), "{toasts}");
}

#[test]
fn copy_link_to_page_puts_the_url_on_the_clipboard_and_says_so() {
    let mut s = setup("plain\n");
    assert!(dispatch(
        &mut s,
        "page.copy_link",
        json!({ "id": "nb_one/Notes/B.md" })
    ));
    let toasts = toasts_text(&s);
    assert!(toasts.contains("Copied a link to the page"), "{toasts}");
}

#[test]
fn the_copied_text_is_the_link() {
    let mut s = setup("plain\n");
    // Before the next frame hands it to the clipboard.
    assert!(s
        .harness
        .state_mut()
        .dispatch("page.copy_link", json!({ "id": "nb_one/Notes/B.md" })));
    assert_eq!(s.harness.state().pending_copy(), Some(URL_TO_B));
}

#[test]
fn the_page_context_menu_offers_copy_link_to_page() {
    let mut s = setup("plain\n");
    // Open the context menu of the page row of B in the page list.
    s.harness.get_by_label("B").click_secondary();
    s.harness.run_steps(4);
    s.harness.get_by_label("Copy Link to Page").click();
    s.harness.run_steps(4);
    let toasts = toasts_text(&s);
    assert!(toasts.contains("Copied a link to the page"), "{toasts}");
}

#[test]
fn pasting_a_link_to_a_page_of_the_notebook_shows_the_bar_and_the_button_converts() {
    let mut s = setup("Start ");
    dispatch(&mut s, "text.set_caret", json!({ "at": 6 }));
    dispatch(&mut s, "edit.paste", json!({ "text": URL_TO_B }));
    let message = "This is a link to a page in this notebook. Make it a page link?";
    s.harness.get_by_label(message);
    s.harness.get_by_label("Keep as link");
    s.harness.get_by_label("Make page link").click();
    s.harness.run_steps(4);
    let text = s
        .harness
        .state()
        .session()
        .current_page_source()
        .map(|p| p.text.to_owned())
        .unwrap_or_default();
    assert_eq!(text, "Start [[B]]");
    assert!(s.harness.query_by_label(message).is_none());
}

#[test]
fn new_window_opens_a_second_window_that_closes_without_quitting() {
    let mut s = setup("plain\n");
    assert_eq!(s.harness.get_all_by_label("Canvas").count(), 1);
    assert!(dispatch(&mut s, "view.new_window", Value::Null));
    s.harness.run_steps(4);
    assert_eq!(s.harness.state().session().windows().len(), 1);
    assert_eq!(s.harness.get_all_by_label("Canvas").count(), 2);
    s.harness.get_by_label("Close Window").click();
    s.harness.run_steps(4);
    assert!(s.harness.state().session().windows().is_empty());
    assert_eq!(s.harness.get_all_by_label("Canvas").count(), 1);
    assert_eq!(current(&s), "nb_one/Notes/A.md");
}

#[test]
fn the_new_window_shows_its_own_page_while_the_main_window_stays() {
    let mut s = setup("alpha\n");
    assert!(dispatch(
        &mut s,
        "view.new_window",
        json!({ "page": "nb_one/Notes/B.md" })
    ));
    s.harness.run_steps(6);
    assert_eq!(current(&s), "nb_one/Notes/A.md");
    let shown = s.harness.state().session().windows()[0]
        .selection
        .page
        .clone();
    assert_eq!(shown.as_deref(), Some("nb_one/Notes/B.md"));
    // The window loaded its own page text from disk.
    assert!(s
        .harness
        .state()
        .session()
        .page_text("nb_one/Notes/B.md")
        .is_some_and(|t| t.contains("the bee page")));
}
