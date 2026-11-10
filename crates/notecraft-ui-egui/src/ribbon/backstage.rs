//! The File backstage: a full-window view with a list of entries on an accent-colored
//! column (Info, New, Open, Print, Export, Close, Options, About) and the chosen entry's page.
//! Esc or the back button returns to the notes. The New and Open pages hold their own buttons
//! (and Open the recent list), so choosing those entries runs nothing by itself.

use crate::i18n::tr;
use craft_ui::buttons::{ButtonVisuals, IconButton, IconButtonStyle};
use craft_ui::tabs::Tab;
use egui::{Color32, CornerRadius, FontId, Frame, Key, Margin, RichText, Sense, Stroke, Ui};
use notecraft_engine::cmd::{ids, CommandId, Status};
use notecraft_engine::recent::Recents;

use super::spec::{Item, TabKind, TABS};
use super::{Clicked, Look, Ribbon};
use crate::about::AppInfo;
use crate::icons::{self, Icon, IconColors};
use crate::start;
use crate::themes::mix;

const NAV_WIDTH: f32 = 200.0;
const ENTRY_HEIGHT: f32 = 36.0;

/// The backstage entries, from the File tab in the spec.
fn entries() -> &'static [Item] {
    TABS.iter()
        .find_map(|tab| match tab.kind {
            TabKind::Backstage(items) => Some(items),
            TabKind::Groups(_) => None,
        })
        .unwrap_or(&[])
}

/// Entries whose page has its own buttons instead of running the entry's command.
fn has_own_page(item: &Item) -> bool {
    item.command == ids::FILE_NEW_NOTEBOOK
        || item.command == ids::FILE_OPEN
        || item.command == ids::FILE_EXPORT
}

/// The index of the entry that runs `command`.
pub(super) fn index_of(command: CommandId) -> Option<usize> {
    entries().iter().position(|item| item.command == command)
}

pub(super) fn show(
    ribbon: &mut Ribbon,
    ui: &mut Ui,
    look: Look<'_>,
    recents: &Recents,
    about: &AppInfo,
    out: &mut Vec<Clicked>,
) {
    let t = look.tokens;
    let items = entries();
    if ui.input(|input| input.key_pressed(Key::Escape)) {
        ribbon.close_backstage();
        return;
    }
    let hover_fill = mix(t.accent, t.accent_text, 0.15);
    let selected_fill = mix(t.accent, t.accent_text, 0.25);

    egui::Panel::left("backstage_nav")
        .exact_size(NAV_WIDTH)
        .resizable(false)
        .frame(Frame::NONE.fill(t.accent).inner_margin(Margin::same(8)))
        .show(ui, |ui| {
            let plain = ButtonVisuals {
                fill: Color32::TRANSPARENT,
                stroke: Stroke::NONE,
                icon: t.accent_text,
            };
            let style = IconButtonStyle {
                normal: plain,
                hovered: ButtonVisuals {
                    fill: hover_fill,
                    ..plain
                },
                pressed: None,
                selected: plain,
                corner_radius: CornerRadius::same(18),
                focus_stroke: Stroke::new(1.5, t.accent_text),
            };
            let back = IconButton::new(&tr("backstage-back"), egui::vec2(36.0, 36.0), &style).show(
                ui,
                |ui, rect, color| {
                    let colors = IconColors {
                        fg: color,
                        accent: color,
                    };
                    icons::paint(ui.painter(), rect.shrink(6.0), Icon::Back, colors);
                },
            );
            let back = crate::a11y::plain_button(back);
            if back.on_hover_text(tr("backstage-back-tip")).clicked() {
                ribbon.close_backstage();
            }
            ui.add_space(12.0);

            for (index, item) in items.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), ENTRY_HEIGHT),
                    Sense::hover(),
                );
                let selected = ribbon.backstage == Some(index);
                let id = ui.id().with(("backstage_entry", index));
                let response = Tab::new(id, &item.text(), selected)
                    .focus_stroke(Stroke::new(1.5, t.accent_text))
                    .show_at(ui, rect, |ui, response| {
                        let fill = if selected {
                            selected_fill
                        } else if response.hovered() {
                            hover_fill
                        } else {
                            Color32::TRANSPARENT
                        };
                        let painter = ui.painter();
                        painter.rect_filled(rect, CornerRadius::same(t.radius), fill);
                        painter.text(
                            rect.left_center() + egui::vec2(14.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            item.text(),
                            FontId::proportional(15.0),
                            t.accent_text,
                        );
                    });
                if response.clicked() {
                    ribbon.backstage = Some(index);
                    if !has_own_page(item) {
                        out.push(Clicked::new(item.command, item.args));
                    }
                }
            }
        });

    let current = ribbon.backstage.and_then(|index| items.get(index));
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(t.canvas_bg).inner_margin(Margin::same(32)))
        .show(ui, |ui| {
            let Some(item) = current else {
                return;
            };
            if item.command == ids::FILE_ABOUT {
                crate::about::show(ui, t, about, out);
                return;
            }
            ui.label(RichText::new(item.text()).size(28.0).color(t.text));
            ui.add_space(12.0);
            if item.command == ids::FILE_NEW_NOTEBOOK {
                ui.label(RichText::new(tr("backstage-new-notebook-hint")).color(t.text));
                ui.add_space(12.0);
                if ui
                    .add(start::framed(&tr("backstage-choose-folder"), 14.0, t))
                    .clicked()
                {
                    out.push(Clicked::new(ids::FILE_NEW_NOTEBOOK, &[]));
                }
                return;
            }
            if item.command == ids::FILE_OPEN {
                start::action_buttons(ui, t, out);
                ui.add_space(24.0);
                start::recent_list(ui, recents, t, out);
                return;
            }
            if item.command == ids::FILE_EXPORT {
                export_page(ui, t, out);
                return;
            }
            let spec = look.registry.get(item.command.as_str());
            if let Some(spec) = spec {
                ui.label(RichText::new(crate::i18n::command_description(spec)).color(t.text));
            }
            if item.command == ids::FILE_INFO && look.can_convert {
                // The warning stays above the button, so the click is an informed one.
                ui.add_space(24.0);
                ui.label(
                    RichText::new(tr("backstage-page-format"))
                        .size(18.0)
                        .color(t.text),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(notecraft_engine::session::convert_warning()).color(t.text));
                ui.add_space(8.0);
                if ui
                    .add(start::framed(&tr("backstage-convert-markdown"), 14.0, t))
                    .clicked()
                {
                    out.push(Clicked {
                        command: ids::PAGE_CONVERT_TO_MARKDOWN,
                        args: serde_json::json!({ "confirm": true }),
                    });
                }
            }
            if spec.is_none_or(|spec| spec.status == Status::ComingSoon) {
                ui.add_space(8.0);
                ui.label(RichText::new(tr("ribbon-coming-soon")).color(t.text_muted));
            }
        });
}

/// The Export page: PDF of the page or of the section, each asking for a file name.
fn export_page(ui: &mut Ui, t: &crate::themes::ThemeTokens, out: &mut Vec<Clicked>) {
    ui.label(RichText::new(tr("export-pdf-intro")).color(t.text));
    for (label, scope, hint) in [
        (tr("export-pdf-page"), "page", tr("export-pdf-page-hint")),
        (
            tr("export-pdf-section"),
            "section",
            tr("export-pdf-section-hint"),
        ),
    ] {
        ui.add_space(16.0);
        ui.label(RichText::new(hint).color(t.text_muted));
        ui.add_space(6.0);
        let button = start::framed(&label, 14.0, t).min_size(egui::vec2(160.0, 34.0));
        if ui.add(button).clicked() {
            out.push(Clicked {
                command: ids::FILE_EXPORT_PDF,
                args: serde_json::json!({ "scope": scope }),
            });
        }
    }
    export_web_and_zip(ui, t, out);
}

/// The HTML and zip exports (PR 3.8), below the PDF ones.
fn export_web_and_zip(ui: &mut Ui, t: &crate::themes::ThemeTokens, out: &mut Vec<Clicked>) {
    ui.add_space(28.0);
    ui.label(RichText::new(tr("export-html-intro")).color(t.text));
    for (label, scope, hint) in [
        (tr("export-html-page"), "page", tr("export-html-page-hint")),
        (
            tr("export-html-section"),
            "section",
            tr("export-html-section-hint"),
        ),
    ] {
        ui.add_space(16.0);
        ui.label(RichText::new(hint).color(t.text_muted));
        ui.add_space(6.0);
        let button = start::framed(&label, 14.0, t).min_size(egui::vec2(220.0, 34.0));
        if ui.add(button).clicked() {
            out.push(Clicked {
                command: ids::FILE_EXPORT_HTML,
                args: serde_json::json!({ "scope": scope }),
            });
        }
    }
    ui.add_space(28.0);
    ui.label(RichText::new(tr("export-zip-intro")).color(t.text));
    ui.add_space(16.0);
    let button = start::framed(&tr("export-zip-button"), 14.0, t).min_size(egui::vec2(220.0, 34.0));
    if ui.add(button).clicked() {
        out.push(Clicked::new(ids::FILE_EXPORT_ZIP, &[]));
    }
}
