//! GFM table editing on the page text (PR 3.4, docs/markdown.md section 3.2).
//!
//! A table is ordinary page text: a header line, a delimiter line, and body lines, with cells
//! between pipes. While the caret is in a table it is shown and edited as that text (like any
//! block under the caret), so typing already edits a cell. This module finds the cells of a
//! table in the page text ([`TableText`]), and turns structure edits (insert or delete rows and
//! columns, the header row, alignment) into new table text through a [`Model`] that holds each
//! cell as the markdown the user wrote. Only a table that is rewritten gets its columns padded
//! to a common width; every other table keeps its bytes.
//!
//! Row 0 of a [`Model`] is the header row, which GFM always requires. A header whose cells are
//! all empty is a "hidden" header: the canvas does not draw it, so the table looks as if it had
//! no header row (as a table inserted in OneNote has none).
//!
//! Everything here is lenient and bounded: at most [`MAX_COLUMNS`] columns and [`MAX_ROWS`]
//! rows, and a table that does not parse as GFM gives `None`.

use std::ops::Range;

use crate::{Align, BlockKind, Document};

/// Most columns a table may have (the canvas lays out the same number).
pub const MAX_COLUMNS: usize = 64;
/// Most rows, header included.
pub const MAX_ROWS: usize = 1000;
/// Narrowest a padded column is written (the delimiter row needs three characters).
const MIN_WIDTH: usize = 3;

/// A table found in the page text, as byte ranges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableText {
    /// From the first byte of the header line to the end of the last line (no line break).
    pub span: Range<usize>,
    /// The content range of every cell, per row: the header first, then the body rows. An
    /// empty cell is an empty range just after the pipe and one space.
    pub rows: Vec<Vec<Range<usize>>>,
    /// The line of each row in `rows`.
    pub row_lines: Vec<Range<usize>>,
    /// The delimiter line.
    pub delimiter: Range<usize>,
    pub align: Vec<Align>,
    /// The part between two pipes of every cell, per row (where the caret counts as in it).
    segments: Vec<Vec<Range<usize>>>,
    delimiter_segments: Vec<Range<usize>>,
}

/// A cell: row (0 is the header) and column.
pub type CellPos = (usize, usize);

impl TableText {
    /// The number of columns: the widest row or the delimiter row.
    pub fn columns(&self) -> usize {
        self.rows
            .iter()
            .map(Vec::len)
            .chain([self.align.len()])
            .max()
            .unwrap_or(0)
    }

    /// The cell the byte offset `at` is in. A caret on the delimiter line counts as in the
    /// header row. `None` outside the table.
    pub fn cell_at(&self, at: usize) -> Option<CellPos> {
        if !(self.span.start..=self.span.end).contains(&at) {
            return None;
        }
        let find = |segments: &[Range<usize>]| -> usize {
            segments
                .iter()
                .position(|s| s.start <= at && at <= s.end)
                .unwrap_or_else(|| {
                    if segments.first().is_some_and(|s| at < s.start) {
                        0
                    } else {
                        segments.len().saturating_sub(1)
                    }
                })
        };
        if self.delimiter.start <= at && at <= self.delimiter.end {
            return Some((0, find(&self.delimiter_segments)));
        }
        let row = self
            .row_lines
            .iter()
            .position(|line| line.start <= at && at <= line.end)?;
        Some((row, find(self.segments.get(row)?)))
    }

    /// The content range of a cell, if the row has that cell.
    pub fn cell_range(&self, (row, col): CellPos) -> Option<Range<usize>> {
        self.rows.get(row)?.get(col).cloned()
    }

    /// Whether the header row has no text (the canvas hides it when there are body rows).
    pub fn header_hidden(&self, text: &str) -> bool {
        self.rows.len() > 1
            && self
                .rows
                .first()
                .is_some_and(|cells| cells.iter().all(|c| c.is_empty() || blank(text, c)))
    }
}

fn blank(text: &str, range: &Range<usize>) -> bool {
    text.get(range.clone()).is_none_or(|t| t.trim().is_empty())
}

/// The table block that holds the byte offset `at`, if the page has one there. Only a table
/// at the top level of the page counts: a table inside a quote or a list is left to the
/// plain text editor.
pub fn locate(text: &str, doc: &Document, at: usize) -> Option<TableText> {
    let block = doc.blocks.iter().find(|b| {
        matches!(b.kind, BlockKind::Table(_)) && b.span.start <= at && at <= b.span.end
    })?;
    parse_at(text, block.span.start..block.span.end)
}

/// Parse the table lines in `span` of `text`. `None` when they are not a GFM table, or are
/// over the size limits.
pub fn parse_at(text: &str, span: Range<usize>) -> Option<TableText> {
    let body = text.get(span.clone())?;
    let mut lines: Vec<Range<usize>> = Vec::new();
    let mut pos = span.start;
    for raw in body.split('\n') {
        let end = pos + raw.len();
        let content_end = if raw.ends_with('\r') { end - 1 } else { end };
        lines.push(pos..content_end);
        pos = end + 1;
        if lines.len() > MAX_ROWS + 2 {
            return None;
        }
    }
    // A trailing line break leaves an empty last piece.
    while lines.len() > 2 && lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    if lines.len() < 2 {
        return None;
    }
    let delimiter = lines.get(1)?.clone();
    let delimiter_segments = split_segments(text, &delimiter);
    let align: Vec<Align> = delimiter_segments
        .iter()
        .map(|s| delimiter_align(text.get(s.clone()).unwrap_or("")))
        .collect::<Option<_>>()?;
    if align.is_empty() || align.len() > MAX_COLUMNS {
        return None;
    }
    let mut rows = Vec::new();
    let mut row_lines = Vec::new();
    let mut segments = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if i == 1 {
            continue;
        }
        let segs = split_segments(text, line);
        if segs.len() > MAX_COLUMNS {
            return None;
        }
        rows.push(segs.iter().map(|s| content_range(text, s)).collect());
        segments.push(segs);
        row_lines.push(line.clone());
    }
    let end = lines.last()?.end;
    Some(TableText {
        span: span.start..end.max(span.start),
        rows,
        row_lines,
        delimiter,
        align,
        segments,
        delimiter_segments,
    })
}

/// `:--`, `---`, `--:`, `:-:` with any number of dashes, spaces around.
fn delimiter_align(cell: &str) -> Option<Align> {
    let cell = cell.trim();
    let left = cell.starts_with(':');
    let right = cell.ends_with(':') && cell.len() > 1;
    let dashes = cell.trim_start_matches(':').trim_end_matches(':');
    if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
        return None;
    }
    Some(match (left, right) {
        (true, true) => Align::Center,
        (true, false) => Align::Left,
        (false, true) => Align::Right,
        (false, false) => Align::None,
    })
}

/// The parts of `line` between pipes, as byte ranges of `text`. A leading pipe and a trailing
/// pipe are not cell separators, and `\|` is not a pipe at all.
fn split_segments(text: &str, line: &Range<usize>) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let (start, end) = (line.start, line.end.min(bytes.len()));
    let mut i = start;
    while i < end && matches!(bytes.get(i), Some(b' ' | b'\t')) {
        i += 1;
    }
    let mut saw_pipe = false;
    if bytes.get(i) == Some(&b'|') {
        saw_pipe = true;
        i += 1;
    }
    let mut out = Vec::new();
    let mut seg_start = i;
    while i < end {
        match bytes.get(i) {
            Some(b'\\') => i += 2,
            Some(b'|') => {
                saw_pipe = true;
                out.push(seg_start..i);
                i += 1;
                seg_start = i;
            }
            _ => i += 1,
        }
    }
    let tail = seg_start.min(end)..end;
    let tail_blank = text.get(tail.clone()).is_none_or(|t| t.trim().is_empty());
    if !(saw_pipe && tail_blank) {
        out.push(tail);
    }
    out
}

/// The text of a segment without the spaces around it. An empty cell is an empty range just
/// after the first space, where the caret goes.
fn content_range(text: &str, seg: &Range<usize>) -> Range<usize> {
    let raw = text.get(seg.clone()).unwrap_or("");
    let trimmed = raw.trim_matches([' ', '\t']);
    if trimmed.is_empty() {
        let at = seg.start + usize::from(!raw.is_empty());
        return at..at;
    }
    let lead = raw.len() - raw.trim_start_matches([' ', '\t']).len();
    let start = seg.start + lead;
    start..start + trimmed.len()
}

/// A table as editable cells. `rows[0]` is the header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub align: Vec<Align>,
    pub rows: Vec<Vec<String>>,
}

/// A rendered table and where its cells are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendered {
    /// The lines of the table, joined with the line ending, with no line break at the end.
    pub text: String,
    /// The content range of each cell, relative to the start of `text`, per row (header first).
    pub cells: Vec<Vec<Range<usize>>>,
}

/// A block of cells: rows `r1..=r2` and columns `c1..=c2`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub r1: usize,
    pub r2: usize,
    pub c1: usize,
    pub c2: usize,
}

impl Block {
    /// The block between two cells, as a selection from `a` to `b` makes it.
    pub fn between(a: CellPos, b: CellPos) -> Self {
        Self {
            r1: a.0.min(b.0),
            r2: a.0.max(b.0),
            c1: a.1.min(b.1),
            c2: a.1.max(b.1),
        }
    }
}

impl Model {
    /// A new table: an empty (hidden) header and `rows` empty body rows. Sizes are kept in
    /// range.
    pub fn empty(rows: usize, columns: usize) -> Self {
        let columns = columns.clamp(1, MAX_COLUMNS);
        let rows = rows.clamp(1, MAX_ROWS - 1);
        Self {
            align: vec![Align::None; columns],
            rows: vec![vec![String::new(); columns]; rows + 1],
        }
    }

    /// The cells of `table` as written in `text`. Short rows are filled out with empty cells.
    pub fn from_text(text: &str, table: &TableText) -> Self {
        let columns = table.columns().max(1);
        let mut align = table.align.clone();
        align.resize(columns, Align::None);
        let rows = table
            .rows
            .iter()
            .map(|cells| {
                let mut row: Vec<String> = cells
                    .iter()
                    .map(|c| text.get(c.clone()).unwrap_or("").to_owned())
                    .collect();
                row.resize(columns, String::new());
                row
            })
            .collect();
        Self { align, rows }
    }

    pub fn columns(&self) -> usize {
        self.align.len()
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// The header row has text.
    pub fn has_header(&self) -> bool {
        self.rows
            .first()
            .is_some_and(|r| r.iter().any(|c| !c.trim().is_empty()))
    }

    /// Insert an empty row so it lands at index `at` (clamped to 1 or more: the header stays
    /// the first row).
    pub fn insert_row(&mut self, at: usize) -> bool {
        if self.rows.len() >= MAX_ROWS {
            return false;
        }
        let at = at.clamp(1, self.rows.len());
        self.rows.insert(at, vec![String::new(); self.columns()]);
        true
    }

    /// Insert an empty column so it lands at index `at`.
    pub fn insert_column(&mut self, at: usize) -> bool {
        if self.columns() >= MAX_COLUMNS {
            return false;
        }
        let at = at.min(self.columns());
        self.align.insert(at, Align::None);
        for row in &mut self.rows {
            row.insert(at.min(row.len()), String::new());
        }
        true
    }

    /// Delete rows `r1..=r2`. The header row is cleared rather than removed (the next row
    /// does not become the header). Returns false when nothing visible is left, so the whole
    /// table should go.
    pub fn delete_rows(&mut self, r1: usize, r2: usize) -> bool {
        let last = self.rows.len().saturating_sub(1);
        let (r1, r2) = (r1.min(last), r2.min(last));
        let everything = r1 == 0 && r2 == last;
        if r1 == 0 {
            let columns = self.columns();
            if let Some(header) = self.rows.first_mut() {
                *header = vec![String::new(); columns];
            }
        }
        let from = r1.max(1);
        if r2 >= from {
            self.rows.drain(from..=r2);
        }
        !(everything || (self.rows.len() == 1 && !self.has_header()))
    }

    /// Delete columns `c1..=c2`. Returns false when no column is left.
    pub fn delete_columns(&mut self, c1: usize, c2: usize) -> bool {
        let last = self.columns().saturating_sub(1);
        let c2 = c2.min(last);
        if c1 > c2 {
            return self.columns() > 0;
        }
        self.align.drain(c1..=c2);
        for row in &mut self.rows {
            let hi = c2.min(row.len().saturating_sub(1));
            if c1 < row.len() {
                row.drain(c1..=hi);
            }
        }
        !self.align.is_empty()
    }

    /// Set the alignment of columns `c1..=c2`.
    pub fn set_align(&mut self, c1: usize, c2: usize, align: Align) {
        for a in self.align.iter_mut().take(c2 + 1).skip(c1) {
            *a = align;
        }
    }

    /// Turn the header row on or off. On: the first body row becomes the header. Off: the header
    /// text moves down into a body row and the header is left empty (hidden). Returns false
    /// when there is nothing to do (no body row to promote).
    pub fn toggle_header(&mut self) -> bool {
        if self.has_header() {
            if self.rows.len() >= MAX_ROWS {
                return false;
            }
            self.rows.insert(0, vec![String::new(); self.columns()]);
            true
        } else if self.rows.len() > 1 {
            self.rows.remove(0);
            true
        } else {
            false
        }
    }

    /// The table text, columns padded to a common width, and where each cell's content is.
    pub fn render(&self, eol: &str) -> Rendered {
        let columns = self.columns().max(1);
        let widths: Vec<usize> = (0..columns)
            .map(|c| {
                self.rows
                    .iter()
                    .map(|r| r.get(c).map_or(0, |s| s.chars().count()))
                    .max()
                    .unwrap_or(0)
                    .max(MIN_WIDTH)
            })
            .collect();
        let mut text = String::new();
        let mut cells = Vec::new();
        for (index, row) in self.rows.iter().enumerate() {
            if index > 0 {
                text.push_str(eol);
            }
            if index == 1 {
                self.delimiter_line(&widths, &mut text);
                text.push_str(eol);
            }
            let mut ranges = Vec::new();
            text.push('|');
            for (c, width) in widths.iter().enumerate() {
                let cell = row.get(c).map_or("", String::as_str);
                let pad = width - cell.chars().count();
                let (left, right) = match self.align.get(c).copied().unwrap_or_default() {
                    Align::Right => (pad, 0),
                    Align::Center => (pad / 2, pad - pad / 2),
                    Align::None | Align::Left => (0, pad),
                };
                text.push(' ');
                if cell.is_empty() {
                    ranges.push(text.len()..text.len());
                    text.extend(std::iter::repeat_n(' ', *width));
                } else {
                    text.extend(std::iter::repeat_n(' ', left));
                    let start = text.len();
                    text.push_str(cell);
                    ranges.push(start..text.len());
                    text.extend(std::iter::repeat_n(' ', right));
                }
                text.push_str(" |");
            }
            cells.push(ranges);
        }
        if self.rows.len() == 1 {
            // A table needs its delimiter line even with only a header.
            text.push_str(eol);
            self.delimiter_line(&widths, &mut text);
        }
        Rendered { text, cells }
    }

    fn delimiter_line(&self, widths: &[usize], out: &mut String) {
        out.push('|');
        for (c, width) in widths.iter().enumerate() {
            out.push(' ');
            let w = *width;
            match self.align.get(c).copied().unwrap_or_default() {
                Align::None => out.extend(std::iter::repeat_n('-', w)),
                Align::Left => {
                    out.push(':');
                    out.extend(std::iter::repeat_n('-', w - 1));
                }
                Align::Right => {
                    out.extend(std::iter::repeat_n('-', w - 1));
                    out.push(':');
                }
                Align::Center => {
                    out.push(':');
                    out.extend(std::iter::repeat_n('-', w - 2));
                    out.push(':');
                }
            }
            out.push_str(" |");
        }
    }
}

/// Where to go from `from` with Tab (or Shift+Tab with `back`) in a table of `rows` rows and
/// `columns` columns whose header row is `hidden`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Cell(CellPos),
    /// Past the last cell: add a row and go to its first cell.
    NewRow,
    /// Before the first cell: stay.
    Stay,
}

/// The next cell for Tab, or the previous one for Shift+Tab.
pub fn tab_step(from: CellPos, rows: usize, columns: usize, hidden: bool, back: bool) -> Step {
    let (row, col) = from;
    let first_row = usize::from(hidden);
    if back {
        if col > 0 {
            Step::Cell((row, col - 1))
        } else if row > first_row {
            Step::Cell((row - 1, columns.saturating_sub(1)))
        } else {
            Step::Stay
        }
    } else if col + 1 < columns {
        Step::Cell((row, col + 1))
    } else if row + 1 < rows {
        Step::Cell((row + 1, 0))
    } else {
        Step::NewRow
    }
}

/// The cell for Enter: the same column of the next row, or a new row after the last.
pub fn enter_step(from: CellPos, rows: usize) -> Step {
    if from.0 + 1 < rows {
        Step::Cell((from.0 + 1, from.1))
    } else {
        Step::NewRow
    }
}
