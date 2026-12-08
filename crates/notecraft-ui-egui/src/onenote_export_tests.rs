//! Harness tests for PR 3.20: File > Export to OneNote files, File > Save As, the storage format
//! switch on File > Info with its question dialog, the status bar item, the question bar before
//! a page loses content, and the Draw tab being off in a notebook stored in OneNote format.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::{NodeT, Queryable};
use notecraft_engine::cmd::ids;

use crate::{AppShell, FilePicker};

const WINDOW: egui::Vec2 = egui::vec2(1400.0, 800.0);

#[derive(Debug, Default, Clone)]
struct Fake {
    folder: Option<String>,
    one: Option<String>,
    pkg: Option<String>,
}

impl FilePicker for Fake {
    fn pick_folder(&mut self, _title: &str) -> Option<String> {
        self.folder.clone()
    }
    fn pick_file(&mut self, _title: &str) -> Option<String> {
        None
    }
    fn save_onenote_section(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        self.one.clone()
    }
    fn save_onenote_package(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        self.pkg.clone()
    }
}

struct Setup {
    dir: tempfile::TempDir,
    harness: egui_kittest::Harness<'static, AppShell>,
}

/// A notebook folder `nb` with one section of two pages, opened through the picker. The fake
/// picker answers the Open Notebook folder first and then `copy` for the other dialogs.
fn setup() -> Setup {
    let dir = tempfile::TempDir::new().unwrap();
    let notebook = dir.path().join("nb");
    std::fs::create_dir_all(notebook.join("Notes")).unwrap();
    std::fs::write(
        notebook.join("Notes/First.md"),
        "# First\n\nHello export.\n",
    )
    .unwrap();
    std::fs::write(
        notebook.join("Notes/Second.md"),
        "# Second\n\nMore words.\n",
    )
    .unwrap();
    let fake = Fake {
        folder: Some(notebook.to_string_lossy().into_owned()),
        one: Some(dir.path().join("Notes.one").to_string_lossy().into_owned()),
        pkg: Some(dir.path().join("nb.onepkg").to_string_lossy().into_owned()),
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
    Setup { dir, harness }
}

fn toasts(s: &Setup) -> Vec<String> {
    s.harness
        .state()
        .toasts()
        .texts()
        .map(str::to_owned)
        .collect()
}

fn open_page(s: &mut Setup, item: notecraft_engine::cmd::CommandId) {
    s.harness.state_mut().ribbon_mut().open_backstage_on(item);
    s.harness.run_steps(4);
}

/// Switch the notebook to OneNote format through File > Info and its question.
fn convert(s: &mut Setup) {
    open_page(s, ids::FILE_INFO);
    s.harness.get_by_label("Convert to OneNote Format").click();
    s.harness.run_steps(4);
    // The question shows the report and waits for the answer.
    let _ = s.harness.get_by_label("Convert Notebook");
    s.harness.get_by_label("Convert").click();
    s.harness.run_steps(6);
}

#[test]
fn the_export_page_exports_a_section_and_a_package_as_onenote_files() {
    let mut s = setup();
    open_page(&mut s, ids::FILE_EXPORT);
    let _ = s.harness.get_by_label("Export Notebook as OneNote Folder");
    // The Export page scrolls; bring the item into view first.
    s.harness
        .get_by_label("Export Section as OneNote Section")
        .scroll_to_me();
    s.harness.run_steps(30);
    s.harness
        .get_by_label("Export Section as OneNote Section")
        .click();
    s.harness.run_steps(6);
    assert!(
        std::fs::metadata(s.dir.path().join("Notes.one"))
            .unwrap()
            .len()
            > 0
    );
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Saved 2 pages in 1 sections as OneNote files")),
        "{:?}",
        toasts(&s)
    );
    assert!(!s.harness.state().ribbon().backstage_open());

    open_page(&mut s, ids::FILE_EXPORT);
    s.harness
        .get_by_label("Export Notebook as OneNote Package")
        .scroll_to_me();
    s.harness.run_steps(30);
    s.harness
        .get_by_label("Export Notebook as OneNote Package")
        .click();
    s.harness.run_steps(6);
    assert!(s.dir.path().join("nb.onepkg").is_file());
}

#[test]
fn save_as_offers_each_format_and_writes_a_copy() {
    let mut s = setup();
    open_page(&mut s, ids::FILE_SAVE_AS);
    let _ = s.harness.get_by_label("Markdown Notebook Folder");
    let _ = s.harness.get_by_label("OneNote Section (.one)");
    let _ = s.harness.get_by_label("OneNote Package (.onepkg)");
    let _ = s.harness.get_by_label("OneNote Notebook Folder");
    s.harness.get_by_label("OneNote Package (.onepkg)").click();
    s.harness.run_steps(6);
    assert!(s.dir.path().join("nb.onepkg").is_file());
    // The notebook shown stays a Markdown folder.
    assert!(!s.harness.state().session().current_is_onenote());
}

#[test]
fn the_info_page_switches_the_format_after_a_question_and_the_status_bar_says_so() {
    let mut s = setup();
    open_page(&mut s, ids::FILE_INFO);
    let _ = s.harness.get_by_label("Storage format");
    // Cancel leaves the notebook as it is.
    s.harness.get_by_label("Convert to OneNote Format").click();
    s.harness.run_steps(4);
    s.harness.get_by_label("Cancel").click();
    s.harness.run_steps(4);
    assert!(!s.harness.state().session().current_is_onenote());
    assert!(s.dir.path().join("nb/Notes/First.md").is_file());

    convert(&mut s);
    assert!(s.harness.state().session().current_is_onenote());
    assert!(s.dir.path().join("nb/Notes.one").is_file());
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Converted the notebook to onenote format")),
        "{:?}",
        toasts(&s)
    );
    s.harness.run_steps(4);
    let _ = s.harness.get_by_label("OneNote format");
}

#[test]
fn the_draw_tab_works_in_onenote_format() {
    let mut s = setup();
    convert(&mut s);
    s.harness.run_steps(4);
    s.harness.get_by_label("Draw").click();
    s.harness.run_steps(4);
    assert!(!s
        .harness
        .get_by_label("Eraser")
        .accesskit_node()
        .is_disabled());
    // The drawing commands run too.
    s.harness
        .state_mut()
        .run_command(ids::DRAW_ERASER.as_str(), serde_json::Value::Null)
        .unwrap()
        .unwrap();
}

#[test]
fn a_page_that_would_lose_content_asks_before_it_is_saved() {
    let mut s = setup();
    convert(&mut s);
    let page = s
        .harness
        .state()
        .session()
        .selection()
        .page
        .clone()
        .unwrap();
    s.harness.state_mut().dispatch(
        ids::NAV_PAGE_SELECT.as_str(),
        serde_json::json!({ "id": page }),
    );
    s.harness.run_steps(30);
    let text = s
        .harness
        .state()
        .session()
        .page_text(&page)
        .unwrap()
        .to_owned();
    let at = text.find("```notecraft-canvas").unwrap_or(text.len());
    // An HTML block has no OneNote form: the page would lose it.
    assert!(s
        .harness
        .state_mut()
        .session_mut_for_tests()
        .edit_page_text(&page, at, 0, "<div>raw</div>\n\n", false));
    let outcome = s
        .harness
        .state_mut()
        .session_mut_for_tests()
        .save_page(&page);
    assert_eq!(
        outcome,
        notecraft_engine::session::SaveOutcome::NeedsConfirm
    );
    s.harness.run_steps(4);
    let _ = s.harness.get_by_label("Keep editing");
    s.harness.get_by_label("Save anyway").click();
    s.harness.run_steps(6);
    assert!(!s.harness.state().session().is_page_dirty(&page));
    assert!(s.harness.query_by_label("Keep editing").is_none());
}
