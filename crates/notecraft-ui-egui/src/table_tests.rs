//! Table and spell check tests with the egui_kittest harness (PR 3.4): the Insert > Table grid
//! picker and size dialog, the Table Layout tab, Tab between cells, and the suggestion menu.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::Queryable;
use notecraft_engine::mock::WELCOME_ID;
use serde_json::json;

use crate::AppShell;

type Harness = egui_kittest::Harness<'static, AppShell>;

const TABLE_PAGE: &str = "Intro\n\n| Name | Qty |\n| --- | --- |\n| Apple | 3 |\n| Pear | 12 |\n";

fn harness(text: &str) -> Harness {
    let mut shell = AppShell::new();
    shell.set_page_source(WELCOME_ID, text);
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
        .page_text(WELCOME_ID)
        .unwrap_or_default()
        .to_owned()
}

fn command(harness: &mut Harness, id: &str, args: serde_json::Value) {
    assert!(harness.state_mut().dispatch(id, args), "{id} failed");
    harness.run();
}

/// Click the first line (puts the caret in the page and gives the canvas the keyboard).
fn focus_canvas(harness: &mut Harness) {
    let at = harness.get_by_label("Canvas").rect().min + egui::vec2(120.0, 135.0);
    harness.hover_at(at);
    harness.step();
    harness.drag_at(at);
    harness.step();
    harness.drop_at(at);
    harness.step();
    harness.step();
}

fn caret_in(harness: &mut Harness, needle: &str) {
    let at = text(harness).find(needle).unwrap() + 1;
    command(harness, "text.set_caret", json!({ "at": at }));
}

fn open_table_menu(harness: &mut Harness) {
    harness.get_by_label("Insert").click();
    harness.run();
    harness.get_by_label("Table").click();
    harness.run();
}

#[test]
fn the_grid_picker_inserts_the_hovered_size_as_one_undo_step() {
    let mut harness = harness("Hello\n");
    focus_canvas(&mut harness);
    command(&mut harness, "text.set_caret", json!({ "at": 5 }));
    open_table_menu(&mut harness);
    let grid = harness.get_by_label("Table size").rect();
    // The grid is 10 by 8 cells: pick the cell in the third column and second row.
    let cell = 18.0;
    let at = grid.min + egui::vec2(2.5 * cell, 1.5 * cell);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.step();
    harness.drop_at(at);
    harness.run();
    let page = text(&harness);
    let lines: Vec<&str> = page.lines().collect();
    // Hello, blank, a hidden header, the delimiter, and two body rows of three cells.
    assert_eq!(lines.len(), 6, "{page}");
    assert_eq!(lines[2].matches('|').count(), 4);
    assert!(lines[3].contains("---"));
    command(&mut harness, "edit.undo", json!(null));
    assert_eq!(text(&harness), "Hello\n");
}

#[test]
fn the_grid_stops_at_ten_by_eight() {
    let mut harness = harness("Hello\n");
    open_table_menu(&mut harness);
    let grid = harness.get_by_label("Table size").rect();
    let cell = 18.0;
    assert!((grid.height() / cell - 8.0).abs() < 0.01);
    let at = grid.min + egui::vec2(179.0, 143.0);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.step();
    harness.drop_at(at);
    harness.run();
    let page = text(&harness);
    assert_eq!(page.lines().count(), 12, "{page}");
    assert_eq!(page.lines().nth(2).unwrap().matches('|').count(), 11);
}

#[test]
fn the_size_dialog_inserts_a_typed_size_and_refuses_a_bad_one() {
    let mut harness = harness("Hello\n");
    focus_canvas(&mut harness);
    command(&mut harness, "text.set_caret", json!({ "at": 5 }));
    open_table_menu(&mut harness);
    harness.get_by_label("Insert Table").click();
    harness.run();
    assert!(harness.state().insert_table_open());
    // A bad size leaves OK disabled.
    let columns = harness.get_by_label("Number of columns:");
    columns.focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.event(egui::Event::Text("0".to_owned()));
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    assert!(harness.state().insert_table_open());
    assert_eq!(text(&harness), "Hello\n");
    // A good one inserts.
    harness.get_by_label("Number of columns:").focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.event(egui::Event::Text("5".to_owned()));
    harness.run();
    let rows = harness.get_by_label("Number of rows:");
    rows.focus();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.event(egui::Event::Text("12".to_owned()));
    harness.run();
    harness.get_by_label("OK").click();
    harness.run();
    assert!(!harness.state().insert_table_open());
    let page = text(&harness);
    // Hello, blank, the header, the delimiter, and 12 rows.
    assert_eq!(page.lines().count(), 16, "{page}");
    assert_eq!(page.lines().nth(2).unwrap().matches('|').count(), 6);
}

#[test]
fn the_table_layout_tab_shows_only_in_a_table_and_runs_its_commands() {
    let mut harness = harness(TABLE_PAGE);
    focus_canvas(&mut harness);
    assert!(harness.query_by_label("Table Layout").is_none());
    caret_in(&mut harness, "Apple");
    harness.run();
    harness.get_by_label("Table Layout").click();
    harness.run();
    assert_eq!(harness.state().ribbon().selected(), "Table Layout");
    harness.get_by_label("Insert Below").click();
    harness.run();
    assert!(
        text(&harness).contains("|       |     |"),
        "{}",
        text(&harness)
    );
    harness.get_by_label("Align Center").click();
    harness.run();
    assert!(text(&harness).contains(":---:"), "{}", text(&harness));
    harness.get_by_label("Header Row").click();
    harness.run();
    assert!(text(&harness)
        .lines()
        .any(|l| l.replace(['|', ' '], "").is_empty()));
    harness.get_by_label("Delete").click();
    harness.run();
    harness.get_by_label("Delete Table").click();
    harness.run();
    assert_eq!(text(&harness), "Intro\n\n");
    // With the table gone the tab goes and the ribbon is back on a regular tab.
    harness.run();
    assert!(harness.query_by_label("Table Layout").is_none());
    assert_eq!(harness.state().ribbon().selected(), "Home");
}

#[test]
fn leaving_the_table_hides_the_tab() {
    let mut harness = harness(TABLE_PAGE);
    focus_canvas(&mut harness);
    caret_in(&mut harness, "Apple");
    harness.run();
    assert!(harness.query_by_label("Table Layout").is_some());
    command(&mut harness, "text.set_caret", json!({ "at": 2 }));
    harness.run();
    assert!(harness.query_by_label("Table Layout").is_none());
}

#[test]
fn tab_and_shift_tab_move_between_cells_with_the_keyboard() {
    let mut harness = harness(TABLE_PAGE);
    focus_canvas(&mut harness);
    caret_in(&mut harness, "Name");
    let selected = |h: &Harness| {
        let t = text(h);
        t[h.state().session().text_cursor().unwrap().range()].to_owned()
    };
    harness.key_press(egui::Key::Tab);
    harness.run();
    assert_eq!(selected(&harness), "Qty");
    harness.key_press(egui::Key::Tab);
    harness.run();
    assert_eq!(selected(&harness), "Apple");
    harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Tab);
    harness.run();
    assert_eq!(selected(&harness), "Qty");
    harness.event(egui::Event::Text("Count".to_owned()));
    harness.run();
    assert!(text(&harness).contains("| Name | Count |"));
}

const SPELL_PAGE: &str = "The quik brown fox.\n\nA second paragraph here.\n";

#[test]
fn misspellings_are_marked_and_the_menu_offers_suggestions_ignore_and_add() {
    let mut harness = harness(SPELL_PAGE);
    harness.run();
    // The caret is in the page but not in the first paragraph, so it shows styled.
    focus_canvas(&mut harness);
    command(
        &mut harness,
        "text.set_caret",
        json!({ "at": SPELL_PAGE.len() - 2 }),
    );
    harness.run();
    let rect = harness.get_by_label("Canvas").rect();
    // "quik" sits at about x = 120 + 4 letters of "The " in the first line.
    let at = rect.min + egui::vec2(89.0, 132.0);
    harness.hover_at(at);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    assert!(harness.query_by_label("Ignore All").is_some());
    assert!(harness.query_by_label("Add to Dictionary").is_some());
    assert!(harness.query_by_label("quick").is_some());
    harness.get_by_label("quick").click();
    harness.run();
    assert!(
        text(&harness).starts_with("The quick brown fox."),
        "{}",
        text(&harness)
    );
    assert!(harness.query_by_label("Ignore All").is_none());
}

#[test]
fn ignore_all_and_add_to_dictionary_stop_the_marks_and_spelling_can_be_turned_off() {
    let mut harness = harness(SPELL_PAGE);
    focus_canvas(&mut harness);
    command(
        &mut harness,
        "text.set_caret",
        json!({ "at": SPELL_PAGE.len() - 2 }),
    );
    assert!(harness.state().session().misspelling_at(5).is_some());
    command(&mut harness, "spell.add", json!({ "word": "quik" }));
    assert!(harness.state().session().misspelling_at(5).is_none());
    assert_eq!(harness.state().session().user_words(), ["quik"]);
    // The Review > Spelling button is raised while checking is on, and toggles it.
    harness.get_by_label("Review").click();
    harness.run();
    harness.get_by_label("Spelling").click();
    harness.run();
    assert!(!harness.state().session().spelling_enabled());
}
