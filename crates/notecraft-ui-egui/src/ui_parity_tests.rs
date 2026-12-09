//! Harness tests for the OneNote UI parity round (build_plan/05, PR 3.22): the window title,
//! Cut and Copy grayed out with no selection, the current view pressed, the New Section link
//! in the notebook pane, the Insert > Images order, the plain File tab, and the date and time
//! line under the page title.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::{NodeT, Queryable};
use notecraft_engine::mock::WELCOME_ID;
use serde_json::json;

use crate::AppShell;

type Harness = egui_kittest::Harness<'static, AppShell>;

fn harness(shell: AppShell) -> Harness {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(
            |ui, shell: &mut AppShell| {
                shell.logic(ui.ctx());
                shell.ui(ui);
            },
            shell,
        );
    harness.run();
    harness
}

fn disabled(harness: &Harness, label: &str) -> bool {
    harness
        .get_all_by_label(label)
        .any(|n| n.accesskit_node().data().is_disabled())
}

/// Every filled rectangle painted this frame, with its fill.
fn filled_rects(harness: &Harness) -> Vec<(egui::Rect, egui::Color32)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(egui::Rect, egui::Color32)>) {
        match shape {
            egui::Shape::Rect(rect) => out.push((rect.rect, rect.fill)),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn button_rect(harness: &Harness, label: &str) -> egui::Rect {
    harness
        .get_all_by_role_and_label(egui::accesskit::Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no {label} button"))
        .rect()
}

/// Whether the button `label` is drawn pressed (the ribbon's selected fill).
fn pressed(harness: &Harness, label: &str) -> bool {
    let t = harness.state().tokens(&harness.ctx);
    // The fill of a raised (selected) ribbon button.
    let fill = crate::themes::mix(t.accent, t.ribbon_bg, 0.75);
    let at = button_rect(harness, label);
    filled_rects(harness)
        .iter()
        .any(|(rect, color)| *color == fill && rect.expand(1.0).contains_rect(at.shrink(1.0)))
}

#[test]
fn the_window_title_is_the_page_name() {
    let mut h = harness(AppShell::new());
    let page = h.state().session().current_page().unwrap().title.clone();
    assert_eq!(h.state().window_title(), format!("{page} - NoteCraft"));
    let other = h
        .state()
        .session()
        .current_section()
        .unwrap()
        .pages
        .iter()
        .find(|p| p.title != page)
        .unwrap()
        .clone();
    h.state_mut()
        .dispatch("nav.page.select", json!({ "id": other.id }));
    h.run_steps(3);
    assert_eq!(
        h.state().window_title(),
        format!("{} - NoteCraft", other.title)
    );

    let empty = harness(AppShell::empty());
    assert_eq!(empty.state().window_title(), "NoteCraft");
}

#[test]
fn cut_and_copy_are_grayed_out_without_a_selection() {
    let mut shell = AppShell::new();
    shell.set_page_source(WELCOME_ID, "Some text to copy\n");
    let mut h = harness(shell);
    assert!(disabled(&h, "Cut"));
    assert!(disabled(&h, "Copy"));
    // A caret alone is no selection.
    h.state_mut().dispatch("text.set_caret", json!({ "at": 0 }));
    h.run_steps(3);
    assert!(disabled(&h, "Copy"));
    h.state_mut()
        .dispatch("text.set_caret", json!({ "at": 4, "extend": true }));
    h.run_steps(3);
    assert!(!disabled(&h, "Cut"));
    assert!(!disabled(&h, "Copy"));
}

#[test]
fn the_current_view_is_shown_pressed() {
    let mut h = harness(AppShell::new());
    h.get_by_label("View").click();
    h.run_steps(3);
    assert!(pressed(&h, "Normal View"));
    assert!(!pressed(&h, "Full Page View"));
}

#[test]
fn new_section_link_adds_a_section_to_its_notebook() {
    let dir = tempfile::TempDir::new().unwrap();
    let page = dir.path().join("Work/A.md");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(&page, "alpha\n").unwrap();
    let mut shell = AppShell::empty();
    assert!(shell.open_path(dir.path()));
    let mut h = harness(shell);
    let sections = |h: &Harness| h.state().session().notebooks()[0].all_sections().len();
    assert_eq!(sections(&h), 1);
    h.get_by_label("+ New Section").click();
    h.run_steps(4);
    assert_eq!(sections(&h), 2);
    let names: Vec<String> = h.state().session().notebooks()[0]
        .all_sections()
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert!(
        names.iter().any(|n| n.starts_with("New Section")),
        "{names:?}"
    );
}

#[test]
fn screen_clipping_comes_before_pictures() {
    let mut h = harness(AppShell::new());
    h.get_by_label("Insert").click();
    h.run_steps(3);
    let clip = button_rect(&h, "Screen Clipping");
    let pictures = button_rect(&h, "Pictures");
    assert!(clip.max.x <= pictures.min.x, "{clip:?} {pictures:?}");
}

#[test]
fn the_file_tab_is_plain_like_the_other_tabs() {
    for preset in crate::themes::Preset::ALL {
        let mut shell = AppShell::new();
        shell.set_theme(preset, crate::themes::Mode::Light);
        let h = harness(shell);
        let t = h.state().tokens(&h.ctx);
        let file = h
            .get_all_by_label("File")
            .map(|n| n.rect())
            .find(|r| r.min.y < 80.0)
            .unwrap();
        let filled = filled_rects(&h)
            .into_iter()
            // The tab's own fill, not the strip behind every tab (accent in some presets).
            .any(|(rect, color)| {
                color == t.accent
                    && rect.width() < 3.0 * file.width()
                    && rect.expand(1.0).contains_rect(file)
            });
        assert!(!filled, "{preset:?}: the File tab is a filled pill");
    }
}

#[test]
fn the_date_and_time_line_shows_under_the_title() {
    let mut shell = AppShell::new();
    shell.set_clock(notecraft_engine::stamp::Clock::zoned(|| Some(0), || 0));
    shell.set_page_source(
        WELCOME_ID,
        "---\ntitle: Welcome\ncreated: 2025-07-24T08:00:00Z\n---\nBody\n",
    );
    let h = harness(shell);
    let line = h.get_by_label("Thursday, July 24, 2025 8:00 AM");
    let title = h.get_by_label(&crate::i18n::tr("canvas-page-title")).rect();
    assert!(line.rect().min.y > title.min.y);
}
