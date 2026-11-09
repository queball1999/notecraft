//! Icons of the Table Layout tab: a three by three grid with one row, column, or the whole
//! table marked. Original drawings (AGENTS.md section 1).

use egui::Color32;

use super::Pen;

/// What the accent marks on the grid.
#[derive(Clone, Copy)]
pub(super) enum Mark {
    /// A row band with a plus: above or below the grid's middle row.
    RowAbove,
    RowBelow,
    /// A column band with a plus.
    ColumnLeft,
    ColumnRight,
    /// A row or column band with a minus.
    DeleteRow,
    DeleteColumn,
    /// The whole grid marked out with a cross.
    DeleteTable,
    /// The whole grid filled.
    SelectTable,
    /// The top row filled.
    Header,
}

const LEFT: f32 = 2.0;
const RIGHT: f32 = 14.0;
const TOP: f32 = 2.5;
const BOTTOM: f32 = 13.5;

pub(super) fn grid(p: &Pen, mark: Mark, accent: Color32) {
    let (row1, row2) = (TOP + (BOTTOM - TOP) / 3.0, TOP + 2.0 * (BOTTOM - TOP) / 3.0);
    let (col1, col2) = (
        LEFT + (RIGHT - LEFT) / 3.0,
        LEFT + 2.0 * (RIGHT - LEFT) / 3.0,
    );
    // A band is filled before the grid lines so they stay visible on top of it.
    let row_band = |from: f32, to: f32| p.fill(LEFT, from, RIGHT, to, accent);
    let col_band = |from: f32, to: f32| p.fill(from, TOP, to, BOTTOM, accent);
    match mark {
        Mark::RowAbove => row_band(TOP, row1),
        Mark::RowBelow => row_band(row2, BOTTOM),
        Mark::ColumnLeft => col_band(LEFT, col1),
        Mark::ColumnRight => col_band(col2, RIGHT),
        Mark::DeleteRow => row_band(row1, row2),
        Mark::DeleteColumn => col_band(col1, col2),
        Mark::SelectTable => p.fill(LEFT, TOP, RIGHT, BOTTOM, accent),
        Mark::Header => row_band(TOP, row1),
        Mark::DeleteTable => {}
    }
    p.outline(LEFT, TOP, RIGHT, BOTTOM);
    p.line(&[(LEFT, row1), (RIGHT, row1)]);
    p.line(&[(LEFT, row2), (RIGHT, row2)]);
    p.line(&[(col1, TOP), (col1, BOTTOM)]);
    p.line(&[(col2, TOP), (col2, BOTTOM)]);
    let mid = |a: f32, b: f32| (a + b) / 2.0;
    match mark {
        Mark::RowAbove => plus(p, mid(LEFT, RIGHT), mid(TOP, row1)),
        Mark::RowBelow => plus(p, mid(LEFT, RIGHT), mid(row2, BOTTOM)),
        Mark::ColumnLeft => plus(p, mid(LEFT, col1), mid(TOP, BOTTOM)),
        Mark::ColumnRight => plus(p, mid(col2, RIGHT), mid(TOP, BOTTOM)),
        Mark::DeleteRow => minus(p, mid(LEFT, RIGHT), mid(row1, row2)),
        Mark::DeleteColumn => minus(p, mid(col1, col2), mid(TOP, BOTTOM)),
        Mark::DeleteTable => {
            p.line_colored(&[(LEFT, TOP), (RIGHT, BOTTOM)], 1.5, accent);
            p.line_colored(&[(RIGHT, TOP), (LEFT, BOTTOM)], 1.5, accent);
        }
        Mark::SelectTable | Mark::Header => {}
    }
}

fn plus(p: &Pen, x: f32, y: f32) {
    p.line(&[(x - 1.5, y), (x + 1.5, y)]);
    p.line(&[(x, y - 1.5), (x, y + 1.5)]);
}

fn minus(p: &Pen, x: f32, y: f32) {
    p.line(&[(x - 1.5, y), (x + 1.5, y)]);
}
