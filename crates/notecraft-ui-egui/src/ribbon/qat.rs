//! The Quick Access Toolbar (SH-16): a strip above the ribbon tabs (or below the ribbon, as
//! OneNote can show it) with the items the user chose (Undo, Redo, and Back to start with),
//! and a Customize dropdown at its end. An item is a command button, or a control: the
//! ribbon's own Font, Font Size, Text Highlight Color, or Font Color box or picker, or a Pen
//! Color picker, which opens its menu from the toolbar and sends its own argument. Right-click
//! a button on the toolbar to move or remove it, or drag it to another place; right-click a
//! ribbon button to add it; the Customize menu adds, orders, and removes items and moves the
//! strip (`qat.add`, `qat.remove`, `qat.move`, `qat.position`, `qat.reset`). The list lives in
//! the session and the app settings.

use crate::i18n::{tr, tr_args};
use egui::{
    Align, Align2, FontId, Layout, Popup, PopupCloseBehavior, Rect, Sense, SetOpenCommand, Stroke,
    Ui, UiBuilder,
};
use notecraft_engine::cmd::{ids, CommandId, Map, Value};
use notecraft_engine::quick_access::{control_command, CHOICES, CONTROLS};

use super::spec::{
    Button, ColorMenu, Menu, Palette, Size, TabKind, COLOR_GRID, CONTEXT_TABS, TABS,
};
use super::{button, menus, Clicked, KeyFrame, Look};
use crate::icons::{self, Icon, IconColors};
use crate::themes::contrast::{contrast_ratio, AA_NORMAL_TEXT};
use crate::themes::mix;

/// Height of the strip, in points.
pub const HEIGHT: f32 = 26.0;
const BUTTON: egui::Vec2 = egui::vec2(26.0, 22.0);
/// Room kept at the right of the strip for the Customize arrow.
const CUSTOMIZE_WIDTH: f32 = 24.0;

/// The pen color picker of the toolbar: the Draw tab has no button of its own for it (the
/// color is in each pen's menu), so the toolbar has one that colors the pen in use.
static PEN_COLOR: Button =
    Button::icon("ribbon-qat-pen-color", Icon::Pen, ids::DRAW_COLOR).colors(ColorMenu {
        split: false,
        arg: "color",
        colors: COLOR_GRID,
        columns: 10,
        palette: Palette::Theme,
        default: 0x1F1F1F,
        none: None,
        none_last: false,
        custom: true,
    });

/// The ribbon control that toolbar item `id` stands for: the box or picker button, or `None`
/// when `id` is not a control.
pub(super) fn control_button(id: &str) -> Option<&'static Button> {
    let command = control_command(id)?;
    if command == ids::DRAW_COLOR.as_str() {
        return Some(&PEN_COLOR);
    }
    TABS.iter()
        .chain(CONTEXT_TABS)
        .filter_map(|tab| match tab.kind {
            TabKind::Groups(groups) => Some(groups),
            TabKind::Backstage(_) => None,
        })
        .flat_map(|groups| groups.iter().flat_map(|group| group.buttons()))
        .find(|button| {
            button.command.as_str() == command
                && matches!(button.menu, Menu::Combo(_) | Menu::Colors(_))
        })
}

/// The toolbar item id a ribbon button can be added as: its command when a click runs it with
/// no arguments, or the control id of a color picker; `None` for the rest (boxes are added
/// from the Customize menu).
pub(super) fn item_of(button: &Button) -> Option<&'static str> {
    if button.args.is_empty() && matches!(button.menu, Menu::None | Menu::Split(_)) {
        return Some(button.command.as_str());
    }
    if matches!(button.menu, Menu::Colors(_)) {
        return CONTROLS
            .iter()
            .find(|(_, command)| *command == button.command.as_str())
            .map(|(control, _)| *control);
    }
    None
}

/// The name of toolbar item `id`, in the current locale.
fn item_label(id: &str, look: Look<'_>) -> Option<String> {
    if control_command(id).is_some() {
        return control_button(id).map(Button::text);
    }
    look.registry.get(id).map(crate::i18n::command_label)
}

/// The place a drag released at `x` puts the item at `from`: the number of other items whose
/// middle is left of `x`.
fn drop_place(centers: &[f32], from: usize, x: f32) -> usize {
    centers
        .iter()
        .enumerate()
        .filter(|(index, center)| *index != from && **center < x)
        .count()
}

/// `qat.add` or `qat.remove` for a command.
pub(super) fn qat_click(command: CommandId, id: &str) -> Clicked {
    let mut args = Map::new();
    args.insert("command".to_owned(), Value::from(id));
    Clicked {
        command,
        args: Value::Object(args),
    }
}

/// `qat.move` for `id` to place `to`.
fn move_click(id: &str, to: usize) -> Clicked {
    let mut args = Map::new();
    args.insert("command".to_owned(), Value::from(id));
    args.insert("to".to_owned(), Value::from(to));
    Clicked {
        command: ids::QAT_MOVE,
        args: Value::Object(args),
    }
}

/// `qat.position` above or below.
fn position_click(below: bool) -> Clicked {
    let mut args = Map::new();
    args.insert(
        "position".to_owned(),
        Value::from(if below { "below" } else { "above" }),
    );
    Clicked {
        command: ids::QAT_POSITION,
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
        "edit.cut" | "edit.copy" => look.can_copy,
        _ => true,
    }
}

/// One drag in progress or just released: the item's place, and where the pointer is.
struct Drag {
    from: usize,
    x: f32,
    released: bool,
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
    let limit = strip.max.x - CUSTOMIZE_WIDTH;
    // The middle of each item drawn, for a drag to find its place; and the drag, if any.
    let mut centers: Vec<f32> = Vec::new();
    let mut drag: Option<Drag> = None;
    for (place, item) in look.quick_access.iter().enumerate() {
        if let Some(control) = control_button(item) {
            let width = button::icon_only_width(control);
            if x + width > limit {
                break;
            }
            let rect = Rect::from_min_size(
                egui::pos2(x, strip.center().y - button::SMALL_HEIGHT / 2.0),
                egui::vec2(width, button::SMALL_HEIGHT),
            );
            x += width + 2.0;
            centers.push(rect.center().x);
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(rect)
                    .id_salt(("qat_control", item.as_str()))
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    let keys = KeyFrame {
                        tips: Vec::new(),
                        press: None,
                    };
                    button::show_sized(ui, control, Size::IconOnly, look, &keys, 0.0, &mut out);
                },
            );
            continue;
        }
        let rect = Rect::from_min_size(egui::pos2(x, strip.center().y - BUTTON.y / 2.0), BUTTON);
        if x + BUTTON.x > limit {
            break;
        }
        x += BUTTON.x;
        centers.push(rect.center().x);
        let Some(spec) = look.registry.get(item) else {
            continue;
        };
        let on = enabled(item, look);
        let id = ui.id().with(("qat", item.as_str()));
        // A button with nothing to do still has its menu and can be dragged, but is not a Tab
        // stop.
        let sense = if on {
            Sense::click_and_drag()
        } else {
            Sense::CLICK | Sense::DRAG
        };
        let response = ui.interact(rect, id, sense);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                on,
                crate::i18n::command_label(spec),
            )
        });
        if response.dragged() || response.drag_stopped() {
            if let Some(pos) = ui.input(|input| input.pointer.latest_pos()) {
                drag = Some(Drag {
                    from: place,
                    x: pos.x,
                    released: response.drag_stopped(),
                });
            }
        }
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
        match icon_of(item) {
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
        let response = if response.dragged() {
            response
        } else {
            response.on_hover_text(tip)
        };
        if on && response.clicked() {
            out.push(Clicked {
                command: spec.id,
                args: Value::Null,
            });
        }
        let count = look.quick_access.len();
        response.context_menu(|ui| {
            if ui
                .add_enabled(place > 0, egui::Button::new(tr("ribbon-qat-move-up")))
                .clicked()
            {
                out.push(move_click(item, place - 1));
                ui.close();
            }
            if ui
                .add_enabled(
                    place + 1 < count,
                    egui::Button::new(tr("ribbon-qat-move-down")),
                )
                .clicked()
            {
                out.push(move_click(item, place + 1));
                ui.close();
            }
            if ui.button(tr("ribbon-qat-remove")).clicked() {
                out.push(qat_click(ids::QAT_REMOVE, item));
                ui.close();
            }
        });
    }
    // A drag shows where the item would land, and the release moves it.
    if let Some(drag) = drag {
        let to = drop_place(&centers, drag.from, drag.x);
        if drag.released {
            if to != drag.from {
                if let Some(item) = look.quick_access.get(drag.from) {
                    out.push(move_click(item, to));
                }
            }
        } else {
            // The line stands before the item now at that place, or after the last one.
            let others: Vec<f32> = centers
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != drag.from)
                .map(|(_, center)| *center)
                .collect();
            let line_x = match others.get(to) {
                Some(center) => center - BUTTON.x / 2.0,
                None => others
                    .last()
                    .map_or(strip.min.x + 6.0, |c| c + BUTTON.x / 2.0),
            };
            ui.painter().vline(
                line_x,
                (strip.center().y - BUTTON.y / 2.0)..=(strip.center().y + BUTTON.y / 2.0),
                Stroke::new(2.0, t.accent),
            );
        }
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

/// A small button in an order row of the Customize menu: an up or down arrow or a cross, named
/// `name` for screen readers.
fn row_button(ui: &mut Ui, kind: RowButton, on: bool, name: &str, look: Look<'_>) -> bool {
    let t = look.tokens;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(20.0, 20.0),
        if on { Sense::click() } else { Sense::hover() },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on, name));
    let base = ui.visuals().text_color();
    let color = if on { base } else { base.gamma_multiply(0.35) };
    if on && (response.hovered() || response.has_focus()) {
        ui.painter().rect_filled(rect, t.radius, t.hover);
    }
    let c = rect.center();
    let stroke = Stroke::new(1.4, color);
    let points = match kind {
        RowButton::Up => vec![
            c + egui::vec2(-4.0, 2.0),
            c + egui::vec2(0.0, -2.0),
            c + egui::vec2(4.0, 2.0),
        ],
        RowButton::Down => vec![
            c + egui::vec2(-4.0, -2.0),
            c + egui::vec2(0.0, 2.0),
            c + egui::vec2(4.0, -2.0),
        ],
        RowButton::Remove => {
            ui.painter().line_segment(
                [c + egui::vec2(-3.5, -3.5), c + egui::vec2(3.5, 3.5)],
                stroke,
            );
            vec![c + egui::vec2(3.5, -3.5), c + egui::vec2(-3.5, 3.5)]
        }
    };
    ui.painter().add(egui::Shape::line(points, stroke));
    on && response.clicked()
}

#[derive(Clone, Copy)]
enum RowButton {
    Up,
    Down,
    Remove,
}

/// The Customize menu: each common command and control with a check mark when it is on the
/// toolbar (a click adds or removes it), the order of the items with Move Up, Move Down, and
/// Remove for each, where the toolbar is shown, and a way back to the defaults.
fn customize(ui: &mut Ui, look: Look<'_>, out: &mut Vec<Clicked>) {
    ui.spacing_mut().item_spacing.y = 1.0;
    menus::heading(ui, &tr("ribbon-qat-customize"));
    let choices = CHOICES
        .iter()
        .chain(CONTROLS.iter().map(|(control, _)| control));
    for item in choices {
        let Some(label) = item_label(item, look) else {
            continue;
        };
        let on = look.quick_access.iter().any(|have| have == item);
        if menus::choice(ui, &label, on, look).clicked() {
            let id = if on { ids::QAT_REMOVE } else { ids::QAT_ADD };
            out.push(qat_click(id, item));
        }
    }
    if !look.quick_access.is_empty() {
        ui.separator();
        menus::heading(ui, &tr("ribbon-qat-order"));
        let count = look.quick_access.len();
        for (place, item) in look.quick_access.iter().enumerate() {
            let Some(label) = item_label(item, look) else {
                continue;
            };
            ui.horizontal(|ui| {
                ui.set_min_width(240.0);
                let name = |key: &str| tr_args(key, &[("name", label.clone().into())]);
                ui.add_sized(
                    [160.0, 20.0],
                    egui::Label::new(label.as_str())
                        .truncate()
                        .selectable(false),
                );
                if row_button(
                    ui,
                    RowButton::Up,
                    place > 0,
                    &name("ribbon-qat-move-up-item"),
                    look,
                ) {
                    out.push(move_click(item, place - 1));
                }
                if row_button(
                    ui,
                    RowButton::Down,
                    place + 1 < count,
                    &name("ribbon-qat-move-down-item"),
                    look,
                ) {
                    out.push(move_click(item, place + 1));
                }
                if row_button(
                    ui,
                    RowButton::Remove,
                    true,
                    &name("ribbon-qat-remove-item"),
                    look,
                ) {
                    out.push(qat_click(ids::QAT_REMOVE, item));
                }
            });
        }
    }
    ui.separator();
    let below = look.quick_access_below;
    let label = if below {
        tr("ribbon-qat-show-above")
    } else {
        tr("ribbon-qat-show-below")
    };
    if menus::row(ui, &label, super::spec::Preview::None, look).clicked() {
        out.push(position_click(!below));
        ui.close();
    }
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
