//! The Page Templates pane (build_plan/05 PR 3.5): categories of templates, a click makes a
//! page from one, Save current page as a template, and the default template of the section
//! shown. It reads the session and returns commands.

use crate::i18n::{tr, tr_args};
use egui::{RichText, Ui};
use notecraft_engine::cmd::ids;
use notecraft_engine::templates::CATEGORIES;
use notecraft_engine::Session;

use crate::ribbon::Clicked;
use crate::search_pane::command;
use crate::themes::ThemeTokens;

/// Width the pane starts at, in points.
pub(crate) const WIDTH: f32 = 320.0;

/// Size of a template's thumbnail, in points (the proportions of a letter page).
const THUMB: egui::Vec2 = egui::vec2(66.0, 85.0);
/// Most thumbnails kept; past it the cache starts over.
const MAX_PREVIEWS: usize = 64;

/// A template drawn small: the page it reads as and its cached layout.
#[derive(Debug, Default)]
struct Thumb {
    view: Option<std::sync::Arc<notecraft_engine::PageView>>,
    ui: crate::canvas::preview::PreviewUi,
}

/// What the pane remembers between frames: the name typed for a new template and the
/// thumbnails of the templates, which are made once and kept until the list changes.
#[derive(Debug, Default)]
pub(crate) struct TemplatesUi {
    pub name: String,
    previews: std::collections::HashMap<String, Thumb>,
    /// The `TemplatesState::generation` the thumbnails were made for.
    seen: u64,
}

#[cfg(test)]
impl TemplatesUi {
    /// How many thumbnails are kept (tests).
    pub(crate) fn thumbnail_count(&self) -> usize {
        self.previews.len()
    }
}

fn named(response: egui::Response, name: String) -> egui::Response {
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name.clone()));
    response
}

/// Draw the pane. Pushes the commands the user asked for into `out`.
pub(crate) fn show(
    ui: &mut Ui,
    session: &Session,
    state: &mut TemplatesUi,
    t: &ThemeTokens,
    out: &mut Vec<Clicked>,
) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("templates-templates"))
                .strong()
                .color(t.sidebar_text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(tr("dialog-close"))
                .on_hover_text(tr("templates-close-the-templates-pane"))
                .clicked()
            {
                out.push(Clicked {
                    command: ids::INSERT_PAGE_TEMPLATE_CLOSE,
                    args: notecraft_engine::cmd::Value::Null,
                });
            }
        });
    });
    ui.label(RichText::new(tr("templates-click-a-template-to-add-a")).color(t.text_muted));
    ui.add_space(4.0);

    // A template saved or deleted, or the pane opened again: make the thumbnails again.
    let generation = session.templates_state().generation;
    if state.seen != generation || state.previews.len() > MAX_PREVIEWS {
        state.previews.clear();
        state.seen = generation;
    }
    let all = session.page_templates();
    let section = session.selection().section.clone();
    let default = session.templates_state().default.clone();
    egui::ScrollArea::vertical()
        .id_salt("templates_list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for category in CATEGORIES {
                let items: Vec<_> = all.iter().filter(|t| t.category == category).collect();
                if items.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(RichText::new(category).strong().color(t.sidebar_text))
                    .id_salt(("template_category", category))
                    .default_open(true)
                    .show(ui, |ui| {
                        for template in items {
                            ui.horizontal(|ui| {
                                let thumb = state
                                    .previews
                                    .entry(template.id.clone())
                                    .or_insert_with(|| Thumb {
                                        view: session
                                            .template_view(&template.id)
                                            .map(std::sync::Arc::new),
                                        ui: crate::canvas::preview::PreviewUi::default(),
                                    });
                                if let Some(view) = thumb.view.clone() {
                                    let drawn = thumb.ui.show_thumbnail(
                                        ui,
                                        &template.id,
                                        &view,
                                        THUMB,
                                        t,
                                        session,
                                    );
                                    drawn.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Other,
                                            true,
                                            tr_args(
                                                "templates-preview-of",
                                                &[("name", template.name.as_str().into())],
                                            ),
                                        )
                                    });
                                }
                                ui.vertical(|ui| {
                                    let is_default =
                                        default.as_deref() == Some(template.id.as_str());
                                    let label = if is_default {
                                        tr_args(
                                            "templates-default-suffix",
                                            &[("name", template.name.as_str().into())],
                                        )
                                    } else {
                                        template.name.clone()
                                    };
                                    let button = named(
                                        ui.button(label).on_hover_text(tr(
                                            "templates-add-a-page-from-this-template",
                                        )),
                                        tr_args(
                                            "templates-use-name",
                                            &[("name", template.name.as_str().into())],
                                        ),
                                    );
                                    if button.clicked() {
                                        out.push(command(
                                            ids::INSERT_PAGE_TEMPLATE,
                                            &[("template", &template.id)],
                                        ));
                                    }
                                    if template.user {
                                        let delete = named(
                                            ui.small_button(tr("dialog-delete")).on_hover_text(tr(
                                                "templates-delete-this-template-for-good",
                                            )),
                                            tr_args(
                                                "templates-delete-name",
                                                &[("name", template.name.as_str().into())],
                                            ),
                                        );
                                        if delete.clicked() {
                                            out.push(command(
                                                ids::INSERT_PAGE_TEMPLATE_DELETE,
                                                &[("template", &template.id)],
                                            ));
                                        }
                                    }
                                });
                            });
                        }
                    });
            }
            ui.separator();
            ui.label(
                RichText::new(tr("templates-save-current-page-as-a-template"))
                    .strong()
                    .color(t.sidebar_text),
            );
            let can_save = session.selection().page.is_some() && session.templates_dir().is_some();
            ui.horizontal(|ui| {
                let field = ui.add_enabled(
                    can_save,
                    egui::TextEdit::singleline(&mut state.name)
                        .hint_text(tr("templates-template-name"))
                        .desired_width(150.0),
                );
                field.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::TextEdit,
                        true,
                        tr("templates-template-name"),
                    )
                });
                let name = state.name.trim().to_owned();
                let save = ui.add_enabled(
                    can_save && !name.is_empty(),
                    egui::Button::new(tr("dialog-save")),
                );
                let enter = field.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && !name.is_empty();
                if (save.clicked() || enter) && can_save {
                    out.push(command(ids::INSERT_PAGE_TEMPLATE_SAVE, &[("name", &name)]));
                    state.name.clear();
                }
            });
            if session.templates_dir().is_none() {
                ui.label(
                    RichText::new(tr("templates-your-own-templates-need-a-settings"))
                        .size(11.5)
                        .color(t.text_muted),
                );
            } else {
                ui.label(
                    RichText::new(tr("templates-the-whole-page-is-kept"))
                        .size(11.5)
                        .color(t.text_muted),
                );
            }
            ui.separator();
            ui.label(
                RichText::new(tr("templates-default-template-for-new-pages-in"))
                    .strong()
                    .color(t.sidebar_text),
            );
            let Some(section) = section else {
                return;
            };
            let current = default
                .as_deref()
                .and_then(|id| all.iter().find(|t| t.id == id))
                .map_or_else(|| tr("dialog-none"), |t| t.name.clone());
            egui::ComboBox::from_id_salt("template_default")
                .selected_text(current)
                .width(ui.available_width().max(120.0))
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(default.is_none(), tr("dialog-none"))
                        .clicked()
                    {
                        out.push(command(
                            ids::INSERT_PAGE_TEMPLATE_DEFAULT,
                            &[("section", &section)],
                        ));
                    }
                    for template in &all {
                        let chosen = default.as_deref() == Some(template.id.as_str());
                        if ui.selectable_label(chosen, &template.name).clicked() {
                            out.push(command(
                                ids::INSERT_PAGE_TEMPLATE_DEFAULT,
                                &[("section", &section), ("template", &template.id)],
                            ));
                        }
                    }
                })
                .response
                .widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::ComboBox,
                        true,
                        tr("templates-default-template-for-new-pages"),
                    )
                });
        });
}
