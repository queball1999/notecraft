//! Harness tests for File > Export to PDF: the Export page offers a page and a section export,
//! the save dialog (a fake here) names the file, and the engine writes it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use egui_kittest::kittest::Queryable;
use notecraft_engine::cmd::ids;

use crate::{AppShell, FilePicker};

const WINDOW: egui::Vec2 = egui::vec2(1280.0, 800.0);

#[derive(Debug, Default, Clone)]
struct Fake {
    folder: Option<String>,
    save_to: Option<String>,
    asked: Arc<Mutex<Vec<(String, String)>>>,
}

impl FilePicker for Fake {
    fn pick_folder(&mut self, _title: &str) -> Option<String> {
        self.folder.clone()
    }
    fn pick_file(&mut self, _title: &str) -> Option<String> {
        None
    }
    fn save_pdf(&mut self, title: &str, file_name: &str) -> Option<String> {
        self.asked
            .lock()
            .unwrap()
            .push((title.to_owned(), file_name.to_owned()));
        self.save_to.clone()
    }
    fn save_html(&mut self, title: &str, file_name: &str) -> Option<String> {
        self.save_pdf(title, file_name)
    }
    fn save_zip(&mut self, title: &str, file_name: &str) -> Option<String> {
        self.save_pdf(title, file_name)
    }
}

struct Setup {
    dir: tempfile::TempDir,
    harness: egui_kittest::Harness<'static, AppShell>,
    asked: Arc<Mutex<Vec<(String, String)>>>,
}

fn setup(save: Option<&str>) -> Setup {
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
    let asked = Arc::new(Mutex::new(Vec::new()));
    let fake = Fake {
        folder: Some(notebook.to_string_lossy().into_owned()),
        save_to: save.map(|name| dir.path().join(name).to_string_lossy().into_owned()),
        asked: asked.clone(),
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
    Setup {
        dir,
        harness,
        asked,
    }
}

fn open_export_page(s: &mut Setup) {
    s.harness
        .state_mut()
        .ribbon_mut()
        .open_backstage_on(ids::FILE_EXPORT);
    s.harness.run_steps(4);
}

#[test]
fn the_export_page_offers_a_page_and_a_section_export() {
    let mut s = setup(None);
    open_export_page(&mut s);
    let _ = s.harness.get_by_label("Export Page");
    let _ = s.harness.get_by_label("Export Section");
    assert!(s.harness.query_by_label("Coming Soon").is_none());
}

#[test]
fn exporting_the_page_asks_for_a_file_and_writes_a_pdf() {
    let mut s = setup(Some("out.pdf"));
    open_export_page(&mut s);
    s.harness.get_by_label("Export Page").click();
    s.harness.run_steps(6);
    let target = s.dir.path().join("out.pdf");
    let bytes = std::fs::read(&target).expect("the pdf was written");
    assert!(bytes.starts_with(b"%PDF-"));
    // The dialog started with the page title as the file name, and the shell said what it did.
    let asked = s.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].1.ends_with(".pdf"), "{asked:?}");
    let toasts: Vec<String> = s
        .harness
        .state()
        .toasts()
        .texts()
        .map(str::to_owned)
        .collect();
    assert!(
        toasts
            .iter()
            .any(|t| t.starts_with("Saved 1 page as a PDF")),
        "{toasts:?}"
    );
    // The File page closes after the export.
    assert!(!s.harness.state().ribbon().backstage_open());
}

#[test]
fn exporting_the_section_writes_every_page() {
    let mut s = setup(Some("section.pdf"));
    open_export_page(&mut s);
    s.harness.get_by_label("Export Section").click();
    s.harness.run_steps(6);
    let bytes = std::fs::read(s.dir.path().join("section.pdf")).expect("the pdf was written");
    let doc = lopdf::Document::load_mem(&bytes).unwrap();
    assert_eq!(doc.get_pages().len(), 2);
    let toasts: Vec<String> = s
        .harness
        .state()
        .toasts()
        .texts()
        .map(str::to_owned)
        .collect();
    assert!(
        toasts
            .iter()
            .any(|t| t.starts_with("Saved 2 pages as a PDF")),
        "{toasts:?}"
    );
}

#[test]
fn canceling_the_save_dialog_writes_nothing() {
    let mut s = setup(None);
    open_export_page(&mut s);
    s.harness.get_by_label("Export Page").click();
    s.harness.run_steps(6);
    assert!(!s.dir.path().join("out.pdf").exists());
    assert!(s.harness.state().toasts().is_empty());
    // Still on the Export page.
    assert!(s.harness.state().ribbon().backstage_open());
}

fn toasts(s: &Setup) -> Vec<String> {
    s.harness
        .state()
        .toasts()
        .texts()
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_export_page_offers_html_and_zip_exports() {
    let mut s = setup(None);
    open_export_page(&mut s);
    let _ = s.harness.get_by_label("Export Page as HTML");
    let _ = s.harness.get_by_label("Export Section as HTML");
    let _ = s.harness.get_by_label("Export Notebook as Zip");
}

#[test]
fn exporting_a_section_as_html_writes_one_file() {
    let mut s = setup(Some("out.html"));
    open_export_page(&mut s);
    s.harness.get_by_label("Export Section as HTML").click();
    s.harness.run_steps(6);
    let html = std::fs::read_to_string(s.dir.path().join("out.html")).expect("html written");
    assert!(html.contains("Hello export."));
    assert!(html.contains("More words."));
    let asked = s.asked.lock().unwrap().clone();
    assert!(asked[0].1.ends_with(".html"), "{asked:?}");
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Saved 2 pages as an HTML file")),
        "{:?}",
        toasts(&s)
    );
    assert!(!s.harness.state().ribbon().backstage_open());
}

#[test]
fn exporting_the_notebook_as_zip_writes_the_folder() {
    let mut s = setup(Some("nb.zip"));
    open_export_page(&mut s);
    s.harness.get_by_label("Export Notebook as Zip").click();
    s.harness.run_steps(6);
    let file = std::fs::File::open(s.dir.path().join("nb.zip")).expect("zip written");
    let archive = zip::ZipArchive::new(file).unwrap();
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect();
    assert!(
        names.iter().any(|n| n.ends_with("Notes/First.md")),
        "{names:?}"
    );
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Saved the notebook")),
        "{:?}",
        toasts(&s)
    );
}

#[test]
fn canceling_the_html_dialog_writes_nothing() {
    let mut s = setup(None);
    open_export_page(&mut s);
    s.harness.get_by_label("Export Page as HTML").click();
    s.harness.run_steps(6);
    assert!(s.harness.state().toasts().is_empty());
    assert!(s.harness.state().ribbon().backstage_open());
}
