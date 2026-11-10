//! Layout check in the pseudo-locale `en-XA` (PR 3.11): every ribbon tab renders at 1280
//! points wide with accented text about a third longer than English. A clipped or overlapping
//! label shows as a bracket cut off at the end. The test reports what overflows (run with
//! `-- --nocapture` to read it) and fails only on a panic or when the pseudo text is missing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::{By, NodeT, Queryable};
use notecraft_i18n::{with_locale, Locale};

use crate::ribbon::spec::{TabKind, TABS};
use crate::AppShell;

const WINDOW: egui::Vec2 = egui::vec2(1280.0, 800.0);
/// Bottom edge of the ribbon at the default size, in points (tab strip plus body).
const RIBBON_BOTTOM: f32 = 190.0;

fn harness() -> egui_kittest::Harness<'static, AppShell> {
    egui_kittest::Harness::builder()
        .with_size(WINDOW)
        .build_ui_state(
            |ui, shell: &mut AppShell| {
                shell.logic(ui.ctx());
                shell.ui(ui);
            },
            AppShell::new(),
        )
}

/// What sticks out of the window, or overlaps its neighbor, after the current frame.
fn problems(harness: &egui_kittest::Harness<'static, AppShell>, tab: &str) -> Vec<String> {
    let nodes: Vec<(String, egui::Rect)> = harness
        .query_all(
            By::new().predicate(|node| node.label().is_some_and(|label| label.starts_with('['))),
        )
        .map(|node| {
            (
                node.accesskit_node().label().unwrap_or_default(),
                node.rect(),
            )
        })
        // The ribbon band only: the panes and the canvas have regions that contain others.
        .filter(|(_, rect)| rect.max.y < RIBBON_BOTTOM && rect.width() < 600.0)
        .collect();
    let mut found = Vec::new();
    for (label, rect) in &nodes {
        if rect.max.x > WINDOW.x + 0.5 {
            found.push(format!("{tab}: {label} ends at x={:.0}", rect.max.x));
        }
    }
    for (i, (a, ra)) in nodes.iter().enumerate() {
        for (b, rb) in nodes.iter().skip(i + 1) {
            let overlap = ra.intersect(*rb);
            if overlap.is_positive() && overlap.width() > 2.0 && overlap.height() > 2.0 {
                // A button and its own label share a rect; only report different widgets.
                if ra != rb && !a.contains(b.as_str()) && !b.contains(a.as_str()) {
                    found.push(format!("{tab}: {a} overlaps {b}"));
                }
            }
        }
    }
    found
}

#[test]
fn every_ribbon_tab_lays_out_in_the_pseudo_locale() {
    with_locale(Locale::Pseudo, || {
        let mut harness = harness();
        harness.run();
        let mut report = Vec::new();
        for tab in TABS {
            if matches!(tab.kind, TabKind::Backstage(_)) {
                continue;
            }
            let title = tab.title();
            assert!(title.starts_with('[') && title.ends_with(']'), "{title}");
            harness.get_by_label(&title).click();
            harness.run();
            report.extend(problems(&harness, &title));
        }
        // The pseudo text reached the screen: the status bar and the ribbon both carry it.
        assert!(
            harness
                .query_all(
                    By::new()
                        .predicate(|node| node.label().is_some_and(|label| label.starts_with('[')))
                )
                .count()
                > 20
        );
        for line in &report {
            eprintln!("pseudo-locale layout: {line}");
        }
        eprintln!("pseudo-locale layout: {} problems", report.len());
    });
}

#[test]
fn english_is_unchanged_outside_the_pseudo_locale() {
    let mut harness = harness();
    harness.run();
    let _ = harness.get_by_label("Home");
    assert!(harness
        .query_all(
            By::new().predicate(|node| node.label().is_some_and(|label| label.starts_with('[')))
        )
        .next()
        .is_none());
}
