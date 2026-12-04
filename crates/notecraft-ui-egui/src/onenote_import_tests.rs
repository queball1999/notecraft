//! Harness tests for opening OneNote files: File > Open and a drop convert the file into a new
//! notebook folder, ask where to put it, and show the notebook with its Import report page
//! (docs/onenote-import.md section 11, build_plan/05 PR 3.17).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../notecraft-onenote/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use notecraft_engine::cmd::Value;

use crate::{AppShell, FilePicker};

const WINDOW: egui::Vec2 = egui::vec2(1280.0, 800.0);

#[derive(Debug, Default, Clone)]
struct Fake {
    file: Option<String>,
    folder: Option<String>,
}

impl FilePicker for Fake {
    fn pick_folder(&mut self, _title: &str) -> Option<String> {
        self.folder.clone()
    }
    fn pick_file(&mut self, _title: &str) -> Option<String> {
        self.file.clone()
    }
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

struct Setup {
    dir: tempfile::TempDir,
    harness: egui_kittest::Harness<'static, AppShell>,
}

fn setup(pick_folder: bool) -> Setup {
    let dir = tempfile::TempDir::new().unwrap();
    let source = dir.path().join("Example.one");
    std::fs::write(
        &source,
        common::build_store(&common::samples::example_section()),
    )
    .unwrap();
    let dest = dir.path().join("Converted");
    std::fs::create_dir_all(&dest).unwrap();
    let fake = Fake {
        file: Some(source.to_string_lossy().into_owned()),
        folder: pick_folder.then(|| dest.to_string_lossy().into_owned()),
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
    Setup { dir, harness }
}

fn converted(s: &Setup) -> PathBuf {
    s.dir.path().join("Converted/Example")
}

#[test]
fn file_open_on_a_one_file_converts_it_into_a_new_notebook() {
    let mut s = setup(true);
    assert!(s.harness.state_mut().dispatch("file.open", Value::Null));
    s.harness.run_steps(6);
    let out = converted(&s);
    assert!(out.join(".notecraft/notebook.toml").is_file());
    assert!(out.join("Import report").is_dir());
    assert!(s.harness.state().session().current_notebook().is_some());
}

#[test]
fn canceling_the_destination_converts_nothing() {
    let mut s = setup(false);
    assert!(!s.harness.state_mut().dispatch("file.open", Value::Null));
    s.harness.run_steps(6);
    assert!(!converted(&s).exists());
}

#[test]
fn a_dropped_one_file_converts_without_a_notebook_open() {
    let mut s = setup(true);
    let file = Dropped(s.dir.path().join("Example.one"));
    s.harness.input_mut().dropped_files.push(Arc::new(file));
    s.harness.run_steps(6);
    assert!(converted(&s).join(".notecraft/notebook.toml").is_file());
}

#[test]
fn a_onex_file_is_not_offered_to_the_import() {
    assert!(!notecraft_engine::onenote_import::is_onenote_file(
        "Backup.onex"
    ));
}
