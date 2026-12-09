//! The Notebook Properties dialog (`file.notebook_properties`), as in OneNote: the display
//! name, the color, where the notebook is stored, and the storage format with its Convert
//! button. It is a centered window; Esc closes it. OK sends `notebook.rename` and
//! `notebook.set_color` for what changed; Convert sends `notebook.convert` without `yes`, which
//! opens the conversion question; Open Folder sends `file.notebook_open_folder`. Nothing here
//! changes the session itself.

use egui::{Context, Id, RichText, Sense, Stroke};
use notecraft_engine::cmd::ids;
use serde_json::Value;

use crate::i18n::{tr, tr_args};
use crate::nav::COLOR_CHOICES;
use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;

/// Widest the dialog text gets, in points.
const WIDTH: f32 = 460.0;
/// Side of a color swatch, in points.
const SWATCH: f32 = 22.0;

/// What the dialog is editing.
#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    notebook: String,
    name: String,
    original_name: String,
    color: u32,
    original_color: u32,
    path: Option<String>,
    folder_exists: bool,
    /// `markdown`, `onenote`, or `none` (a sample notebook with no folder).
    storage: String,
    sections: u64,
    pages: u64,
}

/// The dialog state: at most one notebook's properties are open.
#[derive(Debug, Default)]
pub(crate) struct NotebookProps {
    open: Option<State>,
}

fn parse_color(text: &str) -> u32 {
    u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0x9FD3E8) & 0x00FF_FFFF
}

fn rgb(c: u32) -> egui::Color32 {
    egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

impl NotebookProps {
    /// Open the dialog from the result of `file.notebook_properties`.
    pub(crate) fn open_from(&mut self, value: &Value) {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let number = |key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
        let color = parse_color(&text("color"));
        self.open = Some(State {
            notebook: text("notebook"),
            name: text("name"),
            original_name: text("name"),
            color,
            original_color: color,
            path: value.get("path").and_then(Value::as_str).map(str::to_owned),
            folder_exists: value
                .get("folder_exists")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            storage: text("storage"),
            sections: number("sections"),
            pages: number("pages"),
        });
    }

    /// Draw the dialog, pushing the commands a button asks for.
    pub(crate) fn show(&mut self, ctx: &Context, t: &ThemeTokens, out: &mut Vec<Clicked>) {
        let Some(mut state) = self.open.take() else {
            return;
        };
        let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut keep = true;
        egui::Window::new(tr("notebook-props-title"))
            .id(Id::new("notebook_properties"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                let name_label = ui.label(RichText::new(tr("notebook-props-name")).color(t.text));
                ui.add(
                    egui::TextEdit::singleline(&mut state.name)
                        .desired_width(f32::INFINITY)
                        .char_limit(200),
                )
                .labelled_by(name_label.id);
                ui.add_space(10.0);
                ui.label(RichText::new(tr("notebook-props-color")).color(t.text));
                ui.horizontal_wrapped(|ui| {
                    for (name_key, rgb_value) in COLOR_CHOICES {
                        swatch(ui, t, &tr(name_key), rgb_value, &mut state.color);
                    }
                });
                ui.add_space(10.0);
                ui.label(RichText::new(tr("notebook-props-location")).color(t.text));
                match &state.path {
                    Some(path) => {
                        ui.label(RichText::new(path).color(t.text_muted));
                        ui.add_space(4.0);
                        let open = ui.add_enabled(
                            state.folder_exists,
                            egui::Button::new(tr("notebook-props-open-folder")),
                        );
                        if open.clicked() {
                            out.push(Clicked {
                                command: ids::FILE_NOTEBOOK_OPEN_FOLDER,
                                args: serde_json::json!({ "id": state.notebook }),
                            });
                        }
                    }
                    None => {
                        ui.label(RichText::new(tr("notebook-props-no-folder")).color(t.text_muted));
                    }
                }
                ui.add_space(10.0);
                ui.label(
                    RichText::new(tr_args(
                        "notebook-props-contents",
                        &[
                            ("sections", state.sections.into()),
                            ("pages", state.pages.into()),
                        ],
                    ))
                    .color(t.text_muted),
                );
                storage_section(ui, t, &state, out, &mut keep);
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("dialog-ok")).clicked() {
                        apply(&state, out);
                        close = true;
                    }
                    if ui.button(tr("dialog-cancel")).clicked() {
                        close = true;
                    }
                });
            });
        if !(close || !keep) {
            self.open = Some(state);
        }
    }
}

/// The storage format row: what the notebook is stored as, and the Convert button.
fn storage_section(
    ui: &mut egui::Ui,
    t: &ThemeTokens,
    state: &State,
    out: &mut Vec<Clicked>,
    keep: &mut bool,
) {
    ui.add_space(10.0);
    ui.label(RichText::new(tr("notebook-props-storage")).color(t.text));
    let (now, button, to) = match state.storage.as_str() {
        "onenote" => (
            tr("notebook-props-storage-onenote"),
            Some(tr("backstage-storage-to-markdown")),
            "markdown",
        ),
        "markdown" => (
            tr("notebook-props-storage-markdown"),
            Some(tr("backstage-storage-to-onenote")),
            "onenote",
        ),
        _ => (tr("notebook-props-storage-none"), None, ""),
    };
    ui.label(RichText::new(now).color(t.text_muted));
    if let Some(button) = button {
        ui.add_space(4.0);
        if ui.button(button).clicked() {
            // The question dialog takes over; the changes made here are applied first.
            apply(state, out);
            out.push(Clicked {
                command: ids::NOTEBOOK_CONVERT,
                args: serde_json::json!({ "to": to }),
            });
            *keep = false;
        }
    }
}

/// A clickable color circle; the current color has a ring.
fn swatch(ui: &mut egui::Ui, t: &ThemeTokens, name: &str, value: u32, current: &mut u32) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(SWATCH, SWATCH), Sense::click());
    let selected = *current == value;
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, name));
    let painter = ui.painter();
    painter.circle_filled(rect.center(), SWATCH / 2.0 - 2.0, rgb(value));
    if selected {
        painter.circle_stroke(rect.center(), SWATCH / 2.0, Stroke::new(2.0, t.text));
    } else if response.hovered() {
        painter.circle_stroke(rect.center(), SWATCH / 2.0, Stroke::new(1.0, t.border));
    }
    response.clone().on_hover_text(name);
    if response.clicked() {
        *current = value;
    }
}

/// Send what changed: the name and the color.
fn apply(state: &State, out: &mut Vec<Clicked>) {
    let name = state.name.trim();
    if !name.is_empty() && name != state.original_name {
        out.push(Clicked {
            command: ids::NOTEBOOK_RENAME,
            args: serde_json::json!({ "id": state.notebook, "name": name }),
        });
    }
    if state.color != state.original_color {
        out.push(Clicked {
            command: ids::NOTEBOOK_SET_COLOR,
            args: serde_json::json!({ "id": state.notebook, "color": format!("#{:06X}", state.color) }),
        });
    }
}

/// The dialog as an agent sees it, and its buttons by id (docs/control-protocol.md 3.2).
impl NotebookProps {
    /// The buttons of the open dialog: Open Folder only while the folder is there, Convert
    /// only for a notebook stored as Markdown or in OneNote format.
    fn agent_buttons(state: &State) -> Vec<&'static str> {
        let mut buttons = vec!["ok", "cancel"];
        if state.path.is_some() && state.folder_exists {
            buttons.push("open_folder");
        }
        if matches!(state.storage.as_str(), "markdown" | "onenote") {
            buttons.push("convert");
        }
        buttons
    }

    pub(crate) fn agent_view(&self) -> Option<crate::agent::AgentDialog> {
        let state = self.open.as_ref()?;
        let mut view =
            crate::agent::AgentDialog::new("notebook_properties", tr("notebook-props-title"), &[])
                .with_detail(serde_json::json!({
                    "notebook": state.notebook,
                    "name": state.name,
                    "color": format!("#{:06X}", state.color),
                    "path": state.path,
                    "storage": state.storage,
                    "sections": state.sections,
                    "pages": state.pages,
                }));
        view.buttons = Self::agent_buttons(state);
        Some(view)
    }

    pub(crate) fn agent_close(&mut self) {
        self.open = None;
    }

    /// Press `button`: the same as clicking it. `name` and `color` (`#RRGGBB`) in `args` are
    /// typed and picked first.
    pub(crate) fn agent_answer(
        &mut self,
        button: &str,
        args: &serde_json::Map<String, Value>,
        out: &mut Vec<Clicked>,
    ) -> Result<(), String> {
        let Some(mut state) = self.open.take() else {
            return Err("no dialog is open".to_owned());
        };
        let buttons = Self::agent_buttons(&state);
        if !buttons.contains(&button) {
            let error = crate::agent::unknown_button("notebook_properties", button, &buttons);
            self.open = Some(state);
            return Err(error);
        }
        if let Some(name) = args.get("name").and_then(Value::as_str) {
            state.name = name.chars().take(200).collect();
        }
        if let Some(color) = args.get("color").and_then(Value::as_str) {
            let hex = color.trim().trim_start_matches('#');
            match u32::from_str_radix(hex, 16) {
                Ok(value) if hex.len() == 6 => state.color = value,
                _ => {
                    self.open = Some(state);
                    return Err("color must be #RRGGBB".to_owned());
                }
            }
        }
        match button {
            "ok" => apply(&state, out),
            "open_folder" => {
                out.push(Clicked {
                    command: ids::FILE_NOTEBOOK_OPEN_FOLDER,
                    args: serde_json::json!({ "id": state.notebook }),
                });
                // Open Folder leaves the dialog open.
                self.open = Some(state);
            }
            "convert" => {
                let to = if state.storage == "onenote" {
                    "markdown"
                } else {
                    "onenote"
                };
                apply(&state, out);
                out.push(Clicked {
                    command: ids::NOTEBOOK_CONVERT,
                    args: serde_json::json!({ "to": to }),
                });
            }
            // Cancel: nothing changes.
            _ => {}
        }
        Ok(())
    }
}
