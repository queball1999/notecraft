//! Harness tests for PR 3.21 step e (first half): File > Export has the three Markdown items,
//! and File > Save As > Markdown writes a Markdown notebook and opens it in place of the one
//! shown.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::Queryable;
use notecraft_engine::cmd::ids;

use crate::{AppShell, FilePicker};

const WINDOW: egui::Vec2 = egui::vec2(1400.0, 800.0);

/// Answers the first folder question with the notebook (Open Notebook) and every later one with
/// `copy`; a page is saved at `page`.
#[derive(Debug, Default, Clone)]
struct Fake {
    notebook: String,
    copy: String,
    page: String,
    asked: usize,
}

impl FilePicker for Fake {
    fn pick_folder(&mut self, _title: &str) -> Option<String> {
        self.asked += 1;
        Some(if self.asked == 1 {
            self.notebook.clone()
        } else {
            self.copy.clone()
        })
    }
    fn pick_file(&mut self, _title: &str) -> Option<String> {
        None
    }
    fn save_markdown(&mut self, _title: &str, _file_name: &str) -> Option<String> {
        Some(self.page.clone())
    }
}

struct Setup {
    dir: tempfile::TempDir,
    harness: egui_kittest::Harness<'static, AppShell>,
}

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
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let fake = Fake {
        notebook: notebook.to_string_lossy().into_owned(),
        copy: path("copy"),
        page: path("First.md"),
        asked: 0,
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

#[test]
fn the_export_page_exports_a_page_a_section_and_a_notebook_to_markdown() {
    let mut s = setup();
    open_page(&mut s, ids::FILE_EXPORT);
    let _ = s.harness.get_by_label("Export Notebook to Markdown");
    let _ = s.harness.get_by_label("Export Section to Markdown");
    s.harness
        .get_by_label("Export Page to Markdown")
        .scroll_to_me();
    s.harness.run_steps(30);
    s.harness.get_by_label("Export Page to Markdown").click();
    s.harness.run_steps(6);
    assert!(std::fs::read_to_string(s.dir.path().join("First.md"))
        .unwrap()
        .contains("Hello export."));
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Saved 1 page as Markdown: ")),
        "{:?}",
        toasts(&s)
    );

    open_page(&mut s, ids::FILE_EXPORT);
    s.harness
        .get_by_label("Export Section to Markdown")
        .scroll_to_me();
    s.harness.run_steps(30);
    s.harness.get_by_label("Export Section to Markdown").click();
    s.harness.run_steps(6);
    assert!(s.dir.path().join("copy/First.md").is_file());
    assert!(s.dir.path().join("copy/Second.md").is_file());
    // The notebook shown stays as it is.
    assert_eq!(
        s.harness
            .state()
            .session()
            .notebook_root(&s.harness.state().session().notebooks()[0].id),
        Some(s.dir.path().join("nb").as_path())
    );
}

#[test]
fn save_as_markdown_opens_the_new_notebook_in_place_of_the_old_one() {
    let mut s = setup();
    open_page(&mut s, ids::FILE_SAVE_AS);
    s.harness.get_by_label("Markdown Notebook Folder").click();
    s.harness.run_steps(6);
    assert!(s.dir.path().join("copy/.notecraft/notebook.toml").is_file());
    assert!(s.dir.path().join("copy/Notes/Second.md").is_file());
    let session = s.harness.state().session();
    assert_eq!(session.notebooks().len(), 1);
    let id = session.current_notebook().unwrap().id.clone();
    assert_eq!(
        session.notebook_root(&id),
        Some(s.dir.path().join("copy").as_path())
    );
    // The original stays on disk.
    assert!(s.dir.path().join("nb/Notes/First.md").is_file());
    assert!(
        toasts(&s)
            .iter()
            .any(|t| t.starts_with("Saved the notebook as Markdown and opened it")),
        "{:?}",
        toasts(&s)
    );
}

#[test]
fn export_page_to_markdown_given_a_folder_names_the_file_after_the_page() {
    let mut s = setup();
    let folder = s.dir.path().join("out");
    std::fs::create_dir_all(&folder).unwrap();
    let result = s.harness.state_mut().run_command(
        ids::FILE_EXPORT_MARKDOWN.as_str(),
        serde_json::json!({ "scope": "page", "path": folder.to_string_lossy() }),
    );
    let value = result.expect("ran").expect("exported").value;
    let written = folder.join("First.md");
    assert!(std::fs::read_to_string(&written)
        .unwrap()
        .contains("Hello export."));
    assert_eq!(value["path"], serde_json::json!(written.to_string_lossy()));
    // One page, said in the singular, and the path with this system's separators.
    let toast = toasts(&s)
        .into_iter()
        .find(|t| t.starts_with("Saved 1 page as Markdown: "))
        .unwrap_or_default();
    assert!(toast.ends_with(&written.display().to_string()), "{toast}");
}

#[test]
fn export_toasts_use_the_singular_for_one() {
    use crate::i18n::tr_args;
    let md = |pages: u64, findings: u64| {
        tr_args(
            "toast-export-markdown-done",
            &[
                ("pages", pages.into()),
                ("path", "x".into()),
                ("findings", findings.into()),
            ],
        )
    };
    assert_eq!(
        md(1, 1),
        "Saved 1 page as Markdown: x. Markdown has no form for 1 item; the report is open."
    );
    assert_eq!(
        md(3, 2),
        "Saved 3 pages as Markdown: x. Markdown has no form for 2 items; the report is open."
    );
    assert_eq!(md(2, 0), "Saved 2 pages as Markdown: x");
    let onenote = tr_args(
        "toast-export-onenote-done",
        &[
            ("pages", 1.into()),
            ("sections", 1.into()),
            ("path", "x".into()),
            ("findings", 0.into()),
        ],
    );
    assert_eq!(onenote, "Saved 1 page in 1 section as OneNote files: x");
}
