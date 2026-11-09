//! The Page Templates pane (build_plan/05 PR 3.5): categories of templates, a click makes a
//! page from one, Save current page as a template, and the default template of the section
//! shown. It reads the session and returns commands.

use egui::{RichText, Ui};
use notecraft_engine::cmd::ids;
use notecraft_engine::templates::CATEGORIES;
use notecraft_engine::Session;

use crate::ribbon::Clicked;
use crate::search_pane::command;
use crate::themes::ThemeTokens;

/// Width the pane starts at, in points.
pub(crate) const WIDTH: f32 = 320.0;

/// What the pane remembers between frames: the name typed for a new template.
#[derive(Debug, Default)]
pub(crate) struct TemplatesUi {
    pub name: String,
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
        ui.label(RichText::new("Templates").strong().color(t.sidebar_text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("Close")
                .on_hover_text("Close the Templates pane")
                .clicked()
            {
                out.push(Clicked {
                    command: ids::INSERT_PAGE_TEMPLATE_CLOSE,
                    args: notecraft_engine::cmd::Value::Null,
                });
            }
        });
    });
    ui.label(RichText::new("Click a template to add a page made from it.").color(t.text_muted));
    ui.add_space(4.0);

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
                                let is_default = default.as_deref() == Some(template.id.as_str());
                                let label = if is_default {
                                    format!("{} (default)", template.name)
                                } else {
                                    template.name.clone()
                                };
                                let button = named(
                                    ui.button(label)
                                        .on_hover_text("Add a page from this template"),
                                    format!("Use template {}", template.name),
                                );
                                if button.clicked() {
                                    out.push(command(
                                        ids::INSERT_PAGE_TEMPLATE,
                                        &[("template", &template.id)],
                                    ));
                                }
                                if template.user {
                                    let delete = named(
                                        ui.small_button("Delete")
                                            .on_hover_text("Delete this template for good"),
                                        format!("Delete template {}", template.name),
                                    );
                                    if delete.clicked() {
                                        out.push(command(
                                            ids::INSERT_PAGE_TEMPLATE_DELETE,
                                            &[("template", &template.id)],
                                        ));
                                    }
                                }
                            });
                        }
                    });
            }
            ui.separator();
            ui.label(
                RichText::new("Save current page as a template")
                    .strong()
                    .color(t.sidebar_text),
            );
            let can_save = session.selection().page.is_some() && session.templates_dir().is_some();
            ui.horizontal(|ui| {
                let field = ui.add_enabled(
                    can_save,
                    egui::TextEdit::singleline(&mut state.name)
                        .hint_text("Template name")
                        .desired_width(150.0),
                );
                field.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Template name")
                });
                let name = state.name.trim().to_owned();
                let save = ui.add_enabled(can_save && !name.is_empty(), egui::Button::new("Save"));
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
                    RichText::new("Your own templates need a settings folder.")
                        .size(11.5)
                        .color(t.text_muted),
                );
            } else {
                ui.label(
                    RichText::new("Text is kept; ink and positions are not.")
                        .size(11.5)
                        .color(t.text_muted),
                );
            }
            ui.separator();
            ui.label(
                RichText::new("Default template for new pages in this section")
                    .strong()
                    .color(t.sidebar_text),
            );
            let Some(section) = section else {
                return;
            };
            let current = default
                .as_deref()
                .and_then(|id| all.iter().find(|t| t.id == id))
                .map_or("None", |t| t.name.as_str());
            egui::ComboBox::from_id_salt("template_default")
                .selected_text(current)
                .width(ui.available_width().max(120.0))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(default.is_none(), "None").clicked() {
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
                        "Default template for new pages",
                    )
                });
        });
}
