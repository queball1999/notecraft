//! A new, empty page shows only the title area: no container box and no caret in the body.
//! The implicit container exists in the model (so the caret has a place to go) but is drawn
//! only while the caret is in it (fix/empty-new-page-canvas, docs/markdown.md section 3.3).

use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::app_shell::AppShell;

type Harness = egui_kittest::Harness<'static, AppShell>;

const PAGE: &str = notecraft_engine::mock::WELCOME_ID;

fn harness(text: &str) -> Harness {
    let mut shell = AppShell::new();
    shell.set_page_source(PAGE, text);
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

fn text(harness: &Harness) -> String {
    harness
        .state()
        .session()
        .page_text(PAGE)
        .unwrap_or_default()
        .to_owned()
}

fn boxes(harness: &Harness) -> usize {
    harness.state().canvas().seen().boxes.len()
}

fn caret(harness: &Harness) -> bool {
    harness.state().session().text_cursor().is_some()
}

fn canvas_origin(harness: &Harness) -> egui::Pos2 {
    harness.get_by_label("Canvas").rect().min
}

fn click_page(harness: &mut Harness, x: f32, y: f32) {
    let at = canvas_origin(harness) + egui::vec2(x, y);
    harness.hover_at(at);
    harness.step();
    harness.drag_at(at);
    harness.step();
    harness.drop_at(at);
    harness.step();
    harness.step();
}

fn double_click_page(harness: &mut Harness, x: f32, y: f32) {
    let at = canvas_origin(harness) + egui::vec2(x, y);
    harness.hover_at(at);
    harness.step();
    for pressed in [true, false, true, false] {
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.step();
    harness.step();
}

fn type_text(harness: &mut Harness, s: &str) {
    harness.event(egui::Event::Text(s.to_owned()));
    harness.step();
}

fn command(harness: &mut Harness, id: &str, args: serde_json::Value) {
    assert!(harness.state_mut().dispatch(id, args), "{id} failed");
    harness.run();
}

/// Click the title (which starts editing it) and press `key`.
fn title_key(harness: &mut Harness, key: egui::Key) {
    click_page(harness, 80.0, 50.0);
    harness.run();
    harness.key_press(key);
    harness.run();
}

#[test]
fn a_new_page_has_no_container_box_and_no_caret() {
    let harness = harness("");
    assert_eq!(boxes(&harness), 0);
    assert!(!caret(&harness));
    assert_eq!(text(&harness), "");
}

#[test]
fn a_single_click_on_the_empty_canvas_makes_nothing() {
    let mut harness = harness("");
    click_page(&mut harness, 200.0, 150.0);
    assert_eq!(boxes(&harness), 0);
    assert!(!caret(&harness));
    assert_eq!(text(&harness), "");
}

#[test]
fn a_double_click_on_the_empty_canvas_makes_a_container() {
    let mut harness = harness("");
    double_click_page(&mut harness, 300.0, 300.0);
    assert!(text(&harness).contains("notecraft:container id=c1"));
    assert_eq!(boxes(&harness), 1);
    assert!(caret(&harness));
    type_text(&mut harness, "note");
    assert!(text(&harness).ends_with("-->\nnote"));
}

#[test]
fn enter_from_the_title_makes_the_implicit_container_and_focuses_it() {
    let mut harness = harness("");
    title_key(&mut harness, egui::Key::Enter);
    assert!(caret(&harness));
    assert_eq!(boxes(&harness), 1);
    // The file does not change until something is typed, and typing goes into the body.
    assert_eq!(text(&harness), "");
    type_text(&mut harness, "hello");
    assert_eq!(text(&harness), "hello");
    assert!(!text(&harness).contains("notecraft:container"));
}

#[test]
fn down_from_the_title_does_the_same() {
    let mut harness = harness("");
    title_key(&mut harness, egui::Key::ArrowDown);
    assert!(caret(&harness));
    assert_eq!(boxes(&harness), 1);
    type_text(&mut harness, "x");
    assert_eq!(text(&harness), "x");
}

#[test]
fn leaving_the_blank_implicit_container_removes_it() {
    let mut harness = harness("");
    title_key(&mut harness, egui::Key::Enter);
    assert_eq!(boxes(&harness), 1);
    click_page(&mut harness, 300.0, 500.0);
    assert!(!caret(&harness));
    assert_eq!(boxes(&harness), 0);
    assert_eq!(text(&harness), "");
}

#[test]
fn typing_then_leaving_keeps_the_container() {
    let mut harness = harness("");
    title_key(&mut harness, egui::Key::Enter);
    type_text(&mut harness, "kept");
    click_page(&mut harness, 300.0, 500.0);
    assert!(!caret(&harness));
    assert_eq!(boxes(&harness), 1);
    assert_eq!(text(&harness), "kept");
}

#[test]
fn a_double_click_while_the_blank_container_has_the_caret_adds_one_container() {
    let mut harness = harness("");
    title_key(&mut harness, egui::Key::Enter);
    double_click_page(&mut harness, 300.0, 500.0);
    let source = text(&harness);
    assert!(source.contains("id=c1"), "{source:?}");
    assert_eq!(boxes(&harness), 1, "{source:?}");
}

#[test]
fn paste_on_an_empty_page_makes_the_container_and_undo_empties_it() {
    let mut harness = harness("");
    command(
        &mut harness,
        "edit.paste_text_only",
        json!({ "text": "pasted" }),
    );
    assert_eq!(text(&harness), "pasted");
    assert_eq!(boxes(&harness), 1);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert_eq!(text(&harness), "");
    click_page(&mut harness, 300.0, 500.0);
    assert_eq!(boxes(&harness), 0);
}

#[test]
fn a_paste_event_and_inserts_work_on_an_empty_page() {
    let mut harness = harness("");
    title_key(&mut harness, egui::Key::Enter);
    harness.event(egui::Event::Paste("**x**".to_owned()));
    harness.run();
    assert_eq!(text(&harness), "**x**");
    assert_eq!(boxes(&harness), 1);

    let mut harness = self::harness("");
    command(
        &mut harness,
        "insert.table",
        json!({ "rows": 2, "columns": 2 }),
    );
    assert!(text(&harness).contains('|'), "{:?}", text(&harness));
    assert_eq!(boxes(&harness), 1);

    let mut harness = self::harness("");
    command(&mut harness, "insert.date", json!({}));
    assert!(!text(&harness).trim().is_empty());
    assert_eq!(boxes(&harness), 1);

    let mut harness = self::harness("");
    command(&mut harness, "insert.equation", json!({ "latex": "x^2" }));
    assert!(text(&harness).contains("x^2"), "{:?}", text(&harness));
    assert_eq!(boxes(&harness), 1);
}

#[test]
fn a_page_with_markerless_text_still_shows_its_container() {
    let harness = harness("Some text\n");
    assert_eq!(boxes(&harness), 1);
}

#[test]
fn a_page_with_only_markers_has_no_implicit_container() {
    let harness = harness("<!-- notecraft:container id=c1 -->\nhello\n");
    assert_eq!(boxes(&harness), 1);
}
