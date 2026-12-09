//! Harness tests for the Quick Access Toolbar: the default buttons, Back, the Customize menu,
//! and adding a ribbon button from its context menu.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::Queryable;
use notecraft_engine::cmd::Value;
use serde_json::json;

use crate::AppShell;

fn harness(shell: AppShell) -> egui_kittest::Harness<'static, AppShell> {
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

fn disabled(harness: &egui_kittest::Harness<'_, AppShell>, label: &str) -> bool {
    use egui_kittest::kittest::NodeT;
    harness
        .get_all_by_label(label)
        .any(|n| n.accesskit_node().data().is_disabled())
}

#[test]
fn the_toolbar_has_undo_redo_and_back_and_back_follows_the_history() {
    let mut h = harness(AppShell::new());
    assert_eq!(
        h.state().quick_access(),
        ["edit.undo", "edit.redo", "nav.back"]
    );
    h.get_by_label("Back");
    assert!(disabled(&h, "Back"));
    let pages: Vec<String> = h
        .state()
        .session()
        .notebooks()
        .iter()
        .flat_map(|nb| nb.all_sections())
        .flat_map(|s| s.pages.iter().map(|p| p.id.clone()))
        .take(2)
        .collect();
    assert_eq!(pages.len(), 2);
    let first = h.state().session().selection().page.clone();
    let other = pages
        .iter()
        .find(|p| Some(*p) != first.as_ref())
        .unwrap()
        .clone();
    h.state_mut()
        .dispatch("nav.page.select", json!({ "id": other }));
    h.run_steps(4);
    assert!(!disabled(&h, "Back"));
    h.get_all_by_label("Back").next().unwrap().click();
    h.run_steps(4);
    assert_eq!(h.state().session().selection().page, first);
    assert!(disabled(&h, "Back"));
}

#[test]
fn the_customize_menu_adds_and_removes_commands() {
    let mut h = harness(AppShell::new());
    h.get_by_label("Customize Quick Access Toolbar").click();
    h.run_steps(4);
    let entry = || (egui::accesskit::Role::RadioButton, "Forward");
    h.get_by_role_and_label(entry().0, entry().1).click();
    h.run_steps(4);
    assert!(h.state().quick_access().iter().any(|c| c == "nav.forward"));
    // Clicking a checked entry takes it off again.
    h.get_by_role_and_label(entry().0, entry().1).click();
    h.run_steps(4);
    assert!(!h.state().quick_access().iter().any(|c| c == "nav.forward"));
    h.state_mut()
        .dispatch("qat.remove", json!({ "command": "nav.back" }));
    h.run_steps(4);
    assert_eq!(h.state().quick_access().len(), 2);
    h.state_mut().dispatch("qat.reset", Value::Null);
    h.run_steps(4);
    assert_eq!(h.state().quick_access().len(), 3);
}

#[test]
fn a_ribbon_button_can_be_added_from_its_context_menu() {
    let mut shell = AppShell::new();
    shell.set_page_source(notecraft_engine::mock::WELCOME_ID, "Some text\n");
    let mut h = harness(shell);
    // Cut is grayed out until text is selected, as in OneNote.
    h.state_mut()
        .dispatch("text.set_caret", serde_json::json!({ "at": 0 }));
    h.state_mut().dispatch(
        "text.set_caret",
        serde_json::json!({ "at": 4, "extend": true }),
    );
    h.run_steps(4);
    h.get_by_label("Cut").click_secondary();
    h.run_steps(4);
    h.get_by_label("Add to Quick Access Toolbar").click();
    h.run_steps(4);
    assert!(h.state().quick_access().iter().any(|c| c == "edit.cut"));
    // Now the menu offers to take it off.
    h.get_all_by_label("Cut").next().unwrap().click_secondary();
    h.run_steps(4);
    h.get_by_label("Remove from Quick Access Toolbar").click();
    h.run_steps(4);
    assert!(!h.state().quick_access().iter().any(|c| c == "edit.cut"));
}

#[test]
fn a_restored_toolbar_drops_unknown_commands() {
    let mut shell = AppShell::new();
    shell.set_quick_access(Some(vec!["page.new".into(), "bogus.id".into()]));
    assert_eq!(shell.quick_access(), ["page.new"]);
    shell.set_quick_access(None);
    assert_eq!(shell.quick_access().len(), 3);
}

fn rect_of(h: &egui_kittest::Harness<'_, AppShell>, label: &str) -> egui::Rect {
    h.get_all_by_label(label).next().unwrap().rect()
}

fn customize(h: &mut egui_kittest::Harness<'_, AppShell>) {
    h.get_by_label("Customize Quick Access Toolbar").click();
    h.run_steps(4);
}

fn below(h: &mut egui_kittest::Harness<'_, AppShell>) {
    h.state_mut()
        .dispatch("qat.position", json!({ "position": "below" }));
    h.run_steps(4);
}

#[test]
fn the_toolbar_shows_below_the_ribbon_expanded_and_collapsed() {
    let mut h = harness(AppShell::new());
    let canvas_top = rect_of(&h, "Canvas").min.y;
    assert!(rect_of(&h, "Undo").center().y < rect_of(&h, "File").center().y);
    below(&mut h);
    assert!(h.state().session().quick_access().below());
    // Same height in all: the page does not move.
    assert_eq!(rect_of(&h, "Canvas").min.y, canvas_top);
    let (file, undo, cut) = (rect_of(&h, "File"), rect_of(&h, "Undo"), rect_of(&h, "Cut"));
    assert!(undo.min.y >= cut.max.y, "{undo:?} is not under {cut:?}");
    assert!(undo.min.y >= file.max.y + crate::ribbon::BODY_HEIGHT - 2.0);
    assert!(
        undo.max.y <= canvas_top + 0.5,
        "{undo:?} runs into the page"
    );
    // Collapsed to the tabs: the toolbar sits right under them.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F1);
    h.run();
    assert!(h.query_by_label("Cut").is_none());
    let (file, undo) = (rect_of(&h, "File"), rect_of(&h, "Undo"));
    assert!(undo.min.y >= file.max.y - 1.0, "{undo:?} under {file:?}");
    assert!(undo.min.y - file.max.y < 4.0);
    // A tab's peek opens under the toolbar, not over it.
    h.get_by_label("Home").click();
    h.run();
    assert!(rect_of(&h, "Cut").min.y >= undo.max.y - 1.0);
    h.get_by_label("Pin the Ribbon").click();
    h.run();
    // And back above.
    h.state_mut()
        .dispatch("qat.position", json!({ "position": "above" }));
    h.run_steps(4);
    assert!(rect_of(&h, "Undo").center().y < rect_of(&h, "File").center().y);
    assert_eq!(rect_of(&h, "Canvas").min.y, canvas_top);
}

#[test]
fn the_customize_menu_moves_the_toolbar() {
    let mut h = harness(AppShell::new());
    customize(&mut h);
    h.get_by_label("Show Quick Access Toolbar Below the Ribbon")
        .click();
    h.run_steps(4);
    assert!(h.state().session().quick_access().below());
    customize(&mut h);
    h.get_by_label("Show Quick Access Toolbar Above the Ribbon")
        .click();
    h.run_steps(4);
    assert!(!h.state().session().quick_access().below());
}

#[test]
fn items_move_up_and_down_from_the_customize_menu() {
    let mut h = harness(AppShell::new());
    customize(&mut h);
    h.get_by_label("Move Up: Redo").click();
    h.run_steps(4);
    assert_eq!(
        h.state().quick_access(),
        ["edit.redo", "edit.undo", "nav.back"]
    );
    h.get_by_label("Move Down: Redo").click();
    h.run_steps(4);
    h.get_by_label("Move Down: Redo").click();
    h.run_steps(4);
    assert_eq!(
        h.state().quick_access(),
        ["edit.undo", "nav.back", "edit.redo"]
    );
    // The first cannot go up and the last cannot go down.
    assert!(disabled(&h, "Move Up: Undo"));
    assert!(disabled(&h, "Move Down: Redo"));
    h.get_by_label("Remove: Back").click();
    h.run_steps(4);
    assert_eq!(h.state().quick_access(), ["edit.undo", "edit.redo"]);
}

#[test]
fn items_move_from_their_context_menu() {
    let mut h = harness(AppShell::new());
    h.get_all_by_label("Undo").next().unwrap().click_secondary();
    h.run_steps(4);
    h.get_by_label("Move Down").click();
    h.run_steps(4);
    assert_eq!(
        h.state().quick_access(),
        ["edit.redo", "edit.undo", "nav.back"]
    );
}

#[test]
fn an_item_can_be_dragged_to_another_place() {
    let mut h = harness(AppShell::new());
    let undo = rect_of(&h, "Undo").center();
    let back = rect_of(&h, "Back").center();
    h.hover_at(undo);
    h.run_steps(2);
    h.drag_at(undo);
    h.run_steps(2);
    h.hover_at(undo + egui::vec2(20.0, 0.0));
    h.run_steps(2);
    let end = back + egui::vec2(8.0, 0.0);
    h.hover_at(end);
    h.run_steps(2);
    h.drop_at(end);
    h.run_steps(4);
    assert_eq!(
        h.state().quick_access(),
        ["edit.redo", "nav.back", "edit.undo"]
    );
}

#[test]
fn a_box_or_picker_can_stand_on_the_toolbar_and_open_its_menu() {
    let mut h = harness(AppShell::new());
    customize(&mut h);
    for name in ["Font", "Font Size", "Text Highlight Color", "Pen Color"] {
        h.get_by_role_and_label(egui::accesskit::Role::RadioButton, name)
            .click();
        h.run_steps(4);
    }
    assert_eq!(
        h.state().quick_access(),
        [
            "edit.undo",
            "edit.redo",
            "nav.back",
            "control:font_family",
            "control:font_size",
            "control:highlight_color",
            "control:pen_color",
        ]
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    // They stand in the strip, above the tabs, in order and apart from each other.
    let strip_bottom = rect_of(&h, "File").min.y;
    let in_strip = |h: &egui_kittest::Harness<'_, AppShell>, label: &str| {
        h.get_all_by_label(label)
            .map(|n| n.rect())
            .find(|r| r.center().y < strip_bottom)
    };
    let nodes: Vec<egui::Rect> = ["Redo", "Back", "Font Size", "Pen Color"]
        .iter()
        .map(|label| in_strip(&h, label).unwrap_or_else(|| panic!("{label} is not in the strip")))
        .collect();
    for pair in nodes.windows(2) {
        assert!(pair[0].max.x <= pair[1].min.x + 0.5, "{pair:?}");
    }
    // The pen color picker opens from the toolbar and colors the pen.
    h.get_all_by_label("Pen Color")
        .find(|n| n.rect().center().y < strip_bottom)
        .unwrap()
        .click();
    h.run_steps(4);
    h.get_all_by_label("#C62828").next().unwrap().click();
    h.run_steps(4);
    assert_eq!(
        h.state().session().ink().brush().color,
        notecraft_core::InkColor([0xC6, 0x28, 0x28, 0xFF])
    );
    assert!(
        h.query_all_by_label("#C62828").next().is_none(),
        "the picker closed"
    );
    // The highlight picker opens too.
    // (a split button: its arrow, at the right end, opens the picker)
    let arrow = h
        .get_all_by_label("Text Highlight Color")
        .map(|n| n.rect())
        .find(|r| r.center().y < strip_bottom)
        .unwrap();
    let at = egui::pos2(arrow.max.x - 4.0, arrow.center().y);
    h.hover_at(at);
    h.run_steps(2);
    h.drag_at(at);
    h.run_steps(2);
    h.drop_at(at);
    h.run_steps(4);
    h.get_by_label("No Color");
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    // The font size box shows below the ribbon too.
    below(&mut h);
    let undo = rect_of(&h, "Undo");
    let size = h
        .get_all_by_label("Font Size")
        .map(|n| n.rect())
        .find(|r| r.center().y > undo.min.y - 1.0);
    assert!(size.is_some(), "Font Size is not in the lower strip");
}

#[test]
fn a_color_button_of_the_ribbon_goes_on_the_toolbar_by_its_context_menu() {
    let mut h = harness(AppShell::new());
    h.get_by_label("Font Color").click_secondary();
    h.run_steps(4);
    h.get_by_label("Add to Quick Access Toolbar").click();
    h.run_steps(4);
    assert!(h
        .state()
        .quick_access()
        .iter()
        .any(|c| c == "control:font_color"));
}

#[test]
fn a_restored_toolbar_keeps_controls_and_the_position() {
    let mut shell = AppShell::new();
    shell.set_quick_access_below(true);
    shell.set_quick_access(Some(vec![
        "control:font_size".into(),
        "control:bogus".into(),
        "edit.undo".into(),
    ]));
    assert!(shell.quick_access_below());
    assert_eq!(shell.quick_access(), ["control:font_size", "edit.undo"]);
    let h = harness(shell);
    h.get_all_by_label("Font Size").next().unwrap();
    assert!(rect_of(&h, "Undo").min.y > rect_of(&h, "File").max.y);
}

#[test]
fn a_full_toolbar_at_a_narrow_width_keeps_the_customize_arrow_in_view() {
    let mut shell = AppShell::new();
    shell.set_quick_access(Some(
        notecraft_engine::quick_access::CHOICES
            .iter()
            .map(|c| (*c).to_owned())
            .chain(
                notecraft_engine::quick_access::CONTROLS
                    .iter()
                    .map(|(c, _)| (*c).to_owned()),
            )
            .collect(),
    ));
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(420.0, 800.0))
        .build_ui_state(
            |ui, shell: &mut AppShell| {
                shell.logic(ui.ctx());
                shell.ui(ui);
            },
            shell,
        );
    h.run();
    let arrow = rect_of(&h, "Customize Quick Access Toolbar");
    assert!(arrow.max.x <= 420.0, "{arrow:?}");
    for label in ["Undo", "Font", "Font Size", "Pen Color"] {
        for node in h.query_all_by_label(label) {
            assert!(node.rect().max.x <= arrow.min.x + 0.5 || node.rect().min.y > 60.0);
        }
    }
}
