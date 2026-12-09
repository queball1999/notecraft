//! The Insert Table dialog (PR 3.4): a typed number of columns and rows, for sizes the grid
//! picker does not offer (it stops at 10 by 8). OK runs `insert.table { rows, columns }`; Esc or
//! Cancel closes it.

use crate::i18n::{tr, tr_args};
use egui::{Context, Id, RichText};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_markdown::table::MAX_COLUMNS;

use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;

/// Title of the dialog window, which is also what a screen reader announces.
/// The window title.
pub fn title() -> String {
    tr("insert-table-title")
}

/// Most rows the dialog accepts.
pub const MAX_ROWS: usize = notecraft_engine::cmd::MAX_INSERT_TABLE_ROWS;

/// The dialog's state while it is open.
#[derive(Debug)]
pub(crate) struct InsertTable {
    open: bool,
    columns: String,
    rows: String,
    /// Set when the dialog was just opened, so the first frame moves keyboard focus to the
    /// first field.
    focus_pending: bool,
}

impl Default for InsertTable {
    fn default() -> Self {
        Self {
            open: false,
            columns: "2".to_owned(),
            rows: "2".to_owned(),
            focus_pending: false,
        }
    }
}

/// A whole number from 1 to `max`, from what was typed.
pub(crate) fn parse_size(text: &str, max: usize) -> Option<usize> {
    text.trim()
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=max).contains(n))
}

impl InsertTable {
    pub(crate) fn open(&mut self) {
        self.open = true;
        self.focus_pending = true;
    }

    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Draw the dialog if it is open. OK pushes `insert.table` onto `out`.
    pub(crate) fn show(&mut self, ctx: &Context, t: &ThemeTokens, out: &mut Vec<Clicked>) {
        if !self.open {
            return;
        }
        let mut open = true;
        let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let focus = std::mem::take(&mut self.focus_pending);
        let mut submit = false;
        egui::Window::new(title())
            .id(Id::new("insert_table_dialog"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                let field = |ui: &mut egui::Ui, label: &str, value: &mut String, max: usize| {
                    ui.horizontal(|ui| {
                        let name = ui.label(label);
                        let edit = ui
                            .add(egui::TextEdit::singleline(value).desired_width(60.0))
                            .labelled_by(name.id);
                        if parse_size(value, max).is_none() {
                            ui.label(
                                RichText::new(tr_args(
                                    "insert-table-range",
                                    &[("max", max.into())],
                                ))
                                .color(t.text_muted)
                                .size(12.0),
                            );
                        }
                        edit
                    })
                    .inner
                };
                let first = field(
                    ui,
                    &tr("insert-table-columns"),
                    &mut self.columns,
                    MAX_COLUMNS,
                );
                let second = field(ui, &tr("insert-table-rows"), &mut self.rows, MAX_ROWS);
                if focus {
                    first.request_focus();
                }
                let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
                if enter && (first.has_focus() || second.has_focus()) {
                    submit = true;
                }
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(tr("dialog-cancel")).min_size(egui::vec2(72.0, 28.0)),
                        )
                        .clicked()
                    {
                        close = true;
                    }
                    let valid = parse_size(&self.columns, MAX_COLUMNS).is_some()
                        && parse_size(&self.rows, MAX_ROWS).is_some();
                    let ok = ui.add_enabled(
                        valid,
                        egui::Button::new(RichText::new("OK").color(t.accent_text))
                            .fill(t.accent)
                            .min_size(egui::vec2(72.0, 28.0)),
                    );
                    if ok.clicked() {
                        submit = true;
                    }
                });
            });
        if submit {
            if let (Some(columns), Some(rows)) = (
                parse_size(&self.columns, MAX_COLUMNS),
                parse_size(&self.rows, MAX_ROWS),
            ) {
                let mut args = Map::new();
                args.insert("rows".to_owned(), Value::from(rows));
                args.insert("columns".to_owned(), Value::from(columns));
                out.push(Clicked {
                    command: ids::INSERT_TABLE,
                    args: Value::Object(args),
                });
                close = true;
                crate::canvas::request_focus(ctx);
            }
        }
        if close || !open {
            self.open = false;
        }
    }
}

/// The dialog as an agent sees it, and its buttons by id (docs/control-protocol.md 3.2).
impl InsertTable {
    pub(crate) fn agent_view(&self) -> Option<crate::agent::AgentDialog> {
        if !self.open {
            return None;
        }
        Some(
            crate::agent::AgentDialog::new("insert_table", title(), &["ok", "cancel"]).with_detail(
                serde_json::json!({
                    "columns": self.columns,
                    "rows": self.rows,
                    "max_columns": MAX_COLUMNS,
                    "max_rows": MAX_ROWS,
                }),
            ),
        )
    }

    pub(crate) fn agent_close(&mut self) {
        self.open = false;
    }

    /// Press `button`: the same as clicking it. `rows` and `columns` in `args` are typed into
    /// the fields first.
    pub(crate) fn agent_answer(
        &mut self,
        button: &str,
        args: &Map<String, Value>,
        out: &mut Vec<Clicked>,
    ) -> Result<(), String> {
        if !self.open {
            return Err("no dialog is open".to_owned());
        }
        match button {
            "ok" => {
                if let Some(n) = args.get("columns").and_then(Value::as_u64) {
                    self.columns = n.to_string();
                }
                if let Some(n) = args.get("rows").and_then(Value::as_u64) {
                    self.rows = n.to_string();
                }
                let (Some(columns), Some(rows)) = (
                    parse_size(&self.columns, MAX_COLUMNS),
                    parse_size(&self.rows, MAX_ROWS),
                ) else {
                    return Err(format!(
                        "columns must be 1 to {MAX_COLUMNS} and rows 1 to {MAX_ROWS}"
                    ));
                };
                let mut table = Map::new();
                table.insert("rows".to_owned(), Value::from(rows));
                table.insert("columns".to_owned(), Value::from(columns));
                out.push(Clicked {
                    command: ids::INSERT_TABLE,
                    args: Value::Object(table),
                });
                self.open = false;
                Ok(())
            }
            "cancel" => {
                self.open = false;
                Ok(())
            }
            other => Err(crate::agent::unknown_button(
                "insert_table",
                other,
                &["ok", "cancel"],
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_whole_numbers_in_range() {
        assert_eq!(parse_size("3", 10), Some(3));
        assert_eq!(parse_size(" 10 ", 10), Some(10));
        for bad in [
            "",
            "0",
            "11",
            "-1",
            "2.5",
            "x",
            "1e1",
            "99999999999999999999",
        ] {
            assert_eq!(parse_size(bad, 10), None, "{bad}");
        }
    }
}
