//! The File backstage: a full-window view with a list of entries on an accent-colored
//! column (Info, New, Open, Print, Export, Close, Options, About) and the chosen entry's page.
//! Esc or the back button returns to the notes. The New and Open pages hold their own buttons
//! (and Open the recent list), so choosing those entries runs nothing by itself.

use craft_ui::buttons::{ButtonVisuals, IconButton, IconButtonStyle};
use craft_ui::tabs::Tab;
use egui::{Color32, CornerRadius, FontId, Frame, Key, Margin, RichText, Sense, Stroke, Ui};
use notecraft_engine::cmd::{ids, CommandId, Status};
use notecraft_engine::recent::Recents;
use notecraft_engine::session::CONVERT_WARNING;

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
            let back = IconButton::new("Back", egui::vec2(36.0, 36.0), &style).show(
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
            if back.on_hover_text("Back to your notes (Esc)").clicked() {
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
                let response = Tab::new(id, item.label, selected)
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
                            item.label,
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
            ui.label(RichText::new(item.label).size(28.0).color(t.text));
            ui.add_space(12.0);
            if item.command == ids::FILE_NEW_NOTEBOOK {
                ui.label(RichText::new("Choose a folder for the new notebook.").color(t.text));
                ui.add_space(12.0);
                if ui.add(start::framed("Choose a Folder", 14.0, t)).clicked() {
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
                ui.label(RichText::new(spec.description).color(t.text));
            }
            if item.command == ids::FILE_INFO && look.can_convert {
                // The warning stays above the button, so the click is an informed one.
                ui.add_space(24.0);
                ui.label(RichText::new("Page format").size(18.0).color(t.text));
                ui.add_space(6.0);
                ui.label(RichText::new(CONVERT_WARNING).color(t.text));
                ui.add_space(8.0);
                if ui
                    .add(start::framed("Convert to Markdown", 14.0, t))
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
                ui.label(RichText::new("Coming Soon").color(t.text_muted));
            }
        });
}

/// The Export page: PDF of the page or of the section, each asking for a file name.
fn export_page(ui: &mut Ui, t: &crate::themes::ThemeTokens, out: &mut Vec<Clicked>) {
    ui.label(
        RichText::new("Save as a PDF file. Text stays selectable and links keep working.")
            .color(t.text),
    );
    for (label, scope, hint) in [
        (
            "Export Page",
            "page",
            "The page shown now, cut into paper-sized pages if it is long.",
        ),
        (
            "Export Section",
            "section",
            "Every page of the section shown now, one after another. Links between those pages jump inside the PDF.",
        ),
    ] {
        ui.add_space(16.0);
        ui.label(RichText::new(hint).color(t.text_muted));
        ui.add_space(6.0);
        let button = start::framed(label, 14.0, t).min_size(egui::vec2(160.0, 34.0));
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
    ui.label(
        RichText::new(
            "Save as one HTML file that opens in any browser. Pictures, ink, shapes, and equations are inside it, and links between pages of a section export jump inside the file.",
        )
        .color(t.text),
    );
    for (label, scope, hint) in [
        (
            "Export Page as HTML",
            "page",
            "The page shown now.",
        ),
        (
            "Export Section as HTML",
            "section",
            "Every page of the section shown now, with a list of the pages at the top. The file is limited to 64 MB; pictures past that are left out and the page says so.",
        ),
    ] {
        ui.add_space(16.0);
        ui.label(RichText::new(hint).color(t.text_muted));
        ui.add_space(6.0);
        let button = start::framed(label, 14.0, t).min_size(egui::vec2(220.0, 34.0));
        if ui.add(button).clicked() {
            out.push(Clicked {
                command: ids::FILE_EXPORT_HTML,
                args: serde_json::json!({ "scope": scope }),
            });
        }
    }
    ui.add_space(28.0);
    ui.label(
        RichText::new(
            "Save the whole notebook folder as a zip file, as it is on disk. The search index is left out; it is rebuilt when the notebook is opened.",
        )
        .color(t.text),
    );
    ui.add_space(16.0);
    let button =
        start::framed("Export Notebook as Zip", 14.0, t).min_size(egui::vec2(220.0, 34.0));
    if ui.add(button).clicked() {
        out.push(Clicked::new(ids::FILE_EXPORT_ZIP, &[]));
    }
}
