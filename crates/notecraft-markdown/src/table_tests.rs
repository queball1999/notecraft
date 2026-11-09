//! Tests for table text editing (PR 3.4).

use crate::parse;
use crate::table::*;
use crate::Align;

const SAMPLE: &str =
    "Intro\n\n| Name | Qty |\n| --- | ---: |\n| Apple | 3 |\n| Pear | 12 |\n\nAfter\n";

fn table(text: &str, at: usize) -> Option<TableText> {
    locate(text, &parse(text), at)
}

#[test]
fn a_table_is_found_by_any_offset_inside_it() {
    let start = SAMPLE.find("| Name").expect("start");
    let end = SAMPLE.find("\n\nAfter").expect("end");
    for at in [start, start + 4, end - 1, end] {
        let t = table(SAMPLE, at).expect("table");
        assert_eq!(t.span, start..end);
        assert_eq!(t.rows.len(), 3);
        assert_eq!(t.columns(), 2);
        assert_eq!(t.align, vec![Align::None, Align::Right]);
    }
    assert!(table(SAMPLE, 2).is_none());
    assert!(table(SAMPLE, end + 4).is_none());
}

#[test]
fn cells_are_found_by_offset_and_their_content_is_trimmed() {
    let t = table(SAMPLE, SAMPLE.find("Apple").expect("a")).expect("table");
    let apple = SAMPLE.find("Apple").expect("a");
    assert_eq!(t.cell_at(apple + 2), Some((1, 0)));
    assert_eq!(t.cell_at(SAMPLE.find(" 3 ").expect("3") + 1), Some((1, 1)));
    assert_eq!(t.cell_range((1, 0)).map(|r| &SAMPLE[r]), Some("Apple"));
    assert_eq!(t.cell_range((2, 1)).map(|r| &SAMPLE[r]), Some("12"));
    // A caret on the delimiter line counts as the header row.
    let dash = SAMPLE.find("---:").expect("dash");
    assert_eq!(t.cell_at(dash), Some((0, 1)));
    assert_eq!(t.cell_at(0), None);
}

#[test]
fn an_escaped_pipe_does_not_split_a_cell() {
    let text = "| a \\| b | c |\n| --- | --- |\n| 1 | 2 |\n";
    let t = table(text, 3).expect("table");
    assert_eq!(t.rows[0].len(), 2);
    assert_eq!(t.cell_range((0, 0)).map(|r| &text[r]), Some("a \\| b"));
}

#[test]
fn rows_without_outer_pipes_and_short_rows_parse() {
    let text = "a | b | c\n--- | --- | ---\n1 | 2\n";
    let t = table(text, 0).expect("table");
    assert_eq!(t.columns(), 3);
    assert_eq!(t.rows[1].len(), 2);
    let model = Model::from_text(text, &t);
    assert_eq!(model.rows[1], vec!["1", "2", ""]);
}

#[test]
fn not_a_table_gives_none() {
    assert!(parse_at("just text\nmore text", 0..19).is_none());
    assert!(parse_at("| a |\n| nope |", 0..14).is_none());
    // A table in a quote is left to the text editor.
    let quoted = "> | a |\n> | --- |\n> | 1 |\n";
    assert!(table(quoted, 4).is_none());
}

#[test]
fn an_empty_cell_has_a_caret_spot_after_the_first_space() {
    let text = "| a |   |\n| --- | --- |\n";
    let t = table(text, 1).expect("table");
    let r = t.cell_range((0, 1)).expect("cell");
    assert!(r.is_empty());
    assert_eq!(r.start, 6);
}

#[test]
fn a_new_table_renders_a_hidden_header_and_empty_rows() {
    let m = Model::empty(2, 3);
    let r = m.render("\n");
    assert_eq!(
        r.text,
        "|     |     |     |\n| --- | --- | --- |\n|     |     |     |\n|     |     |     |"
    );
    assert_eq!(r.cells.len(), 3);
    assert!(!m.has_header());
    // The first body cell is where the caret goes.
    let first = r.cells[1][0].start;
    assert_eq!(&r.text[..first].lines().count(), &3);
    let parsed = parse_at(&r.text, 0..r.text.len()).expect("parses");
    assert_eq!(parsed.rows.len(), 3);
    assert_eq!(parsed.columns(), 3);
    assert!(parsed.header_hidden(&r.text));
}

#[test]
fn render_pads_to_the_column_width_and_aligns() {
    let mut m = Model::from_text(SAMPLE, &table(SAMPLE, 10).expect("t"));
    m.set_align(0, 0, Align::Center);
    let r = m.render("\n");
    assert_eq!(
        r.text,
        "| Name  | Qty |\n| :---: | --: |\n| Apple |   3 |\n| Pear  |  12 |"
    );
    // It reads back as the same cells.
    let back = Model::from_text(&r.text, &parse_at(&r.text, 0..r.text.len()).expect("t"));
    assert_eq!(back.rows, m.rows);
    assert_eq!(back.align, vec![Align::Center, Align::Right]);
}

#[test]
fn the_cell_ranges_of_a_rendered_table_point_at_the_cell_text() {
    let m = Model::from_text(SAMPLE, &table(SAMPLE, 10).expect("t"));
    let r = m.render("\r\n");
    for (row, cells) in m.rows.iter().enumerate() {
        for (col, cell) in cells.iter().enumerate() {
            assert_eq!(&r.text[r.cells[row][col].clone()], cell);
        }
    }
    assert!(r.text.contains("\r\n"));
    assert!(!r.text.ends_with('\n'));
}

#[test]
fn rows_and_columns_insert_and_delete() {
    let t = table(SAMPLE, 10).expect("t");
    let mut m = Model::from_text(SAMPLE, &t);
    assert!(m.insert_row(2));
    assert_eq!(m.rows[2], vec!["", ""]);
    assert_eq!(m.rows[3][0], "Pear");
    // The header stays first.
    assert!(m.insert_row(0));
    assert_eq!(m.rows[0][0], "Name");
    assert_eq!(m.rows[1], vec!["", ""]);
    assert!(m.insert_column(1));
    assert_eq!(m.rows[0], vec!["Name", "", "Qty"]);
    assert_eq!(m.align, vec![Align::None, Align::None, Align::Right]);
    assert!(m.delete_columns(1, 1));
    assert_eq!(m.rows[0], vec!["Name", "Qty"]);
    assert!(!m.delete_columns(0, 5));
}

#[test]
fn deleting_rows_clears_the_header_and_deleting_all_removes_the_table() {
    let t = table(SAMPLE, 10).expect("t");
    let mut m = Model::from_text(SAMPLE, &t);
    assert!(m.delete_rows(0, 0));
    assert!(!m.has_header());
    assert_eq!(m.rows.len(), 3);
    assert_eq!(m.rows[1][0], "Apple");
    assert!(m.delete_rows(1, 1));
    assert_eq!(m.rows.len(), 2);
    assert_eq!(m.rows[1][0], "Pear");
    // The last visible row going leaves nothing.
    assert!(!m.delete_rows(1, 1));
    let mut all = Model::from_text(SAMPLE, &t);
    assert!(!all.delete_rows(0, 2));
}

#[test]
fn the_header_row_toggles_both_ways() {
    let t = table(SAMPLE, 10).expect("t");
    let mut m = Model::from_text(SAMPLE, &t);
    assert!(m.has_header());
    assert!(m.toggle_header());
    assert!(!m.has_header());
    assert_eq!(m.rows[1], vec!["Name", "Qty"]);
    assert_eq!(m.rows.len(), 4);
    assert!(m.toggle_header());
    assert!(m.has_header());
    assert_eq!(m.rows, Model::from_text(SAMPLE, &t).rows);
    // Nothing to promote.
    let mut lone = Model::empty(1, 2);
    lone.rows.truncate(1);
    assert!(!lone.toggle_header());
}

#[test]
fn limits_are_kept() {
    let m = Model::empty(5000, 500);
    assert_eq!(m.columns(), MAX_COLUMNS);
    assert_eq!(m.row_count(), MAX_ROWS);
    let mut wide = Model::empty(1, MAX_COLUMNS);
    assert!(!wide.insert_column(0));
    let mut tall = Model::empty(MAX_ROWS, 2);
    assert!(!tall.insert_row(1));
}

#[test]
fn tab_and_enter_steps() {
    // 3 rows (header hidden), 2 columns.
    assert_eq!(tab_step((1, 0), 3, 2, true, false), Step::Cell((1, 1)));
    assert_eq!(tab_step((1, 1), 3, 2, true, false), Step::Cell((2, 0)));
    assert_eq!(tab_step((2, 1), 3, 2, true, false), Step::NewRow);
    assert_eq!(tab_step((2, 0), 3, 2, true, true), Step::Cell((1, 1)));
    assert_eq!(tab_step((1, 0), 3, 2, true, true), Step::Stay);
    assert_eq!(tab_step((1, 0), 3, 2, false, true), Step::Cell((0, 1)));
    assert_eq!(enter_step((1, 1), 3), Step::Cell((2, 1)));
    assert_eq!(enter_step((2, 1), 3), Step::NewRow);
}

#[test]
fn hostile_input_does_not_panic() {
    let pipes = format!("{}\n{}\n", "|".repeat(5000), "|-".repeat(5000));
    assert!(parse_at(&pipes, 0..pipes.len()).is_none());
    let weird = "|\u{301}a|\n|:|\n";
    let _ = parse_at(weird, 0..weird.len());
    let _ = parse_at("", 0..0);
    let _ = parse_at("x", 5..9);
    let rows = format!("| a |\n| - |\n{}", "| b |\n".repeat(MAX_ROWS + 10));
    assert!(parse_at(&rows, 0..rows.len()).is_none());
}
