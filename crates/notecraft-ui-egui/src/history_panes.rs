//! The History tab panes (build_plan/05 PR 3.5): Page Versions and the Notebook Recycle Bin.
//! They read the session's pane state and return commands; they never change the session
//! themselves.

use crate::i18n::{tr, tr_args};
use egui::{Color32, RichText, Ui};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::Session;

use crate::ribbon::Clicked;
use crate::search_pane::command;
use crate::themes::{mix, ThemeTokens};

/// Width the panes start at, in points.
pub(crate) const WIDTH: f32 = 340.0;

/// What the Page Versions pane remembers between frames: the drawing of the version shown.
#[derive(Debug, Default)]
pub(crate) struct VersionsUi {
    preview: crate::canvas::preview::PreviewUi,
}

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
                .button(tr("dialog-close"))
                .on_hover_text(tr("history-close-this-pane"))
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
        tr_args("history-size-bytes", &[("bytes", bytes.into())])
    } else if bytes < 1024 * 1024 {
        tr_args(
            "history-size-kb",
            &[("size", format!("{:.1}", bytes as f64 / 1024.0).into())],
        )
    } else {
        tr_args(
            "history-size-mb",
            &[(
                "size",
                format!("{:.1}", bytes as f64 / (1024.0 * 1024.0)).into(),
            )],
        )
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
    state_ui: &mut VersionsUi,
    t: &ThemeTokens,
    out: &mut Vec<Clicked>,
) {
    let state = session.versions();
    header(
        ui,
        &tr("history-page-versions"),
        ids::HISTORY_VERSIONS_CLOSE,
        t,
        out,
    );
    if state.page.is_none() {
        ui.label(RichText::new(tr("history-select-a-page-to-see-its")).color(t.text_muted));
        return;
    }
    if state.rows.is_empty() {
        ui.label(
            RichText::new(tr("history-no-earlier-versions-yet-notecraft-keeps"))
                .color(t.text_muted),
        );
        return;
    }
    ui.label(
        RichText::new(tr_args(
            "history-versions-count",
            &[("count", state.rows.len().into())],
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
                let mut lines = vec![
                    (when.clone(), 13.0, t.sidebar_text),
                    (size_text(version.size), 11.5, t.text_muted),
                ];
                // OneNote shows who made each version.
                let name = match version.author.as_deref() {
                    Some(author) => {
                        lines.push((
                            tr_args("history-version-by", &[("author", author.into())]),
                            11.5,
                            t.text_muted,
                        ));
                        tr_args(
                            "history-version-name-by",
                            &[("when", when.as_str().into()), ("author", author.into())],
                        )
                    }
                    None => tr_args("history-version-name", &[("when", when.as_str().into())]),
                };
                let response = pick_row(ui, selected, &lines, t);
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
        ui.label(RichText::new(tr("history-select-a-version-to-read-it")).color(t.text_muted));
        return;
    };
    ui.horizontal(|ui| {
        if ui
            .button(tr("history-restore-version"))
            .on_hover_text(tr("history-make-this-version-the-page-the"))
            .clicked()
        {
            out.push(command(
                ids::HISTORY_VERSIONS_RESTORE,
                &[("file", selected)],
            ));
        }
        if ui
            .button(tr("history-delete-version"))
            .on_hover_text(tr("history-delete-this-version-for-good"))
            .clicked()
        {
            out.push(command(ids::HISTORY_VERSIONS_DELETE, &[("file", selected)]));
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new(tr("history-read-only-view")).color(t.text_muted));
    let page_title = session
        .current_page()
        .map(|page| page.title.clone())
        .unwrap_or_default();
    egui::ScrollArea::vertical()
        .id_salt("page_versions_preview")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            match state.view.as_deref() {
                Some(view) if view.text.trim().is_empty() && !view.has_canvas_content() => {
                    ui.label(
                        RichText::new(tr("history-this-version-has-no-text")).color(t.text_muted),
                    );
                }
                // The page as it was, drawn as the canvas draws it. Nothing here can be edited.
                Some(view) => {
                    state_ui.preview.show_page(
                        ui,
                        view,
                        &page_title,
                        &tr("history-version-view"),
                        t,
                        session,
                    );
                }
                None => {
                    ui.label(
                        RichText::new(tr("history-this-version-has-no-text")).color(t.text_muted),
                    );
                }
            };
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
        &tr("history-notebook-recycle-bin"),
        ids::HISTORY_RECYCLE_CLOSE,
        t,
        out,
    );
    ui.label(RichText::new(tr("history-deleted-pages-and-sections-are-kept")).color(t.text_muted));
    ui.add_space(4.0);
    let count = state.items.len();
    ui.horizontal(|ui| {
        let empty = ui
            .add_enabled(
                count > 0,
                egui::Button::new(tr("history-empty-recycle-bin")),
            )
            .on_hover_text(tr("history-delete-everything-here-for-good"));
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
                    RichText::new(tr_args("history-confirm-empty", &[("count", count.into())]))
                        .color(t.sidebar_text),
                );
                ui.horizontal(|ui| {
                    if ui.button(tr("history-delete-all")).clicked() {
                        let mut map = Map::new();
                        map.insert("confirm".to_owned(), Value::Bool(true));
                        out.push(Clicked {
                            command: ids::HISTORY_RECYCLE_EMPTY,
                            args: Value::Object(map),
                        });
                    }
                    if ui.button(tr("history-keep-items")).clicked() {
                        out.push(plain(ids::HISTORY_RECYCLE_CANCEL));
                    }
                });
            });
    }
    ui.separator();
    if count == 0 {
        ui.label(RichText::new(tr("history-the-recycle-bin-is-empty")).color(t.text_muted));
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("recycle_items")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for item in &state.items {
                let when = session.time_text(i64::try_from(item.deleted).unwrap_or(0));
                let place = if item.parent().is_empty() {
                    tr("history-original-place-top")
                } else {
                    tr_args("history-original-place", &[("place", item.parent().into())])
                };
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr_args(
                        "history-item-title-kind",
                        &[
                            ("title", item.title().into()),
                            (
                                "kind",
                                crate::i18n::label_text("trash-kind", item.kind.label()).into(),
                            ),
                        ],
                    ))
                    .strong()
                    .color(t.sidebar_text),
                );
                ui.label(RichText::new(place).size(11.5).color(t.text_muted));
                ui.label(
                    RichText::new(tr_args(
                        "history-deleted-when",
                        &[("when", when.as_str().into())],
                    ))
                    .size(11.5)
                    .color(t.text_muted),
                );
                ui.horizontal(|ui| {
                    let restore = named(
                        ui.button(tr("dialog-restore"))
                            .on_hover_text(tr("history-put-it-back-where-it-was")),
                        tr_args("history-restore-item", &[("title", item.title().into())]),
                    );
                    if restore.clicked() {
                        out.push(command(
                            ids::HISTORY_RECYCLE_RESTORE,
                            &[("slot", &item.slot)],
                        ));
                    }
                    let delete = named(
                        ui.button(tr("dialog-delete"))
                            .on_hover_text(tr("history-delete-it-for-good")),
                        tr_args("history-delete-item", &[("title", item.title().into())]),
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
