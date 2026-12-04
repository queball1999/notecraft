//! Ribbon fit tests (the follow-up to PR 3.11): at 1280, 1024, and 800 points wide, in en-US
//! and in the pseudo-locale en-XA, no ribbon control overlaps another or the Ribbon Display
//! Options chevron, and nothing is drawn past the window's right edge. A group that does not
//! fit collapses to a dropdown button whose popup holds its controls.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::{By, NodeT, Queryable};
use notecraft_engine::mock::WELCOME_ID;
use notecraft_i18n::{with_locale, Locale};

use crate::i18n::tr;
use crate::ribbon::spec::{Menu, TabKind, CONTEXT_TABS, TABS};
use crate::AppShell;

type Harness = egui_kittest::Harness<'static, AppShell>;

const TABLE_PAGE: &str = "Intro\n\n| Name | Qty |\n| --- | --- |\n| Apple | 3 |\n| Pear | 12 |\n";

fn harness(width: f32) -> Harness {
    harness_at(width, false)
}

/// A harness with the Quick Access Toolbar above the ribbon, or below it.
fn harness_at(width: f32, below: bool) -> Harness {
    let mut shell = AppShell::new();
    shell.set_quick_access_below(below);
    shell.set_page_source(WELCOME_ID, TABLE_PAGE);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(width, 800.0))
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

/// The controls of the ribbon body: label and rect.
fn controls(harness: &Harness) -> Vec<(String, egui::Rect)> {
    use egui::accesskit::Role;
    let (top, bottom) = body_band(harness);
    harness
        .query_all(By::new().predicate(|node| {
            matches!(
                node.role(),
                Role::Button | Role::ComboBox | Role::TextInput | Role::CheckBox
            )
        }))
        .map(|node| {
            (
                node.accesskit_node().label().unwrap_or_default(),
                node.rect(),
            )
        })
        .filter(|(_, rect)| rect.min.y >= top - 0.5 && rect.max.y <= bottom + 0.5)
        .collect()
}

/// The vertical extent of the ribbon body: from the bottom of the tab strip down.
fn body_band(harness: &Harness) -> (f32, f32) {
    let top = tab_strip_bottom(harness);
    (top, top + crate::ribbon::BODY_HEIGHT + 0.5)
}

/// The bottom edge of the tab strip, found from the File tab.
fn tab_strip_bottom(harness: &Harness) -> f32 {
    harness
        .query_all(By::new().label(&tr("ribbon-tab-file")))
        .map(|node| node.rect().max.y)
        .fold(0.0, f32::max)
}

fn nested(a: egui::Rect, b: egui::Rect) -> bool {
    a.expand(0.5).contains_rect(b) || b.expand(0.5).contains_rect(a)
}

fn problems(harness: &Harness, width: f32, tab: &str) -> Vec<String> {
    let nodes = controls(harness);
    let mut found = Vec::new();
    let chevron = tr("ribbon-display-options");
    if !nodes.iter().any(|(label, _)| *label == chevron) {
        found.push(format!(
            "{tab} at {width}: no Ribbon Display Options chevron"
        ));
    }
    for (label, rect) in &nodes {
        if rect.max.x > width + 0.5 {
            found.push(format!(
                "{tab} at {width}: {label} ends at x={:.0}",
                rect.max.x
            ));
        }
    }
    for (i, (a, ra)) in nodes.iter().enumerate() {
        for (b, rb) in nodes.iter().skip(i + 1) {
            let overlap = ra.intersect(*rb);
            if overlap.is_positive()
                && overlap.width() > 1.0
                && overlap.height() > 1.0
                && !nested(*ra, *rb)
            {
                found.push(format!("{tab} at {width}: {a} overlaps {b}"));
            }
        }
    }
    found
}

fn check_every_tab(locale: Locale, below: bool) {
    with_locale(locale, || {
        for width in [1280.0, 1024.0, 800.0] {
            let mut harness = harness_at(width, below);
            // Put the caret in the table so the Table Layout tab shows too.
            let at =
                harness.get_by_label(&tr("region-canvas")).rect().min + egui::vec2(120.0, 135.0);
            harness.hover_at(at);
            harness.step();
            harness.get_by_label(&tr("region-canvas")).click();
            harness.run();
            let mut report = Vec::new();
            let mut checked = 0;
            for tab in TABS.iter().chain(CONTEXT_TABS) {
                if matches!(tab.kind, TabKind::Backstage(_)) {
                    continue;
                }
                let title = tab.title();
                let Some(node) = harness.query_all(By::new().label(&title)).next() else {
                    continue;
                };
                node.click();
                harness.run();
                report.extend(problems(&harness, width, &title));
                checked += 1;
            }
            assert!(checked >= 7, "only {checked} tabs checked");
            assert_eq!(report, Vec::<String>::new());
        }
    });
}

#[test]
fn every_tab_fits_at_common_widths_in_english() {
    check_every_tab(Locale::EnUs, false);
}

#[test]
fn every_tab_fits_at_common_widths_in_the_pseudo_locale() {
    check_every_tab(Locale::Pseudo, false);
}

#[test]
fn every_tab_fits_with_the_toolbar_below_the_ribbon() {
    check_every_tab(Locale::EnUs, true);
    check_every_tab(Locale::Pseudo, true);
}

/// The Draw tab group that holds the Eraser button (a split button).
fn eraser_group_title() -> String {
    for tab in TABS {
        if let TabKind::Groups(groups) = tab.kind {
            for group in groups {
                if group
                    .buttons()
                    .any(|b| b.command == notecraft_engine::cmd::ids::DRAW_ERASER)
                {
                    return group.title();
                }
            }
        }
    }
    String::new()
}

/// The dropdown button of the collapsed group called `title`, in the ribbon body.
fn dropdown<'h>(harness: &'h Harness, title: &'h str) -> Option<egui_kittest::Node<'h>> {
    let top = tab_strip_bottom(harness);
    harness.query_all(By::new().label(title)).find(|node| {
        node.accesskit_node().role() == egui::accesskit::Role::Button && node.rect().min.y >= top
    })
}

#[test]
fn a_collapsed_group_opens_its_controls_in_a_popup() {
    let title = eraser_group_title();
    assert!(!title.is_empty());
    let mut harness = harness(800.0);
    harness.get_by_label("Draw").click();
    harness.run();
    assert!(
        dropdown(&harness, &title).is_some(),
        "{title} is not collapsed"
    );
    // Its controls are not on the ribbon until the popup opens.
    assert!(harness.query_by_label("Eraser").is_none());
    dropdown(&harness, &title).unwrap().click();
    harness.run();
    harness.get_by_label("Eraser").click();
    harness.run();
    let tool = format!("{:?}", harness.state().session().ink().tool());
    assert!(tool.contains("Eraser"), "Eraser did not run: {tool}");
    // The popup closed after the command.
    assert!(harness.query_by_label("Eraser").is_none());
}

#[test]
fn a_collapsed_group_tells_a_screen_reader_what_it_holds() {
    let title = eraser_group_title();
    let mut harness = harness(800.0);
    harness.get_by_label("Draw").click();
    harness.run();
    let node = dropdown(&harness, &title).expect("collapsed at 800");
    let description = node.accesskit_node().description().unwrap_or_default();
    assert!(description.contains("Eraser"), "{description}");
}

#[test]
fn groups_expand_again_when_the_window_widens() {
    let title = eraser_group_title();
    let mut harness = harness(800.0);
    harness.get_by_label("Draw").click();
    harness.run();
    assert!(harness.query_by_label("Eraser").is_none());
    harness.set_size(egui::vec2(1600.0, 800.0));
    harness.run();
    assert!(harness.query_by_label("Eraser").is_some());
    assert!(dropdown(&harness, &title).is_none());
}

#[test]
fn every_collapsed_groups_popup_names_its_buttons() {
    let mut harness = harness(560.0);
    let mut opened = 0;
    for tab in TABS {
        let TabKind::Groups(groups) = tab.kind else {
            continue;
        };
        harness.get_by_label(&tab.title()).click();
        harness.run();
        for group in groups {
            let title = group.title();
            let Some(node) = dropdown(&harness, &title) else {
                continue;
            };
            node.click();
            harness.run();
            opened += 1;
            for button in group.buttons() {
                if matches!(button.menu, Menu::Combo(_)) {
                    continue;
                }
                assert!(
                    harness.query_all(By::new().label(&button.text())).count() > 0,
                    "{}: {} missing from the {title} popup",
                    tab.title(),
                    button.text()
                );
            }
            harness.key_press(egui::Key::Escape);
            harness.run();
        }
    }
    assert!(opened >= 3, "only {opened} groups had collapsed");
}

#[test]
fn groups_that_cannot_fit_move_into_more_options_and_still_work() {
    let more = tr("ribbon-more-options");
    let mut harness = harness(420.0);
    harness.get_by_label("Draw").click();
    harness.run();
    let top = tab_strip_bottom(&harness);
    let button = harness
        .query_all(By::new().label(&more))
        .find(|node| node.rect().min.y >= top)
        .expect("More Options button");
    // "Full Page View" is one of the last groups: it is in the popup, not on the ribbon.
    assert!(harness.query_by_label("Full Page View").is_none());
    button.click();
    harness.run();
    harness.get_by_label("Full Page View").click();
    harness.run();
    assert!(harness.state().session().view().full_page);
}

#[test]
fn a_menu_button_inside_a_collapsed_group_opens_its_menu() {
    // Add is a dropdown button: its menu opens while the group's popup is up.
    let title = eraser_group_title();
    let mut harness = harness(800.0);
    harness.get_by_label("Draw").click();
    harness.run();
    dropdown(&harness, &title).unwrap().click();
    harness.run();
    let before = harness.state().session().ink().tools().len();
    harness.get_by_label("Add").click();
    harness.run();
    harness.get_by_label("Pen").click();
    harness.run();
    assert_eq!(harness.state().session().ink().tools().len(), before + 1);
}
