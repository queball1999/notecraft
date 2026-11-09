//! Tests for table insert, cell moves, and the Table tab commands (PR 3.4).

use serde_json::{json, Value};

use super::*;
use crate::session::TextCursor;
use crate::undo::tests::session_with_pages;

const PAGE: &str = "p1";
const SAMPLE: &str =
    "Intro\n\n| Name | Qty |\n| --- | ---: |\n| Apple | 3 |\n| Pear | 12 |\n\nAfter\n";

fn session(text: &str) -> Session {
    let mut session = session_with_pages();
    session.set_page_source(PAGE, text);
    session
}

fn run(session: &mut Session, id: &str, args: Value) -> Value {
    match Registry::builtin().run(session, id, args) {
        Ok(out) => out.value,
        Err(err) => panic!("{id} failed: {err}"),
    }
}

fn text(session: &Session) -> String {
    session.page_text(PAGE).unwrap_or_default().to_owned()
}

fn caret(session: &mut Session, at: usize) {
    run(session, "text.set_caret", json!({ "at": at }));
}

fn cursor(session: &Session) -> TextCursor {
    session.text_cursor().expect("a caret")
}

fn selected(session: &Session) -> String {
    let t = text(session);
    t[cursor(session).range()].to_owned()
}

fn in_cell(session: &mut Session, needle: &str) {
    let at = text(session).find(needle).expect("needle");
    caret(session, at + 1);
}

fn applied(value: &Value) -> bool {
    value["applied"].as_bool().unwrap_or(false)
}

#[test]
fn insert_table_adds_a_padded_table_with_blank_lines_and_the_caret_in_the_first_cell() {
    let mut s = session("Hello\n");
    caret(&mut s, 5);
    let out = run(&mut s, "insert.table", json!({ "rows": 2, "columns": 3 }));
    assert!(applied(&out));
    assert_eq!(
        text(&s),
        "Hello\n\n|     |     |     |\n| --- | --- | --- |\n|     |     |     |\n|     |     |     |\n"
    );
    // The caret is in the first visible cell (the first body row).
    let at = cursor(&s).head;
    assert_eq!(text(&s).get(..at).map(|t| t.lines().count()), Some(5));
    assert!(cursor(&s).is_caret());
    // One undo removes it all.
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(text(&s), "Hello\n");
    run(&mut s, "edit.redo", Value::Null);
    assert!(text(&s).contains("| --- |"));
}

#[test]
fn insert_table_in_the_middle_of_a_paragraph_splits_it_and_the_table_parses() {
    let mut s = session("Alpha beta\n");
    caret(&mut s, 6);
    run(&mut s, "insert.table", json!({ "rows": 1, "columns": 2 }));
    let t = text(&s);
    assert!(t.starts_with("Alpha \n\n|"));
    assert!(t.contains("\n\nbeta"));
    let doc = notecraft_markdown::parse(&t);
    let tables = doc
        .blocks
        .iter()
        .filter(|b| matches!(b.kind, notecraft_markdown::BlockKind::Table(_)))
        .count();
    assert_eq!(tables, 1);
}

#[test]
fn insert_table_defaults_to_two_by_two_and_checks_its_size() {
    let mut s = session("");
    run(&mut s, "insert.table", Value::Null);
    assert_eq!(text(&s).lines().count(), 4);
    for bad in [
        json!({ "rows": 0, "columns": 2 }),
        json!({ "rows": 2, "columns": 65 }),
        json!({ "rows": "x" }),
        json!({ "rows": 201, "columns": 2 }),
    ] {
        assert!(Registry::builtin()
            .run(&mut s, "insert.table", bad)
            .is_err());
    }
}

#[test]
fn insert_table_inside_a_table_does_nothing() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Apple");
    let before = text(&s);
    let out = run(&mut s, "insert.table", json!({ "rows": 2, "columns": 2 }));
    assert!(!applied(&out));
    assert_eq!(text(&s), before);
}

#[test]
fn tab_moves_through_the_cells_and_selects_their_text() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Name");
    run(&mut s, "text.tab", json!({}));
    assert_eq!(selected(&s), "Qty");
    run(&mut s, "text.tab", json!({}));
    assert_eq!(selected(&s), "Apple");
    run(&mut s, "text.tab", json!({}));
    assert_eq!(selected(&s), "3");
    run(&mut s, "text.tab", json!({ "shift": true }));
    assert_eq!(selected(&s), "Apple");
    run(&mut s, "text.tab", json!({ "shift": true }));
    assert_eq!(selected(&s), "Qty");
    // Moving does not touch the text or the undo stack.
    assert_eq!(text(&s), SAMPLE);
    assert!(!s.can_undo());
}

#[test]
fn typing_after_tab_replaces_the_cell_text() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Name");
    run(&mut s, "text.tab", json!({}));
    run(&mut s, "text.insert", json!({ "text": "Count" }));
    assert!(text(&s).contains("| Name | Count |"));
}

#[test]
fn tab_in_the_last_cell_adds_a_row_and_pads_only_this_table() {
    let page = "| keep   |  tidy |\n|---|---|\n| x | y |\n\n| Name | Qty |\n| --- | --- |\n| Apple | 3 |\n";
    let mut s = session(page);
    in_cell(&mut s, "Apple");
    run(&mut s, "text.tab", json!({}));
    assert_eq!(selected(&s), "3");
    let out = run(&mut s, "text.tab", json!({}));
    assert!(applied(&out));
    let t = text(&s);
    // The first table keeps its bytes; the rewritten one is padded.
    assert!(t.starts_with("| keep   |  tidy |\n|---|---|\n| x | y |\n\n"));
    assert!(t.ends_with("| Name  | Qty |\n| ----- | --- |\n| Apple | 3   |\n|       |     |\n"));
    // The caret is in the first cell of the new row.
    let at = cursor(&s).head;
    assert_eq!(t.get(..at).map(|p| p.lines().count()), Some(8));
    // One undo step for the new row.
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(text(&s), page);
}

#[test]
fn shift_tab_in_the_first_cell_stays() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Name");
    let out = run(&mut s, "text.tab", json!({ "shift": true }));
    assert!(!applied(&out));
    assert_eq!(text(&s), SAMPLE);
}

#[test]
fn enter_in_a_cell_moves_down_a_row_and_adds_one_after_the_last() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Qty");
    run(&mut s, "text.enter", json!({}));
    assert_eq!(selected(&s), "3");
    run(&mut s, "text.enter", json!({ "soft": true }));
    assert_eq!(selected(&s), "12");
    assert_eq!(text(&s), SAMPLE);
    run(&mut s, "text.enter", json!({}));
    assert!(text(&s).contains("|       |     |"));
    // Enter outside a table still starts a paragraph.
    caret(&mut s, 5);
    run(&mut s, "text.enter", json!({}));
    assert!(text(&s).starts_with("Intro\n\n\n"));
}

#[test]
fn rows_insert_above_and_below_with_undo() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Pear");
    run(&mut s, "table.insert_above", json!({}));
    assert!(text(&s).contains("| Apple |   3 |\n|       |     |\n| Pear  |  12 |"));
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(text(&s), SAMPLE);
    in_cell(&mut s, "Apple");
    run(&mut s, "table.insert_below", json!({}));
    assert!(text(&s).contains("| Apple |   3 |\n|       |     |\n| Pear  |  12 |"));
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(text(&s), SAMPLE);
}

#[test]
fn columns_insert_left_and_right_and_delete() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Qty");
    run(&mut s, "table.insert_left", json!({}));
    assert!(text(&s).contains("| Name  |     | Qty |"));
    run(&mut s, "table.delete_columns", json!({}));
    assert!(text(&s).contains("| Name  | Qty |") || text(&s).contains("| Name  |     |"));
    for _ in 0..2 {
        run(&mut s, "edit.undo", Value::Null);
    }
    assert_eq!(text(&s), SAMPLE);
    in_cell(&mut s, "Qty");
    run(&mut s, "table.insert_right", json!({}));
    assert!(text(&s).contains("| Name  | Qty |     |"));
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(text(&s), SAMPLE);
}

#[test]
fn delete_rows_removes_the_selected_rows_and_the_last_row_removes_the_table() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Apple");
    run(&mut s, "table.delete_rows", json!({}));
    let t = text(&s);
    assert!(!t.contains("Apple") && t.contains("Pear"));
    in_cell(&mut s, "Pear");
    run(&mut s, "table.delete_rows", json!({}));
    // Only the header is left; deleting its row removes the table.
    assert_eq!(
        text(&s),
        "Intro\n\n| Name | Qty |\n| ---- | --: |\n\nAfter\n"
    );
    in_cell(&mut s, "Name");
    run(&mut s, "table.delete_rows", json!({}));
    assert_eq!(text(&s), "Intro\n\nAfter\n");
    run(&mut s, "edit.undo", Value::Null);
    assert!(text(&s).contains("Name"));
}

#[test]
fn delete_rows_covers_every_row_a_selection_touches() {
    let page = "| A |\n| - |\n| 1 |\n| 2 |\n| 3 |\n";
    let mut s = session(page);
    let t = text(&s);
    let (a, b) = (t.find("1").expect("1"), t.find("2").expect("2"));
    caret(&mut s, a);
    run(&mut s, "text.set_caret", json!({ "at": b, "extend": true }));
    run(&mut s, "table.delete_rows", json!({}));
    let t = text(&s);
    assert!(!t.contains("| 1 |") && !t.contains("| 2 |") && t.contains("3"));
}

#[test]
fn delete_table_removes_the_table_and_undoes() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Pear");
    run(&mut s, "table.delete", json!({}));
    assert_eq!(text(&s), "Intro\n\nAfter\n");
    assert_eq!(cursor(&s).head, 7);
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(text(&s), SAMPLE);
}

#[test]
fn select_cell_row_column_and_table() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Apple");
    run(&mut s, "table.select_cell", json!({}));
    assert_eq!(selected(&s), "Apple");
    run(&mut s, "table.select_row", json!({}));
    assert_eq!(selected(&s), "Apple | 3");
    in_cell(&mut s, "Apple");
    run(&mut s, "table.select_column", json!({}));
    assert_eq!(
        selected(&s),
        "Name | Qty |\n| --- | ---: |\n| Apple | 3 |\n| Pear"
    );
    run(&mut s, "table.select", json!({}));
    assert!(selected(&s).starts_with("Name") && selected(&s).ends_with("12"));
    // Selecting changes nothing in the text.
    assert_eq!(text(&s), SAMPLE);
}

#[test]
fn delete_columns_uses_the_block_between_anchor_and_caret() {
    let page = "| A | B | C |\n| - | - | - |\n| 1 | 2 | 3 |\n";
    let mut s = session(page);
    let t = text(&s);
    caret(&mut s, t.find('A').expect("a"));
    run(
        &mut s,
        "text.set_caret",
        json!({ "at": t.find('B').expect("b"), "extend": true }),
    );
    run(&mut s, "table.delete_columns", json!({}));
    let t = text(&s);
    assert!(t.contains("| C   |") && !t.contains("| A") && !t.contains("| B"));
    assert!(t.contains("| 3   |"));
}

#[test]
fn the_header_row_toggles() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Apple");
    run(&mut s, "table.header_row", json!({}));
    let off = text(&s);
    assert!(off.contains("|       |     |\n| ----- |"), "{off}");
    assert!(off.contains("| Name  | Qty |"));
    run(&mut s, "table.header_row", json!({}));
    assert!(text(&s).contains("| Name  | Qty |\n| ----- | --: |\n| Apple |"));
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(text(&s), off);
}

#[test]
fn align_sets_the_column_and_the_writer_pads_it() {
    let mut s = session(SAMPLE);
    in_cell(&mut s, "Name");
    run(&mut s, "table.align", json!({ "align": "center" }));
    let t = text(&s);
    assert!(t.contains("| :---: | --: |"), "{t}");
    run(&mut s, "table.align", json!({ "align": "right" }));
    assert!(text(&s).contains("| ----: | --: |"));
    run(&mut s, "table.align", json!({ "align": "none" }));
    assert!(text(&s).contains("| ----- | --: |"));
    assert!(Registry::builtin()
        .run(&mut s, "table.align", json!({ "align": "diagonal" }))
        .is_err());
    // The page still parses as one table with the same cells.
    let t = text(&s);
    let doc = notecraft_markdown::parse(&t);
    assert!(doc.blocks.iter().any(
        |b| matches!(&b.kind, notecraft_markdown::BlockKind::Table(tb) if tb.rows.len() == 2)
    ));
}

#[test]
fn table_commands_do_nothing_outside_a_table() {
    let mut s = session(SAMPLE);
    caret(&mut s, 2);
    for id in [
        "table.insert_above",
        "table.insert_below",
        "table.insert_left",
        "table.insert_right",
        "table.delete_rows",
        "table.delete_columns",
        "table.delete",
        "table.select_cell",
        "table.select_row",
        "table.select_column",
        "table.select",
        "table.header_row",
    ] {
        let out = run(&mut s, id, json!({}));
        assert!(!applied(&out), "{id}");
    }
    assert_eq!(text(&s), SAMPLE);
}

#[test]
fn cell_formatting_survives_a_rewrite() {
    let page = "| **Bold** | `code` |\n| --- | --- |\n| [[Page]] | ==hi== |\n";
    let mut s = session(page);
    in_cell(&mut s, "Bold");
    run(&mut s, "table.insert_below", json!({}));
    let t = text(&s);
    assert!(t.contains("**Bold**") && t.contains("`code`") && t.contains("[[Page]]"));
    assert!(t.contains("==hi=="));
}

#[test]
fn a_crlf_page_keeps_its_line_endings() {
    let page = "| a | b |\r\n| - | - |\r\n| 1 | 2 |\r\n";
    let mut s = session(page);
    in_cell(&mut s, "1");
    run(&mut s, "table.insert_below", json!({}));
    let t = text(&s);
    assert!(!t.replace("\r\n", "").contains('\n'));
    assert!(t.matches("\r\n").count() >= 4);
}
