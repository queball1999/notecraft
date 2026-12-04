//! Harness tests for the History and Insert panes of build_plan/05 PR 3.5: Page Versions (ST-10),
//! the Notebook Recycle Bin (ST-09), and the Templates pane (ST-11). The harness clicks the real
//! buttons; versions are written into the notebook folder first with the storage functions the
//! save path uses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use crate::AppShell;

const WINDOW: egui::Vec2 = egui::vec2(1400.0, 3200.0);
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
        ("Home/C.notecraft", "gamma\n"),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    // Two kept versions of Work/A.md, as the save path keeps them.
    let key = notecraft_storage::versions::history_key(None, "Work/A.md");
    // The older one records its author; the newer one is a snapshot from before authors.
    for (secs, text, author) in [
        (T0 - 7200, "the oldest words\n", Some("Ada Lovelace")),
        (T0 - 3600, "middle words\n", None),
    ] {
        notecraft_storage::versions::write_version_by(
            dir.path(),
            &key,
            "md",
            secs,
            text,
            50,
            author,
        )
        .unwrap();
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
    // The author of a version is in its row (OneNote shows who made each version); a snapshot
    // from before authors were recorded shows none.
    assert!(harness
        .query_by_label("Version 11/7/2026 7:00 AM by Ada Lovelace")
        .is_some());
    assert!(harness.query_by_label("Restore Version").is_none());

    // A click shows the version read-only in the pane; the page itself is untouched.
    click(&mut harness, "Version 11/7/2026 7:00 AM by Ada Lovelace");
    assert!(harness
        .query_by_label("Read-only view of this version. Nothing here can be edited.")
        .is_some());
    // The page as it was is drawn as the canvas draws it; a screen reader gets its text.
    let drawn = harness.get_by_label("Page as it was in this version");
    assert!(drawn
        .accesskit_node()
        .value()
        .is_some_and(|text| text.contains("the oldest words")));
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
        "Use template Lined Page",
        "Use template Simple Lecture Notes",
        "Use template Detailed Lecture Notes",
        "Use template Simple Meeting Notes",
        "Use template Detailed Meeting Notes",
        "Use template Project Overview",
        "Use template Garden Journal",
        "Use template To Do List",
        "Use template Prioritized To Do List",
        "Use template Weekly Planner",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    for category in ["Blank", "Academic", "Business", "Decorative", "Planners"] {
        assert!(harness.query_by_label(category).is_some(), "{category}");
    }

    click(&mut harness, "Use template Simple Meeting Notes");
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

/// Paint commands drawn inside the right-hand pane (x past 1000) in the last frame, with the
/// number of meshes and path shapes among them.
fn pane_paint(harness: &Harness) -> (usize, usize) {
    fn walk(shape: &egui::Shape, count: &mut (usize, usize)) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|s| walk(s, count)),
            egui::Shape::Mesh(_) => count.1 += 1,
            egui::Shape::Path(_) => count.1 += 1,
            _ => {}
        }
    }
    let mut count = (0, 0);
    for clipped in &harness.output().shapes {
        if clipped.clip_rect.min.x > 1000.0 {
            count.0 += 1;
            walk(&clipped.shape, &mut count);
        }
    }
    count
}

/// Fill colors of the rectangles painted in the last frame.
fn rect_fills(harness: &Harness) -> Vec<egui::Color32> {
    fn walk(shape: &egui::Shape, out: &mut Vec<egui::Color32>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|s| walk(s, out)),
            egui::Shape::Rect(rect) => out.push(rect.fill),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

const RICH: &str = "---\nnotecraft:\n  paper: lined\n---\n<!-- notecraft:container id=c1 -->\nCanvas words\n\n```notecraft-canvas\n{\n  \"format\": 1,\n  \"containers\": { \"c1\": { \"x\": 60, \"y\": 140, \"w\": 400 } },\n  \"ink\": [\n    { \"id\": \"s1\", \"tool\": \"pen\", \"color\": \"#1F3A93\", \"width\": 3, \"points\": [[100, 400, 0.5], [180, 440, 0.5], [260, 410, 0.5], [340, 460, 0.5]] }\n  ],\n  \"shapes\": [\n    { \"id\": \"sh1\", \"kind\": \"ellipse\", \"x\": 120, \"y\": 500, \"w\": 160, \"h\": 90, \"stroke\": \"#B03A2E\", \"width\": 2 }\n  ]\n}\n```\n";

#[test]
fn a_version_is_drawn_with_its_ink_shapes_and_places_and_cannot_be_edited() {
    let Fixture {
        dir, mut harness, ..
    } = fixture();
    // A canvas page with two earlier versions: plain text, and ink with a shape.
    let key = notecraft_storage::versions::history_key(None, "Home/C.notecraft");
    notecraft_storage::versions::write_version_by(
        dir.path(),
        &key,
        "notecraft",
        T0 - 7200,
        "plain words\n",
        50,
        Some("Grace"),
    )
    .unwrap();
    notecraft_storage::versions::write_version_by(
        dir.path(),
        &key,
        "notecraft",
        T0 - 3600,
        RICH,
        50,
        Some("Grace"),
    )
    .unwrap();
    select(&mut harness, "C");
    click(&mut harness, "History");
    click(&mut harness, "Page Versions");
    let baseline = pane_paint(&harness);

    click(&mut harness, "Version 11/7/2026 7:00 AM by Grace");
    let plain = pane_paint(&harness);
    assert!(
        plain.0 > baseline.0,
        "the page is drawn: {plain:?} {baseline:?}"
    );

    click(&mut harness, "Version 11/7/2026 8:00 AM by Grace");
    let rich = pane_paint(&harness);
    // The ink stroke is a mesh and the ellipse is a path: more is drawn than for plain text.
    assert!(
        rich.1 > plain.1,
        "ink and shapes are drawn: {rich:?} {plain:?}"
    );
    let view = harness
        .state()
        .session()
        .versions()
        .view
        .clone()
        .expect("a version view");
    assert_eq!(view.ink.as_ref().map(|l| l.strokes().len()), Some(1));
    assert_eq!(view.shapes.as_ref().map(|l| l.shapes().len()), Some(1));
    assert_eq!(view.container("c1").pos.map(|p| p.y), Some(140.0));
    let drawn = harness.get_by_label("Page as it was in this version");
    assert!(drawn
        .accesskit_node()
        .value()
        .is_some_and(|text| text.contains("Canvas words")));

    // Viewing is read-only: a click and typing on the drawn page change nothing.
    let c = page_id(&harness, "C");
    let before = harness.state().session().page_text(&c).map(str::to_owned);
    drawn.click();
    harness.run();
    harness.event(egui::Event::Text("zzz".to_owned()));
    harness.run();
    assert_eq!(
        harness.state().session().page_text(&c).map(str::to_owned),
        before
    );
    assert!(!harness.state().session().is_page_dirty(&c));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Home/C.notecraft")).unwrap(),
        "gamma\n"
    );
}

#[test]
fn the_templates_pane_draws_a_thumbnail_of_each_template_and_keeps_it() {
    let Fixture {
        templates,
        mut harness,
        dir: _dir,
    } = fixture();
    select(&mut harness, "A");
    click(&mut harness, "Insert");
    click(&mut harness, "Page Templates");
    for name in ["Blank", "Cream Lined Page", "Simple Lecture Notes"] {
        let label = format!("Preview of {name}");
        assert!(harness.query_by_label(&label).is_some(), "{label}");
    }
    // The thumbnails that are on screen were made, and the page color of a template shows.
    let kept = harness.state().thumbnail_count();
    assert!(kept >= 3, "{kept}");
    assert!(
        rect_fills(&harness).contains(&egui::Color32::from_rgb(0xFF, 0xF8, 0xE1)),
        "the cream page color is drawn in its thumbnail"
    );
    assert!(
        rect_fills(&harness).contains(&egui::Color32::from_rgb(0xEA, 0xF2, 0xFB)),
        "the blue page color is drawn in its thumbnail"
    );
    // Frames after that reuse them.
    harness.run();
    assert_eq!(harness.state().thumbnail_count(), kept);

    // A template of your own gets a thumbnail too, once it is saved.
    harness.get_by_label("Template name").focus();
    harness.run();
    harness.event(egui::Event::Text("My notes".to_owned()));
    harness.run();
    click(&mut harness, "Save");
    assert!(templates.path().join("templates/My notes.md").is_file());
    harness.run();
    assert!(harness.query_by_label("Preview of My notes").is_some());
    assert!(harness
        .query_by_label("The whole page is kept: text, ink, shapes, pictures, and positions.")
        .is_some());
}
