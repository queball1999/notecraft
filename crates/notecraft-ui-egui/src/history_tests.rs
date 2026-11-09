//! Harness tests for the History and Insert panes of build_plan/05 PR 3.5: Page Versions (ST-10),
//! the Notebook Recycle Bin (ST-09), and the Templates pane (ST-11). The harness clicks the real
//! buttons; versions are written into the notebook folder first with the storage functions the
//! save path uses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::AppShell;

const WINDOW: egui::Vec2 = egui::vec2(1400.0, 800.0);
/// 2026-11-07 09:00:00 UTC.
const T0: i64 = 1_794_042_000;

type Harness = egui_kittest::Harness<'static, AppShell>;

struct Fixture {
    dir: tempfile::TempDir,
    templates: tempfile::TempDir,
    harness: Harness,
}

fn fixture() -> Fixture {
    let dir = tempfile::TempDir::new().unwrap();
    for (rel, text) in [
        ("Work/A.md", "current text\n"),
        ("Work/B.md", "beta\n"),
        ("Home/D.md", "delta\n"),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    // Two kept versions of Work/A.md, as the save path keeps them.
    let key = notecraft_storage::versions::history_key(None, "Work/A.md");
    for (secs, text) in [
        (T0 - 7200, "the oldest words\n"),
        (T0 - 3600, "middle words\n"),
    ] {
        notecraft_storage::versions::write_version(dir.path(), &key, "md", secs, text, 50).unwrap();
    }
    let templates = tempfile::TempDir::new().unwrap();
    let mut shell = AppShell::empty();
    shell.set_clock(notecraft_engine::stamp::Clock::new(|| {
        notecraft_engine::stamp::Stamp::from_unix(T0)
    }));
    shell.set_templates_dir(Some(templates.path().join("templates")));
    assert!(shell.open_path(dir.path()));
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
    Fixture {
        dir,
        templates,
        harness,
    }
}

fn page_id(harness: &Harness, title: &str) -> String {
    harness
        .state()
        .session()
        .notebooks()
        .iter()
        .flat_map(|nb| nb.all_sections())
        .flat_map(|s| s.pages.iter())
        .find(|p| p.title == title)
        .map(|p| p.id.clone())
        .unwrap()
}

fn select(harness: &mut Harness, title: &str) {
    let id = page_id(harness, title);
    harness
        .state_mut()
        .dispatch("nav.page.select", json!({ "id": id }));
    harness.run();
}

fn click(harness: &mut Harness, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn page_titles(harness: &Harness) -> Vec<String> {
    harness
        .state()
        .session()
        .notebooks()
        .iter()
        .flat_map(|nb| nb.all_sections())
        .flat_map(|s| s.pages.iter())
        .map(|p| p.title.clone())
        .collect()
}

#[test]
fn page_versions_lists_previews_restores_and_deletes() {
    let Fixture {
        dir, mut harness, ..
    } = fixture();
    select(&mut harness, "A");
    click(&mut harness, "History");
    click(&mut harness, "Page Versions");
    assert!(harness.state().session().versions().open);
    assert!(harness
        .query_by_label("2 earlier versions of this page")
        .is_some());
    assert!(harness
        .query_by_label("Version 11/7/2026 8:00 AM")
        .is_some());
    assert!(harness
        .query_by_label("Version 11/7/2026 7:00 AM")
        .is_some());
    assert!(harness.query_by_label("Restore Version").is_none());

    // A click shows the version read-only in the pane; the page itself is untouched.
    click(&mut harness, "Version 11/7/2026 7:00 AM");
    assert!(harness.query_by_label("the oldest words").is_some());
    assert!(harness
        .query_by_label("Read-only preview (text only)")
        .is_some());
    let a = page_id(&harness, "A");
    assert_eq!(
        harness.state().session().page_text(&a),
        Some("current text\n")
    );

    click(&mut harness, "Restore Version");
    assert_eq!(
        harness.state().session().page_text(&a),
        Some("the oldest words\n")
    );
    // The text it had is a version now, so the list grew; one Undo brings it back.
    assert!(harness
        .query_by_label("3 earlier versions of this page")
        .is_some());
    harness.state_mut().dispatch("edit.undo", json!({}));
    harness.run();
    assert_eq!(
        harness.state().session().page_text(&a),
        Some("current text\n")
    );

    click(&mut harness, "Version 11/7/2026 8:00 AM");
    click(&mut harness, "Delete Version");
    assert!(harness
        .query_by_label("Version 11/7/2026 8:00 AM")
        .is_none());
    assert!(harness
        .query_by_label("2 earlier versions of this page")
        .is_some());
    // Nothing else in the history folder was touched, and the page file is unchanged.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Work/A.md")).unwrap(),
        "current text\n"
    );

    // Another page has its own (empty) list.
    select(&mut harness, "B");
    assert!(harness
        .query_by_label_contains("No earlier versions yet")
        .is_some());

    click(&mut harness, "Close");
    assert!(!harness.state().session().versions().open);
}

#[test]
fn the_recycle_bin_restores_deletes_and_empties_with_a_question() {
    let Fixture {
        dir, mut harness, ..
    } = fixture();
    select(&mut harness, "B");
    harness.state_mut().dispatch("page.delete", json!({}));
    select(&mut harness, "D");
    harness.state_mut().dispatch("page.delete", json!({}));
    harness.run();
    assert!(!page_titles(&harness).contains(&"B".to_owned()));

    click(&mut harness, "History");
    click(&mut harness, "Notebook Recycle Bin");
    assert!(harness.state().session().recycle().open);
    assert!(harness.query_by_label("B (Page)").is_some());
    assert!(harness.query_by_label("D (Page)").is_some());
    assert!(harness.query_by_label("Original place: Work").is_some());
    assert_eq!(
        harness
            .query_all_by_label("Deleted 11/7/2026 9:00 AM")
            .count(),
        2
    );

    click(&mut harness, "Restore B");
    assert!(page_titles(&harness).contains(&"B".to_owned()));
    assert!(dir.path().join("Work/B.md").is_file());
    assert!(harness.query_by_label("B (Page)").is_none());

    // Delete one for good.
    click(&mut harness, "Delete D");
    assert!(harness.query_by_label("D (Page)").is_none());
    assert!(harness
        .query_by_label("The Recycle Bin is empty.")
        .is_some());

    // Empty Recycle Bin asks first: Keep Items drops the question, Delete All deletes.
    let b = page_id(&harness, "B");
    harness
        .state_mut()
        .dispatch("page.delete", json!({ "id": b }));
    harness.run();
    click(&mut harness, "Empty Recycle Bin");
    assert!(harness.state().session().recycle().confirm_empty);
    assert!(harness
        .query_by_label_contains("for good? This cannot be undone.")
        .is_some());
    click(&mut harness, "Keep Items");
    assert!(!harness.state().session().recycle().confirm_empty);
    assert_eq!(harness.state().session().recycle().items.len(), 1);
    click(&mut harness, "Empty Recycle Bin");
    click(&mut harness, "Delete All");
    assert!(harness.state().session().recycle().items.is_empty());
    assert!(harness
        .query_by_label("The Recycle Bin is empty.")
        .is_some());
}

#[test]
fn the_templates_pane_adds_pages_saves_templates_and_sets_the_default() {
    let Fixture {
        templates,
        mut harness,
        dir,
    } = fixture();
    select(&mut harness, "A");
    click(&mut harness, "Insert");
    click(&mut harness, "Page Templates");
    assert!(harness.state().session().templates_state().open);
    for label in [
        "Use template Blank",
        "Use template Simple Lecture Notes",
        "Use template Meeting Notes",
        "Use template To Do List",
        "Use template Project Overview",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    for category in ["Basic", "Academic", "Business", "Planners"] {
        assert!(harness.query_by_label(category).is_some(), "{category}");
    }

    click(&mut harness, "Use template Meeting Notes");
    assert!(dir.path().join("Work/Meeting Notes.md").is_file());
    assert!(page_titles(&harness).contains(&"Meeting Notes".to_owned()));
    // One Undo removes the page again.
    harness.state_mut().dispatch("edit.undo", json!({}));
    harness.run();
    assert!(!dir.path().join("Work/Meeting Notes.md").exists());

    // Save the page shown as a template of your own.
    select(&mut harness, "A");
    harness.get_by_label("Template name").focus();
    harness.run();
    harness.event(egui::Event::Text("My notes".to_owned()));
    harness.run();
    click(&mut harness, "Save");
    assert!(templates.path().join("templates/My notes.md").is_file());
    assert!(harness.query_by_label("Use template My notes").is_some());
    assert!(harness.query_by_label("My Templates").is_some());

    // Default template for the section shown.
    harness.state_mut().dispatch(
        "insert.page_template_default",
        json!({ "template": "todo" }),
    );
    harness.run();
    assert_eq!(
        harness
            .state()
            .session()
            .templates_state()
            .default
            .as_deref(),
        Some("todo")
    );
    let config = std::fs::read_to_string(dir.path().join("Work/.section.toml")).unwrap();
    assert!(config.contains("default_template = \"todo\""));
    harness.state_mut().dispatch("page.new", json!({}));
    harness.run();
    assert!(
        std::fs::read_to_string(dir.path().join("Work/Untitled Page.md"))
            .unwrap()
            .contains("## Today")
    );

    click(&mut harness, "Close");
    assert!(!harness.state().session().templates_state().open);
}
