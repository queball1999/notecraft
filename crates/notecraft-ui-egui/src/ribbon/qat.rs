//! The Quick Access Toolbar (SH-16): a strip above the ribbon tabs with the commands the user
//! chose (Undo, Redo, and Back to start with), and a Customize dropdown at its end. Right-click
//! a button on the toolbar to remove it; right-click a ribbon button to add it
//! (`qat.add`, `qat.remove`, `qat.reset`). The list lives in the session and the app settings.

use crate::i18n::tr;
use egui::{Align2, FontId, Popup, PopupCloseBehavior, Rect, Sense, SetOpenCommand, Stroke, Ui};
use notecraft_engine::cmd::{ids, CommandId, Map, Value};
use notecraft_engine::quick_access::CHOICES;

use super::spec::{TabKind, CONTEXT_TABS, TABS};
use super::{menus, Clicked, Look};
use crate::icons::{self, Icon, IconColors};
use crate::themes::contrast::{contrast_ratio, AA_NORMAL_TEXT};
use crate::themes::mix;

/// Height of the strip, in points.
pub const HEIGHT: f32 = 26.0;
const BUTTON: egui::Vec2 = egui::vec2(26.0, 22.0);

/// `qat.add` or `qat.remove` for a command.
pub(super) fn qat_click(command: CommandId, id: &str) -> Clicked {
    let mut args = Map::new();
    args.insert("command".to_owned(), Value::from(id));
    Clicked {
        command,
        args: Value::Object(args),
    }
}

/// The icon of the first ribbon button that runs `command`, or one drawn for the commands the
/// ribbon has no button for.
fn icon_of(command: &str) -> Option<Icon> {
    let found = TABS
        .iter()
        .chain(CONTEXT_TABS)
        .find_map(|tab| match tab.kind {
            TabKind::Groups(groups) => groups
                .iter()
                .flat_map(|group| group.buttons())
                .find(|button| button.command.as_str() == command)
                .map(|button| button.icon),
            TabKind::Backstage(_) => None,
        });
    found.or(match command {
        "nav.back" => Some(Icon::Back),
        "nav.forward" => Some(Icon::Forward),
        "page.copy_link" => Some(Icon::Link),
        _ => None,
    })
}

fn enabled(command: &str, look: Look<'_>) -> bool {
    match command {
        "edit.undo" => look.can_undo,
        "edit.redo" => look.can_redo,
        "nav.back" => look.can_back,
        "nav.forward" => look.can_forward,
        _ => true,
    }
}

/// Draw the toolbar in `strip`. Returns the commands clicked.
pub(super) fn show(ui: &mut Ui, strip: Rect, look: Look<'_>) -> Vec<Clicked> {
    let t = look.tokens;
    ui.painter().rect_filled(strip, 0.0, t.ribbon_tab_bg);
    let colored = contrast_ratio(t.ribbon_text, t.ribbon_tab_bg) < AA_NORMAL_TEXT;
    let text = if colored {
        t.accent_text
    } else {
        t.ribbon_text
    };
    let mut out = Vec::new();
    let mut x = strip.min.x + 6.0;
    for command in look.quick_access {
        let rect = Rect::from_min_size(egui::pos2(x, strip.center().y - BUTTON.y / 2.0), BUTTON);
        x += BUTTON.x;
        let Some(spec) = look.registry.get(command) else {
            continue;
        };
        let on = enabled(command, look);
        let id = ui.id().with(("qat", command.as_str()));
        let response = ui.interact(rect, id, if on { Sense::click() } else { Sense::hover() });
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                on,
                crate::i18n::command_label(spec),
            )
        });
        let color = if on { text } else { text.gamma_multiply(0.4) };
        if on && (response.hovered() || response.has_focus()) {
            ui.painter()
                .rect_filled(rect, t.radius, mix(t.ribbon_tab_bg, text, 0.12));
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                t.radius,
                Stroke::new(1.5, t.accent),
                egui::StrokeKind::Inside,
            );
        }
        match icon_of(command) {
            Some(icon) => icons::paint(
                ui.painter(),
                rect.shrink2(egui::vec2(4.0, 2.0)),
                icon,
                IconColors {
                    fg: color,
                    accent: color,
                },
            ),
            None => {
                let letter: String = crate::i18n::command_label(spec).chars().take(1).collect();
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    letter,
                    FontId::proportional(13.0),
                    color,
                );
            }
        }
        let mut tip = format!(
            "{}\n{}",
            crate::i18n::command_label(spec),
            crate::i18n::command_description(spec)
        );
        if let Some(shortcut) = spec.default_shortcut {
            tip.push_str(&format!(" ({shortcut})"));
        }
        let response = response.on_hover_text(tip);
        if on && response.clicked() {
            out.push(Clicked {
                command: spec.id,
                args: Value::Null,
            });
        }
        response.context_menu(|ui| {
            if ui.button(tr("ribbon-qat-remove")).clicked() {
                out.push(qat_click(ids::QAT_REMOVE, command));
                ui.close();
            }
        });
    }
    // The Customize dropdown.
    let rect = Rect::from_min_size(
        egui::pos2(x + 2.0, strip.center().y - BUTTON.y / 2.0),
        egui::vec2(18.0, BUTTON.y),
    );
    let response = ui.interact(rect, ui.id().with("qat_customize"), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr("ribbon-qat-customize"))
    });
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, t.radius, mix(t.ribbon_tab_bg, text, 0.12));
    }
    let c = rect.center();
    ui.painter().add(egui::Shape::line(
        vec![
            c + egui::vec2(-3.5, -1.5),
            c + egui::vec2(0.0, 2.0),
            c + egui::vec2(3.5, -1.5),
        ],
        Stroke::new(1.3, text),
    ));
    let toggle = response.clicked().then_some(SetOpenCommand::Toggle);
    let response = response.on_hover_text(tr("ribbon-qat-customize"));
    Popup::menu(&response)
        .open_memory(toggle)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| customize(ui, look, &mut out));
    out
}

/// The Customize menu: each common command with a check mark when it is on the toolbar
/// (a click adds or removes it), and a way back to the defaults.
fn customize(ui: &mut Ui, look: Look<'_>, out: &mut Vec<Clicked>) {
    ui.spacing_mut().item_spacing.y = 1.0;
    menus::heading(ui, &tr("ribbon-qat-customize"));
    for command in CHOICES {
        let Some(spec) = look.registry.get(command) else {
            continue;
        };
        let on = look.quick_access.iter().any(|have| have == command);
        if menus::choice(ui, &crate::i18n::command_label(spec), on, look).clicked() {
            let id = if on { ids::QAT_REMOVE } else { ids::QAT_ADD };
            out.push(qat_click(id, command));
        }
    }
    ui.separator();
    if menus::row(
        ui,
        &tr("ribbon-qat-reset"),
        super::spec::Preview::None,
        look,
    )
    .clicked()
    {
        out.push(Clicked {
            command: ids::QAT_RESET,
            args: Value::Null,
        });
        ui.close();
    }
}
