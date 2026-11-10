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
    let mut h = harness(AppShell::new());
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
