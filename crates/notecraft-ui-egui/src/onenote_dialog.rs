//! The two dialogs of PR 3.20: the report of what an export left out, and the question before a
//! notebook is switched to another storage format (the conversion report with Convert and
//! Cancel). Both are centered windows; Esc closes them. Convert sends `notebook.convert` with
//! `yes`; nothing here changes the session itself.

use crate::i18n::{tr, tr_args};
use egui::{Context, Id, RichText, ScrollArea};
use notecraft_engine::cmd::ids;

use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;

/// Widest the dialog text gets, in points.
const WIDTH: f32 = 520.0;
/// Tallest the report area gets before it scrolls, in points.
const REPORT_HEIGHT: f32 = 300.0;
/// Most report lines kept for the dialog.
const MAX_LINES: usize = 2000;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Dialog {
    /// What an export left out.
    Report { lines: Vec<String>, markdown: bool },
    /// What a finished format switch could not carry over.
    Converted {
        lines: Vec<String>,
        backup: Option<String>,
        backup_note: Option<String>,
        page: bool,
    },
    /// The question before a format switch.
    Convert {
        to: String,
        sections: u64,
        pages: u64,
        lines: Vec<String>,
    },
}

/// The dialog state: at most one dialog is open.
#[derive(Debug, Default)]
pub(crate) struct OneNoteDialogs {
    open: Option<Dialog>,
}

impl OneNoteDialogs {
    /// Show the report of an export (nothing opens when there are no lines).
    pub(crate) fn show_report(&mut self, lines: Vec<String>) {
        if lines.is_empty() {
            return;
        }
        let lines = lines.into_iter().take(MAX_LINES).collect();
        self.open = Some(Dialog::Report {
            lines,
            markdown: false,
        });
    }

    /// Show the report of an export to Markdown: what Markdown has no form for.
    pub(crate) fn show_markdown_report(&mut self, lines: Vec<String>) {
        if lines.is_empty() {
            return;
        }
        let lines = lines.into_iter().take(MAX_LINES).collect();
        self.open = Some(Dialog::Report {
            lines,
            markdown: true,
        });
    }

    /// Show what a format switch left out (always opens, so the backup is named).
    pub(crate) fn show_conversion_report(
        &mut self,
        lines: Vec<String>,
        backup_note: Option<String>,
        backup: Option<String>,
        page: bool,
    ) {
        self.open = Some(Dialog::Converted {
            lines: lines.into_iter().take(MAX_LINES).collect(),
            backup,
            backup_note,
            page,
        });
    }

    /// Ask whether to switch the notebook to `to` (`markdown` or `onenote`).
    pub(crate) fn ask_convert(&mut self, to: &str, sections: u64, pages: u64, lines: Vec<String>) {
        self.open = Some(Dialog::Convert {
            to: to.to_owned(),
            sections,
            pages,
            lines: lines.into_iter().take(MAX_LINES).collect(),
        });
    }

    /// Draw the open dialog, pushing the command a button asks for.
    pub(crate) fn show(&mut self, ctx: &Context, t: &ThemeTokens, out: &mut Vec<Clicked>) {
        let Some(dialog) = self.open.clone() else {
            return;
        };
        let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let title = match &dialog {
            Dialog::Report { .. } => tr("onenote-report-title"),
            Dialog::Convert { .. } => tr("onenote-convert-title"),
            Dialog::Converted { .. } => tr("onenote-converted-title"),
        };
        egui::Window::new(title)
            .id(Id::new("onenote_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                match &dialog {
                    Dialog::Report { lines, markdown } => {
                        let intro = if *markdown {
                            tr("markdown-report-intro")
                        } else {
                            tr("onenote-report-intro")
                        };
                        ui.label(RichText::new(intro).color(t.text));
                        ui.add_space(8.0);
                        lines_area(ui, lines, t);
                        ui.add_space(10.0);
                        if ui.button(tr("dialog-close")).clicked() {
                            close = true;
                        }
                    }
                    Dialog::Converted {
                        lines,
                        backup,
                        backup_note,
                        page,
                    } => {
                        let key = if *page {
                            "onenote-converted-intro"
                        } else {
                            "onenote-converted-intro-no-page"
                        };
                        ui.label(RichText::new(tr(key)).color(t.text));
                        ui.add_space(8.0);
                        lines_area(ui, lines, t);
                        if let Some(path) = backup {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(tr_args(
                                    "onenote-converted-backup",
                                    &[("path", path.as_str().into())],
                                ))
                                .color(t.text_muted),
                            );
                        }
                        if let Some(note) = backup_note {
                            ui.label(RichText::new(note).color(t.text));
                        }
                        ui.add_space(10.0);
                        if ui.button(tr("dialog-close")).clicked() {
                            close = true;
                        }
                    }
                    Dialog::Convert {
                        to,
                        sections,
                        pages,
                        lines,
                    } => {
                        let key = if to == "onenote" {
                            "onenote-convert-to-onenote"
                        } else {
                            "onenote-convert-to-markdown"
                        };
                        ui.label(
                            RichText::new(tr_args(
                                key,
                                &[("sections", (*sections).into()), ("pages", (*pages).into())],
                            ))
                            .color(t.text),
                        );
                        ui.add_space(8.0);
                        lines_area(ui, lines, t);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button(tr("onenote-convert-button")).clicked() {
                                out.push(Clicked {
                                    command: ids::NOTEBOOK_CONVERT,
                                    args: serde_json::json!({ "to": to, "yes": true }),
                                });
                                close = true;
                            }
                            if ui.button(tr("dialog-cancel")).clicked() {
                                close = true;
                            }
                        });
                    }
                }
            });
        if close {
            self.open = None;
        }
    }
}

fn lines_area(ui: &mut egui::Ui, lines: &[String], t: &ThemeTokens) {
    if lines.is_empty() {
        ui.label(RichText::new(tr("onenote-report-none")).color(t.text_muted));
        return;
    }
    ScrollArea::vertical()
        .max_height(REPORT_HEIGHT)
        .show(ui, |ui| {
            for line in lines {
                ui.label(RichText::new(line).color(t.text));
            }
        });
}

/// The dialog as an agent sees it, and its buttons by id (docs/control-protocol.md 3.2).
impl OneNoteDialogs {
    pub(crate) fn agent_view(&self) -> Option<crate::agent::AgentDialog> {
        use crate::agent::{report_detail, AgentDialog};
        Some(match self.open.as_ref()? {
            Dialog::Report { lines, markdown } => {
                let mut detail = report_detail(lines);
                detail.insert("markdown".to_owned(), serde_json::Value::from(*markdown));
                AgentDialog::new("export_report", tr("onenote-report-title"), &["close"])
                    .with_detail(serde_json::Value::Object(detail))
            }
            Dialog::Converted { lines, backup, .. } => {
                let mut detail = report_detail(lines);
                detail.insert("backup".to_owned(), serde_json::json!(backup));
                AgentDialog::new(
                    "conversion_report",
                    tr("onenote-converted-title"),
                    &["close"],
                )
                .with_detail(serde_json::Value::Object(detail))
            }
            Dialog::Convert {
                to,
                sections,
                pages,
                lines,
            } => {
                let mut detail = report_detail(lines);
                detail.insert("to".to_owned(), serde_json::Value::from(to.as_str()));
                detail.insert("sections".to_owned(), serde_json::Value::from(*sections));
                detail.insert("pages".to_owned(), serde_json::Value::from(*pages));
                AgentDialog::new(
                    "convert_notebook",
                    tr("onenote-convert-title"),
                    &["convert", "cancel"],
                )
                .with_detail(serde_json::Value::Object(detail))
            }
        })
    }

    pub(crate) fn agent_close(&mut self) {
        self.open = None;
    }

    /// Press `button`: the same as clicking it.
    pub(crate) fn agent_answer(
        &mut self,
        button: &str,
        out: &mut Vec<Clicked>,
    ) -> Result<(), String> {
        let Some(view) = self.agent_view() else {
            return Err("no dialog is open".to_owned());
        };
        match (self.open.as_ref(), button) {
            (Some(Dialog::Convert { to, .. }), "convert") => {
                out.push(Clicked {
                    command: ids::NOTEBOOK_CONVERT,
                    args: serde_json::json!({ "to": to, "yes": true }),
                });
                self.open = None;
                Ok(())
            }
            (Some(Dialog::Convert { .. }), "cancel")
            | (Some(Dialog::Report { .. } | Dialog::Converted { .. }), "close") => {
                self.open = None;
                Ok(())
            }
            _ => Err(crate::agent::unknown_button(view.id, button, &view.buttons)),
        }
    }
}
