//! The History tab panes (build_plan/05 PR 3.5): Page Versions and the Notebook Recycle Bin.
//! They read the session's pane state and return commands; they never change the session
//! themselves.

use egui::{Color32, RichText, Ui};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::Session;

use crate::ribbon::Clicked;
use crate::search_pane::command;
use crate::themes::{mix, ThemeTokens};

/// Width the panes start at, in points.
pub(crate) const WIDTH: f32 = 340.0;

fn plain(id: notecraft_engine::cmd::CommandId) -> Clicked {
    Clicked {
        command: id,
        args: Value::Null,
    }
}

fn header(
    ui: &mut Ui,
    title: &str,
    close_id: notecraft_engine::cmd::CommandId,
    t: &ThemeTokens,
    out: &mut Vec<Clicked>,
) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong().color(t.sidebar_text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("Close")
                .on_hover_text("Close this pane")
                .clicked()
            {
                out.push(plain(close_id));
            }
        });
    });
    ui.add_space(4.0);
}

/// Name a button for screen readers and tests ("Restore Meeting" instead of "Restore").
fn named(response: egui::Response, name: String) -> egui::Response {
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name.clone()));
    response
}

/// `1.2 KB`, `340 bytes`: a size for a list.
fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} bytes")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// A row that can be clicked, with the selected one marked.
fn pick_row(
    ui: &mut Ui,
    selected: bool,
    lines: &[(String, f32, Color32)],
    t: &ThemeTokens,
) -> egui::Response {
    let width = ui.available_width();
    let pad = 6.0;
    let galleys: Vec<_> = lines
        .iter()
        .map(|(text, size, color)| {
            ui.painter().layout(
                text.clone(),
                egui::FontId::proportional(*size),
                *color,
                width - 2.0 * pad,
            )
        })
        .collect();
    let height = 2.0 * pad + galleys.iter().map(|g| g.size().y).sum::<f32>();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(t.radius),
            mix(t.sidebar_bg, t.accent, 0.25),
        );
    } else if response.hovered() || response.has_focus() {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(t.radius),
            mix(t.sidebar_bg, t.sidebar_text, 0.08),
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            egui::CornerRadius::same(t.radius),
            egui::Stroke::new(1.5, t.accent),
            egui::StrokeKind::Inside,
        );
    }
    let mut y = rect.min.y + pad;
    for ((_, _, color), galley) in lines.iter().zip(galleys) {
        let height = galley.size().y;
        painter.galley(egui::pos2(rect.min.x + pad, y), galley, *color);
        y += height;
    }
    response
}

/// The Page Versions pane.
pub(crate) fn show_versions(
    ui: &mut Ui,
    session: &Session,
    t: &ThemeTokens,
    out: &mut Vec<Clicked>,
) {
    let state = session.versions();
    header(ui, "Page Versions", ids::HISTORY_VERSIONS_CLOSE, t, out);
    if state.page.is_none() {
        ui.label(RichText::new("Select a page to see its earlier versions.").color(t.text_muted));
        return;
    }
    if state.rows.is_empty() {
        ui.label(
            RichText::new(
                "No earlier versions yet. NoteCraft keeps a copy of a page before it saves over it, at most once every 10 minutes.",
            )
            .color(t.text_muted),
        );
        return;
    }
    ui.label(
        RichText::new(format!(
            "{} earlier versions of this page",
            state.rows.len()
        ))
        .color(t.text_muted),
    );
    ui.add_space(4.0);
    let list_height = (ui.available_height() * 0.4).clamp(90.0, 260.0);
    egui::ScrollArea::vertical()
        .id_salt("page_versions_list")
        .max_height(list_height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for version in &state.rows {
                let selected = state.selected.as_deref() == Some(version.file.as_str());
                let when = session.time_text(version.taken);
                let lines = [
                    (when.clone(), 13.0, t.sidebar_text),
                    (size_text(version.size), 11.5, t.text_muted),
                ];
                let response = pick_row(ui, selected, &lines, t);
                let name = format!("Version {when}");
                let response = named(response, name);
                if response.clicked() {
                    out.push(command(
                        ids::HISTORY_VERSIONS_SELECT,
                        &[("file", &version.file)],
                    ));
                }
            }
        });
    ui.separator();
    let Some(selected) = &state.selected else {
        ui.label(RichText::new("Select a version to read it here.").color(t.text_muted));
        return;
    };
    ui.horizontal(|ui| {
        if ui
            .button("Restore Version")
            .on_hover_text(
                "Make this version the page. The text now on the page is kept as a version.",
            )
            .clicked()
        {
            out.push(command(
                ids::HISTORY_VERSIONS_RESTORE,
                &[("file", selected)],
            ));
        }
        if ui
            .button("Delete Version")
            .on_hover_text("Delete this version for good")
            .clicked()
        {
            out.push(command(ids::HISTORY_VERSIONS_DELETE, &[("file", selected)]));
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new("Read-only preview (text only)").color(t.text_muted));
    let preview = state.preview.as_deref().unwrap_or_default();
    egui::ScrollArea::vertical()
        .id_salt("page_versions_preview")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if preview.is_empty() {
                ui.label(RichText::new("This version has no text.").color(t.text_muted));
            } else {
                // A plain label: nothing here can be edited.
                ui.add(egui::Label::new(RichText::new(preview).color(t.sidebar_text)).wrap());
            }
        });
}

/// The Notebook Recycle Bin pane.
pub(crate) fn show_recycle(
    ui: &mut Ui,
    session: &Session,
    t: &ThemeTokens,
    out: &mut Vec<Clicked>,
) {
    let state = session.recycle();
    header(
        ui,
        "Notebook Recycle Bin",
        ids::HISTORY_RECYCLE_CLOSE,
        t,
        out,
    );
    ui.label(
        RichText::new("Deleted pages and sections are kept here for 60 days.").color(t.text_muted),
    );
    ui.add_space(4.0);
    let count = state.items.len();
    ui.horizontal(|ui| {
        let empty = ui
            .add_enabled(count > 0, egui::Button::new("Empty Recycle Bin"))
            .on_hover_text("Delete everything here for good");
        if empty.clicked() {
            out.push(plain(ids::HISTORY_RECYCLE_EMPTY));
        }
    });
    if state.confirm_empty {
        egui::Frame::new()
            .fill(mix(t.sidebar_bg, t.accent, 0.18))
            .corner_radius(egui::CornerRadius::same(t.radius))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Delete {count} {} for good? This cannot be undone.",
                        if count == 1 { "item" } else { "items" }
                    ))
                    .color(t.sidebar_text),
                );
                ui.horizontal(|ui| {
                    if ui.button("Delete All").clicked() {
                        let mut map = Map::new();
                        map.insert("confirm".to_owned(), Value::Bool(true));
                        out.push(Clicked {
                            command: ids::HISTORY_RECYCLE_EMPTY,
                            args: Value::Object(map),
                        });
                    }
                    if ui.button("Keep Items").clicked() {
                        out.push(plain(ids::HISTORY_RECYCLE_CANCEL));
                    }
                });
            });
    }
    ui.separator();
    if count == 0 {
        ui.label(RichText::new("The Recycle Bin is empty.").color(t.text_muted));
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("recycle_items")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for item in &state.items {
                let when = session.time_text(i64::try_from(item.deleted).unwrap_or(0));
                let place = if item.parent().is_empty() {
                    "Original place: top of the notebook".to_owned()
                } else {
                    format!("Original place: {}", item.parent())
                };
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("{} ({})", item.title(), item.kind.label()))
                        .strong()
                        .color(t.sidebar_text),
                );
                ui.label(RichText::new(place).size(11.5).color(t.text_muted));
                ui.label(
                    RichText::new(format!("Deleted {when}"))
                        .size(11.5)
                        .color(t.text_muted),
                );
                ui.horizontal(|ui| {
                    let restore = named(
                        ui.button("Restore")
                            .on_hover_text("Put it back where it was"),
                        format!("Restore {}", item.title()),
                    );
                    if restore.clicked() {
                        out.push(command(
                            ids::HISTORY_RECYCLE_RESTORE,
                            &[("slot", &item.slot)],
                        ));
                    }
                    let delete = named(
                        ui.button("Delete").on_hover_text("Delete it for good"),
                        format!("Delete {}", item.title()),
                    );
                    if delete.clicked() {
                        out.push(command(
                            ids::HISTORY_RECYCLE_DELETE,
                            &[("slot", &item.slot)],
                        ));
                    }
                });
                ui.separator();
            }
        });
}
