//! Table commands (PR 3.4): `insert.table`, the contextual Table tab (`table.*`), and the cell
//! moves of Tab and Enter inside a table.
//!
//! A table is page text (docs/markdown.md section 3.2). While the caret is in it the canvas
//! shows the pipe text, so typing already edits a cell. These commands change the structure:
//! each one finds the table around the caret, edits a [`Model`] of its cells, and writes the
//! table back as one splice (one undo step). Only a table that is rewritten gets its columns
//! padded to a common width. A selection from one cell to another counts as the block of cells
//! between them (rows and columns), as in OneNote.
//!
//! Tab moves to the next cell (and selects its text), Shift+Tab to the previous one, and Tab in
//! the last cell adds a row. A GFM cell is one line, so Enter cannot break a line inside a cell:
//! it moves to the same column of the next row instead (and adds a row after the last), which
//! is how OneNote's Enter in a cell reads in a plain-text table. Only a table at the top level
//! of the page is edited this way; one inside a quote or a list is plain text.

use notecraft_canvas::text::TextEdit;
use notecraft_markdown::table::{
    self, Block, CellPos, Model, Step, TableText, MAX_COLUMNS, MAX_ROWS,
};
use notecraft_markdown::Align;
use serde_json::json;

use super::text::Ctx;
use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::session::{Session, TextCursor};

/// Rows and columns of a table made with no size given (OneNote's Insert Table dialog starts
/// at 2 by 2).
pub const DEFAULT_SIZE: usize = 2;
/// Most body rows `insert.table` makes.
pub const MAX_INSERT_ROWS: usize = 200;

fn applied(done: bool) -> CommandOutput {
    CommandOutput {
        value: json!({ "applied": done }),
    }
}

fn invalid(id: CommandId, reason: &str) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.to_owned(),
    }
}

/// The table around the caret and what the commands need to edit it.
struct Found {
    ctx: Ctx,
    table: TableText,
    model: Model,
    /// The block of cells the selection covers.
    block: Block,
}

fn found(session: &Session) -> Option<Found> {
    let ctx = Ctx::new(session)?;
    let head = ctx.cursor.head;
    let table = table::locate(&ctx.text, &ctx.doc, head)?;
    let at = table.cell_at(head)?;
    let from = table.cell_at(ctx.cursor.anchor).unwrap_or(at);
    let model = Model::from_text(&ctx.text, &table);
    let block = Block::between(from, at);
    Some(Found {
        ctx,
        table,
        model,
        block,
    })
}

/// How the selection should look after a rewrite.
#[derive(Clone, Copy)]
enum Focus {
    /// The text of one cell.
    Cell(CellPos),
    /// From the first cell of a row to the last one.
    Row(usize),
    /// From the first row to the last of a column.
    Column(usize),
    /// Every cell.
    All,
    /// The first cell of the first row that is drawn.
    First,
}

/// The longest common start and end of `old` and `new`, on character boundaries and not
/// overlapping, so a rewrite splices only what changed.
fn common(old: &str, new: &str) -> (usize, usize) {
    let mut pre = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while pre > 0 && !(old.is_char_boundary(pre) && new.is_char_boundary(pre)) {
        pre -= 1;
    }
    let room = old.len().min(new.len()) - pre;
    let mut suf = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while suf > 0
        && !(old.is_char_boundary(old.len() - suf) && new.is_char_boundary(new.len() - suf))
    {
        suf -= 1;
    }
    (pre, suf)
}

impl Found {
    /// Write `model` over the table as one undo step and select what `focus` says.
    fn rewrite(&self, session: &mut Session, model: &Model, focus: Focus) -> bool {
        let rendered = model.render(self.ctx.eol);
        let old = self.ctx.text.get(self.table.span.clone()).unwrap_or("");
        let (pre, suf) = common(old, &rendered.text);
        let base = self.table.span.start;
        let cell = |row: usize, col: usize| rendered.cells.get(row).and_then(|r| r.get(col));
        let last_row = rendered.cells.len().saturating_sub(1);
        let last_col = model.columns().saturating_sub(1);
        let first_row = usize::from(model.row_count() > 1 && !model.has_header());
        let (from, to) = match focus {
            Focus::Cell((r, c)) => (cell(r, c), cell(r, c)),
            Focus::Row(r) => (cell(r, 0), cell(r, last_col)),
            Focus::Column(c) => (cell(first_row, c), cell(last_row, c)),
            Focus::All => (cell(first_row, 0), cell(last_row, last_col)),
            Focus::First => (cell(first_row, 0), cell(first_row, 0)),
        };
        let (anchor, head) = match (from, to) {
            (Some(a), Some(b)) => (base + a.start, base + b.end),
            _ => (base + pre, base + pre),
        };
        let edit = TextEdit {
            at: base + pre,
            remove: old.len() - pre - suf,
            insert: rendered
                .text
                .get(pre..rendered.text.len() - suf)
                .unwrap_or_default()
                .to_owned(),
            anchor,
            head,
        };
        if edit.remove == 0 && edit.insert.is_empty() {
            // Nothing changed in the text; only the selection moves.
            session.set_text_cursor(&self.ctx.page, TextCursor { anchor, head });
            return true;
        }
        self.ctx.apply(session, edit, false)
    }

    /// Select cell `to` (its text), rewriting the table first when the row is short.
    fn go(&self, session: &mut Session, to: CellPos) -> bool {
        match self.table.cell_range(to) {
            Some(range) => {
                session.set_text_cursor(
                    &self.ctx.page,
                    TextCursor {
                        anchor: range.start,
                        head: range.end,
                    },
                );
                true
            }
            None => self.rewrite(session, &self.model, Focus::Cell(to)),
        }
    }

    /// Remove the whole table and the blank lines after it.
    fn delete_table(&self, session: &mut Session) -> bool {
        let text = &self.ctx.text;
        let start = self.table.span.start;
        let mut end = self.table.span.end;
        for _ in 0..2 {
            let rest = text.get(end..self.ctx.visible).unwrap_or("");
            end += if rest.starts_with("\r\n") {
                2
            } else if rest.starts_with('\n') {
                1
            } else {
                0
            };
        }
        let edit = TextEdit {
            at: start,
            remove: end - start,
            insert: String::new(),
            anchor: start,
            head: start,
        };
        self.ctx.apply(session, edit, false)
    }
}

/// `insert.table { rows?, columns? }`: a table of empty cells at the caret, with the caret in its
/// first cell. The table is a block of its own, so blank lines are added around it where the
/// text next to it needs them. One undo step. Not inside another table.
pub(super) fn insert_table(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::INSERT_TABLE;
    let size = |name: &str, max: usize| -> Result<usize, CommandError> {
        match args.get(name) {
            None | Some(Value::Null) => Ok(DEFAULT_SIZE),
            Some(value) => value
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| (1..=max).contains(n))
                .ok_or_else(|| invalid(id, &format!("{name} must be a whole number, 1 to {max}"))),
        }
    };
    let rows = size("rows", MAX_INSERT_ROWS)?;
    let columns = size("columns", MAX_COLUMNS)?;
    let Some(ctx) = Ctx::new(session) else {
        return Ok(applied(false));
    };
    if table::locate(&ctx.text, &ctx.doc, ctx.cursor.head).is_some() {
        // GFM has no table in a table.
        return Ok(applied(false));
    }
    let rendered = Model::empty(rows, columns).render(ctx.eol);
    let Some(mut edit) = ctx.inline_edit(&rendered.text, true) else {
        return Ok(applied(false));
    };
    // At the end of the page there is nothing to separate the table from.
    let hi = ctx.cursor.anchor.max(ctx.cursor.head);
    if ctx
        .text
        .get(hi..ctx.visible)
        .is_some_and(|r| r.trim().is_empty())
    {
        edit.insert
            .truncate(edit.insert.trim_end_matches(['\r', '\n']).len());
    }
    // The lead is only line breaks, so the first pipe is the start of the table.
    let lead = edit.insert.find('|').unwrap_or(0);
    let first = rendered
        .cells
        .get(1)
        .and_then(|r| r.first())
        .map_or(0, |c| c.start);
    edit.anchor = edit.at + lead + first;
    edit.head = edit.anchor;
    Ok(applied(ctx.apply(session, edit, false)))
}

/// Tab (or Shift+Tab with `back`) and Enter while the caret is in a table. `None` when it is
/// not, so the text commands carry on; `Some(applied)` when the table took the key.
pub(super) fn navigate(session: &mut Session, enter: bool, back: bool) -> Option<bool> {
    let f = found(session)?;
    let (rows, columns) = (f.table.rows.len(), f.table.columns());
    let head = f.ctx.cursor.head;
    let at = f.table.cell_at(head)?;
    let hidden = f.table.header_hidden(&f.ctx.text);
    let step = if enter {
        table::enter_step(at, rows)
    } else {
        table::tab_step(at, rows, columns, hidden, back)
    };
    Some(match step {
        Step::Stay => false,
        Step::Cell(to) => f.go(session, to),
        Step::NewRow => {
            let mut model = f.model.clone();
            if !model.insert_row(model.row_count()) {
                return Some(false);
            }
            let row = model.row_count() - 1;
            let col = if enter { at.1 } else { 0 };
            f.rewrite(session, &model, Focus::Cell((row, col)))
        }
    })
}

/// Insert a row or a column next to the selected cells. A row above the header goes below it
/// (GFM needs the header first).
fn insert_at(session: &mut Session, row: bool, after: bool) -> Result<CommandOutput, CommandError> {
    let Some(f) = found(session) else {
        return Ok(applied(false));
    };
    let mut model = f.model.clone();
    let b = f.block;
    let ok = if row {
        let at = if after { b.r2 + 1 } else { b.r1.max(1) };
        model.insert_row(at)
    } else {
        model.insert_column(if after { b.c2 + 1 } else { b.c1 })
    };
    if !ok {
        return Ok(applied(false));
    }
    let focus = if row {
        let at = if after { b.r2 + 1 } else { b.r1.max(1) };
        Focus::Cell((at.min(model.row_count() - 1), b.c1.min(model.columns() - 1)))
    } else {
        let at = if after { b.c2 + 1 } else { b.c1 };
        Focus::Cell((b.r1.min(model.row_count() - 1), at))
    };
    Ok(applied(f.rewrite(session, &model, focus)))
}

pub(super) fn insert_above(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    insert_at(session, true, false)
}

pub(super) fn insert_below(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    insert_at(session, true, true)
}

pub(super) fn insert_left(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    insert_at(session, false, false)
}

pub(super) fn insert_right(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    insert_at(session, false, true)
}

/// `table.delete_rows`: the rows the selection touches. The header row is cleared, not
/// removed; with nothing left, the table goes.
pub(super) fn delete_rows(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let Some(f) = found(session) else {
        return Ok(applied(false));
    };
    let mut model = f.model.clone();
    if !model.delete_rows(f.block.r1, f.block.r2) {
        return Ok(applied(f.delete_table(session)));
    }
    let row = f.block.r1.max(1).min(model.row_count() - 1);
    let col = f.block.c1.min(model.columns() - 1);
    Ok(applied(f.rewrite(session, &model, Focus::Cell((row, col)))))
}

/// `table.delete_columns`: the columns the selection touches; with none left, the table goes.
pub(super) fn delete_columns(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let Some(f) = found(session) else {
        return Ok(applied(false));
    };
    let mut model = f.model.clone();
    if !model.delete_columns(f.block.c1, f.block.c2) {
        return Ok(applied(f.delete_table(session)));
    }
    let row = f.block.r1.min(model.row_count() - 1);
    let col = f.block.c1.min(model.columns() - 1);
    Ok(applied(f.rewrite(session, &model, Focus::Cell((row, col)))))
}

/// `table.delete`: the whole table and the blank lines after it.
pub(super) fn delete_table(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let Some(f) = found(session) else {
        return Ok(applied(false));
    };
    Ok(applied(f.delete_table(session)))
}

/// What to select: a cell, a row, a column, or the table. These only move the selection, so
/// they are not undo steps. The rewrite is skipped unless a row is short.
fn select(session: &mut Session, focus: Focus) -> Result<CommandOutput, CommandError> {
    let Some(f) = found(session) else {
        return Ok(applied(false));
    };
    let t = &f.table;
    let head = f.ctx.cursor.head;
    let Some((row, col)) = t.cell_at(head) else {
        return Ok(applied(false));
    };
    let first_row = usize::from(t.header_hidden(&f.ctx.text));
    let last_row = t.rows.len().saturating_sub(1);
    let range = |r: usize, c: usize| t.cell_range((r, c));
    let ends = match focus {
        Focus::Cell(_) => (range(row, col), range(row, col)),
        Focus::Row(_) => (
            range(row, 0),
            range(
                row,
                t.rows.get(row).map_or(0, |r| r.len()).saturating_sub(1),
            ),
        ),
        Focus::Column(_) => (range(first_row, col), range(last_row, col)),
        Focus::All | Focus::First => (
            range(first_row, 0),
            range(
                last_row,
                t.rows
                    .get(last_row)
                    .map_or(0, |r| r.len())
                    .saturating_sub(1),
            ),
        ),
    };
    let (Some(a), Some(b)) = ends else {
        return Ok(applied(false));
    };
    session.set_text_cursor(
        &f.ctx.page,
        TextCursor {
            anchor: a.start,
            head: b.end,
        },
    );
    Ok(applied(true))
}

pub(super) fn select_cell(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    select(session, Focus::Cell((0, 0)))
}

pub(super) fn select_row(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    select(session, Focus::Row(0))
}

pub(super) fn select_column(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    select(session, Focus::Column(0))
}

pub(super) fn select_table(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    select(session, Focus::All)
}

/// `table.header_row`: the first row becomes the header (bold), or the header moves down into
/// an ordinary row and leaves an empty, hidden header.
pub(super) fn header_row(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let Some(f) = found(session) else {
        return Ok(applied(false));
    };
    let mut model = f.model.clone();
    if !model.toggle_header() {
        return Ok(applied(false));
    }
    let focus = if model.has_header() {
        Focus::Cell((0, 0))
    } else {
        Focus::First
    };
    Ok(applied(f.rewrite(session, &model, focus)))
}

/// `table.align { align }`: align the text of the selected columns (`left`, `center`, `right`,
/// or `none`).
pub(super) fn align(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::TABLE_ALIGN;
    let align = match args.get("align").and_then(Value::as_str) {
        Some("left") => Align::Left,
        Some("center") => Align::Center,
        Some("right") => Align::Right,
        Some("none") => Align::None,
        _ => return Err(invalid(id, "align must be left, center, right, or none")),
    };
    let Some(f) = found(session) else {
        return Ok(applied(false));
    };
    let mut model = f.model.clone();
    model.set_align(f.block.c1, f.block.c2, align);
    if model == f.model {
        return Ok(applied(false));
    }
    let focus = Focus::Cell((
        f.block.r1.min(model.row_count() - 1),
        f.block.c1.min(model.columns() - 1),
    ));
    Ok(applied(f.rewrite(session, &model, focus)))
}

const _: () = assert!(MAX_ROWS > MAX_INSERT_ROWS);
