//! Harness tests for the Notebook Properties dialog: opened from File > Info and from the
//! notebook's context command, name and color changes with OK and Cancel, Open Folder, the
//! storage format row with Convert, and the report dialog after a conversion.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use egui_kittest::kittest::Queryable;
use notecraft_engine::cmd::ids;

use crate::{AppShell, FilePicker};

const WINDOW: egui::Vec2 = egui::vec2(1400.0, 800.0);

#[derive(Debug, Clone)]
struct Fake {
    folder: String,
    opened: Arc<Mutex<Vec<String>>>,
}

impl FilePicker for Fake {
    fn pick_folder(&mut self, _title: &str) -> Option<String> {
        Some(self.folder.clone())
    }
    fn pick_file(&mut self, _title: &str) -> Option<String> {
        None
    }
    fn open_in_default_app(&mut self, path: &str) -> bool {
        self.opened.lock().unwrap().push(path.to_owned());
        true
    }
}

struct Setup {
    dir: tempfile::TempDir,
    opened: Arc<Mutex<Vec<String>>>,
    harness: egui_kittest::Harness<'static, AppShell>,
}

fn setup() -> Setup {
    let dir = tempfile::TempDir::new().unwrap();
    let notebook = dir.path().join("nb");
    std::fs::create_dir_all(notebook.join("Notes")).unwrap();
    std::fs::write(notebook.join("Notes/First.md"), "# First\n\nHello.\n").unwrap();
    let opened = Arc::new(Mutex::new(Vec::new()));
    let fake = Fake {
        folder: notebook.to_string_lossy().into_owned(),
        opened: opened.clone(),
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
        opened,
        harness,
    }
}

fn open_dialog(s: &mut Setup) {
    s.harness
        .state_mut()
        .ribbon_mut()
        .open_backstage_on(ids::FILE_INFO);
    s.harness.run_steps(4);
    s.harness.get_by_label("Notebook Properties...").click();
    s.harness.run_steps(4);
}

/// Type into the display name: click it first so it has focus when the text arrives.
fn type_name(s: &mut Setup, text: &str) {
    s.harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Display name")
        .click();
    s.harness.run_steps(2);
    s.harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Display name")
        .type_text(text);
    s.harness.run_steps(2);
}

fn notebook_name(s: &Setup) -> String {
    s.harness
        .state()
        .session()
        .current_notebook()
        .unwrap()
        .name
        .clone()
}

#[test]
fn the_info_page_opens_the_dialog_with_name_location_and_format() {
    let mut s = setup();
    open_dialog(&mut s);
    assert!(!s.harness.state().ribbon().backstage_open());
    let _ = s.harness.get_by_label("Display name");
    let _ = s.harness.get_by_label("Color");
    let _ = s.harness.get_by_label("Location");
    let _ = s.harness.get_by_label("Storage format");
    let _ = s.harness.get_by_label("A folder of Markdown pages.");
    let _ = s.harness.get_by_label("1 sections, 1 pages");
    let path = s.dir.path().join("nb").to_string_lossy().into_owned();
    let _ = s.harness.get_by_label(&path);
    let _ = s.harness.get_by_label("Convert to OneNote Format");
}

#[test]
fn the_command_opens_the_dialog_for_a_given_notebook() {
    let mut s = setup();
    let nb = s.harness.state().session().notebooks()[0].id.clone();
    assert!(s.harness.state_mut().dispatch(
        ids::FILE_NOTEBOOK_PROPERTIES.as_str(),
        serde_json::json!({ "id": nb })
    ));
    s.harness.run_steps(4);
    let _ = s.harness.get_by_label("Display name");
}

#[test]
fn ok_applies_a_new_name_and_color_and_cancel_changes_nothing() {
    let mut s = setup();
    let before = notebook_name(&s);
    open_dialog(&mut s);
    type_name(&mut s, " Two");
    s.harness.run_steps(2);
    s.harness.get_by_label("Cancel").click();
    s.harness.run_steps(4);
    assert_eq!(notebook_name(&s), before);
    assert!(s.harness.query_by_label("Display name").is_none());

    open_dialog(&mut s);
    type_name(&mut s, " Two");
    s.harness.run_steps(2);
    s.harness.get_by_label("Teal").click();
    s.harness.run_steps(2);
    s.harness.get_by_label("OK").click();
    s.harness.run_steps(6);
    assert!(notebook_name(&s).ends_with(" Two"), "{}", notebook_name(&s));
    assert_eq!(
        s.harness
            .state()
            .session()
            .current_notebook()
            .unwrap()
            .color,
        0x7CC4B8
    );
    // Both changes are in notebook.toml.
    let toml = std::fs::read_to_string(s.dir.path().join("nb/.notecraft/notebook.toml")).unwrap();
    assert!(toml.contains("Two"), "{toml}");
    assert!(toml.to_ascii_lowercase().contains("7cc4b8"), "{toml}");
}

#[test]
fn escape_closes_the_dialog_without_changes() {
    let mut s = setup();
    let before = notebook_name(&s);
    open_dialog(&mut s);
    type_name(&mut s, "x");
    s.harness.run_steps(2);
    s.harness.key_press(egui::Key::Escape);
    s.harness.run_steps(4);
    assert!(s.harness.query_by_label("Display name").is_none());
    assert_eq!(notebook_name(&s), before);
}

#[test]
fn open_folder_asks_the_system_to_show_the_notebook_folder() {
    let mut s = setup();
    open_dialog(&mut s);
    s.harness.get_by_label("Open Folder").click();
    s.harness.run_steps(4);
    let opened = s.opened.lock().unwrap().clone();
    assert_eq!(
        opened,
        vec![s.dir.path().join("nb").to_string_lossy().into_owned()]
    );
}

#[test]
fn convert_asks_first_then_switches_and_reports_with_a_report_page() {
    let mut s = setup();
    open_dialog(&mut s);
    s.harness.get_by_label("Convert to OneNote Format").click();
    s.harness.run_steps(4);
    // The properties dialog gives way to the question.
    assert!(s.harness.query_by_label("Display name").is_none());
    let _ = s.harness.get_by_label("Convert Notebook");
    assert!(!s.harness.state().session().current_is_onenote());
    s.harness.get_by_label("Convert").click();
    s.harness.run_steps(8);
    assert!(s.harness.state().session().current_is_onenote());
    // The report dialog names the backup, and the notebook has the report page.
    let _ = s.harness.get_by_label("Conversion Report");
    s.harness.get_by_label("Close").click();
    s.harness.run_steps(4);
    let names: Vec<String> = s
        .harness
        .state()
        .session()
        .current_notebook()
        .unwrap()
        .all_sections()
        .iter()
        .map(|sec| sec.name.clone())
        .collect();
    assert!(names.contains(&"Conversion report".to_owned()), "{names:?}");

    // In OneNote format the dialog offers the way back.
    open_dialog(&mut s);
    let _ = s.harness.get_by_label("Convert to Markdown Folder");
}

#[test]
fn the_notebook_context_menu_has_properties() {
    let mut s = setup();
    s.harness.get_by_label("nb").click_secondary();
    s.harness.run_steps(4);
    s.harness.get_by_label("Properties").click();
    s.harness.run_steps(4);
    let _ = s.harness.get_by_label("Display name");
}
