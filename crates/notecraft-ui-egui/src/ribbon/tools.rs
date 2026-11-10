//! The Draw tab's pens and highlighters. The list is data the user keeps (add, delete, color,
//! thickness; the app saves it in its settings), so these buttons are drawn from
//! [`Look::tools`] rather than from the spec. Each tool is a tall pen whose band and tip show
//! its color; the one in use sits raised. Clicking a tool picks it up (`draw.tool_select`);
//! clicking the tool in use opens its menu: a preview of the stroke, Thickness, Recent Colors,
//! Colors, More Colors, Eyedropper, and Delete Tool.

use crate::i18n::{tr, tr_args};
use craft_ui::buttons::IconButton;
use egui::{
    Color32, CornerRadius, Id, Popup, PopupCloseBehavior, Response, Sense, SetOpenCommand, Shape,
    Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
};
use notecraft_core::InkTexture;
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::{MAX_PEN_POINTS, MIN_PEN_POINTS};

use super::spec::Preview;
use super::{button, menus, Clicked, Look, ToolView};
use crate::icons::{self, ToolShape};
use crate::themes::{hex, mix};

/// Width of a tool button in the classic ribbon, in points.
const TOOL_WIDTH: f32 = 30.0;
/// Width of a tool button in the simplified ribbon.
pub(super) const COMPACT_WIDTH: f32 = 20.0;
/// Width of the tool menu, in points.
const MENU_WIDTH: f32 = 200.0;
/// Swatch size in the Colors grid, and the gap between swatches.
const CELL: f32 = 28.0;
const GAP: f32 = 4.0;
/// Swatches per row in the Colors grid, as in OneNote.
const COLUMNS: usize = 4;

/// The pen colors, four to a row: warm hues, cool hues, greens, then grays. Original values.
pub const PEN_COLORS: [(&str, u32); 16] = [
    ("ink-color-olive-brown", 0x7A5B14),
    ("ink-color-burnt-orange", 0xE36C09),
    ("ink-color-hot-pink", 0xE5185D),
    ("ink-color-red", 0xE81123),
    ("ink-color-lavender", 0x9B7FD1),
    ("ink-color-violet", 0xB146C2),
    ("ink-color-pink", 0xF06AAE),
    ("ink-color-light-blue", 0x3AA7E8),
    ("ink-color-teal-blue", 0x0A7EA4),
    ("ink-color-dark-teal", 0x00706A),
    ("ink-color-green", 0x3DAE49),
    ("ink-color-dark-green", 0x107C41),
    ("ink-color-white", 0xFFFFFF),
    ("ink-color-light-gray", 0xBDBDBD),
    ("ink-color-gray", 0x7A7A7A),
    ("ink-color-black", 0x000000),
];

/// Thickness choices in points for a pen and for a highlighter.
pub const PEN_SIZES: [f32; 6] = [0.5, 1.0, 2.0, 3.5, 5.0, 8.0];
pub const HIGHLIGHTER_SIZES: [f32; 6] = [4.0, 6.0, 8.0, 12.0, 16.0, 24.0];

/// A name for a color: the palette's own, or the nearest basic hue.
pub fn color_name(rgb: u32) -> String {
    tr(color_name_id(rgb))
}

/// The message id of [`color_name`].
fn color_name_id(rgb: u32) -> &'static str {
    if let Some((name, _)) = PEN_COLORS.iter().find(|(_, value)| *value == rgb) {
        return name;
    }
    let [_, r, g, b] = rgb.to_be_bytes();
    let (h, s, v) = egui::ecolor::hsv_from_rgb([
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    ]);
    if v < 0.25 {
        return "ink-color-black";
    }
    if s < 0.15 {
        return if v > 0.85 {
            "ink-color-white"
        } else {
            "ink-color-gray"
        };
    }
    let degrees = h * 360.0;
    match degrees {
        d if !(15.0..345.0).contains(&d) => "ink-color-red",
        d if d < 40.0 => "ink-color-orange",
        d if d < 70.0 => "ink-color-yellow",
        d if d < 160.0 => "ink-color-green",
        d if d < 200.0 => "ink-color-turquoise",
        d if d < 255.0 => "ink-color-blue",
        d if d < 290.0 => "ink-color-purple",
        _ => "ink-color-pink",
    }
}

/// The name of a pen texture other than the plain pen and the pencil.
pub fn texture_name(texture: InkTexture) -> String {
    tr(match texture {
        InkTexture::Plain => "ink-texture-plain",
        InkTexture::Pencil => "ink-texture-pencil",
        InkTexture::Rainbow => "ink-texture-rainbow",
        InkTexture::Galaxy => "ink-texture-galaxy",
        InkTexture::Lava => "ink-texture-lava",
        InkTexture::Ocean => "ink-texture-ocean",
        InkTexture::Gold => "ink-texture-gold",
        InkTexture::Silver => "ink-texture-silver",
        InkTexture::Bronze => "ink-texture-bronze",
        InkTexture::RoseGold => "ink-texture-rose-gold",
    })
}

/// The name of a tool, for its tooltip and its screen reader name: "Red Pen".
pub fn tool_label(view: ToolView) -> String {
    let [r, g, b, _] = view.color;
    let rgb = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
    let color = color_name(rgb);
    let id = match view.texture {
        InkTexture::Plain if view.highlighter => "ribbon-tool-highlighter",
        InkTexture::Plain => "ribbon-tool-pen",
        // The pencil is named by its color; the other textures are named for their look.
        InkTexture::Pencil => "ribbon-tool-pencil",
        _ => {
            return tr_args(
                "ribbon-tool-textured",
                &[("texture", texture_name(view.texture).into())],
            )
        }
    };
    tr_args(id, &[("color", color.into())])
}

/// The next thickness up or down from `width` in points: a quarter point at the thin end, a
/// half under 6, a point above. Kept within what the commands accept.
pub fn step_width(width: f32, thicker: bool) -> f32 {
    let step = if width < 2.0 {
        0.25
    } else if width < 6.0 {
        0.5
    } else {
        1.0
    };
    let next = if thicker { width + step } else { width - step };
    next.clamp(MIN_PEN_POINTS, MAX_PEN_POINTS)
}

fn color32([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn rgb_of([r, g, b, _]: [u8; 4]) -> u32 {
    u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

fn object(pairs: &[(&str, Value)]) -> Value {
    let mut map = Map::new();
    for (name, value) in pairs {
        map.insert((*name).to_owned(), value.clone());
    }
    Value::Object(map)
}

fn eyedropper_id() -> Id {
    Id::new("draw_eyedropper")
}

/// Whether the Eyedropper is waiting for a click on the page.
pub(crate) fn eyedropper_active(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(eyedropper_id()))
        .unwrap_or(false)
}

/// Start or stop the Eyedropper. The canvas takes the next click on a stroke.
pub(crate) fn set_eyedropper(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|data| data.insert_temp(eyedropper_id(), on));
}

/// The command that picks up tool `index`.
fn select(index: usize) -> Clicked {
    Clicked {
        command: ids::DRAW_TOOL_SELECT,
        args: object(&[("index", Value::from(index))]),
    }
}

/// Draw every tool as a tall button, `height` tall.
pub(super) fn show(ui: &mut Ui, look: Look<'_>, height: f32, out: &mut Vec<Clicked>) {
    ui.spacing_mut().item_spacing.x = 2.0;
    for (index, view) in look.tools.iter().enumerate() {
        tool_button(ui, index, *view, look, egui::vec2(TOOL_WIDTH, height), out);
    }
}

/// Width the tools take in a group: full height tools, or the narrow ones when `compact`.
pub(super) fn width(look: Look<'_>, compact: bool) -> f32 {
    let each = if compact { COMPACT_WIDTH } else { TOOL_WIDTH };
    let n = look.tools.len() as f32;
    n * each + (n - 1.0).max(0.0) * 2.0
}

/// Draw every tool as a narrow icon button, for the simplified ribbon.
pub(super) fn show_compact(ui: &mut Ui, look: Look<'_>, out: &mut Vec<Clicked>) {
    for (index, view) in look.tools.iter().enumerate() {
        let size = egui::vec2(COMPACT_WIDTH, button::SMALL_HEIGHT);
        tool_button(ui, index, *view, look, size, out);
    }
}

/// Width the compact tool buttons take, with their gaps.
pub(super) fn compact_width(look: Look<'_>) -> f32 {
    look.tools.len() as f32 * (COMPACT_WIDTH + 2.0)
}

/// The tools as menu rows that pick them up (More Options, when the row has no room).
pub(super) fn menu_rows(ui: &mut Ui, look: Look<'_>, out: &mut Vec<Clicked>) {
    for (index, view) in look.tools.iter().enumerate() {
        let current = look.selected_tool == Some(index);
        let label = tool_label(*view);
        if menus::choice(ui, &label, current, look).clicked() {
            out.push(select(index));
            ui.close();
        }
    }
}

fn tool_button(
    ui: &mut Ui,
    index: usize,
    view: ToolView,
    look: Look<'_>,
    size: egui::Vec2,
    out: &mut Vec<Clicked>,
) {
    let tokens = look.tokens;
    let selected = look.selected_tool == Some(index);
    let label = tool_label(view);
    let style = button::style(tokens);
    let compact = size.y <= button::SMALL_HEIGHT + 0.5;
    let response = IconButton::new(&label, size, &style)
        .selected(selected)
        .show(ui, |ui, rect, fg| {
            // The tool in use sits raised; the others rest lower.
            let lift = if compact {
                0.0
            } else if selected {
                -2.0
            } else {
                5.0
            };
            let inner = if compact {
                rect.shrink2(egui::vec2(2.0, 0.0))
            } else {
                rect.shrink2(egui::vec2(3.0, 5.0))
            };
            let icon = inner.translate(egui::vec2(0.0, lift));
            let shape = if view.highlighter {
                ToolShape::Highlighter
            } else if view.texture == InkTexture::Pencil {
                ToolShape::Pencil
            } else {
                ToolShape::Pen
            };
            icons::paint_tool(
                ui.painter(),
                icon,
                shape,
                color32(view.color),
                tokens.canvas_bg,
                fg,
            );
        });
    let response = crate::a11y::plain_button(response);
    let clicked = response.clicked();
    if clicked && !selected {
        out.push(select(index));
    }
    // Clicking the tool in use opens its menu.
    let toggle = (clicked && selected).then_some(SetOpenCommand::Toggle);
    Popup::menu(&response)
        .open_memory(toggle)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| menu(ui, index, view, look, out));
    let tip = if selected {
        tr_args("ribbon-tool-click-again", &[("label", label.into())])
    } else {
        label
    };
    let _ = response.on_hover_text(tip);
}

/// The menu of the tool in use.
fn menu(ui: &mut Ui, index: usize, view: ToolView, look: Look<'_>, out: &mut Vec<Clicked>) {
    let ctx = ui.ctx().clone();
    ui.set_min_width(MENU_WIDTH);
    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
    stroke_preview(ui, view, look);
    menus::heading(ui, &tr("ribbon-tool-thickness"));
    thickness_row(ui, view, look, out);

    // A pen with a look of its own (not the pencil) has no color to pick: its menu is the
    // preview, the thickness, and Delete Tool.
    if !view.texture.uses_color() {
        menus::heading(ui, &texture_name(view.texture));
        ui.separator();
        delete_row(ui, index, look, out);
        return;
    }

    let recent: Vec<[u8; 4]> = menus::recent_colors(&ctx)
        .iter()
        .filter_map(|c| crate::color::parse(c))
        .take(COLUMNS * 2)
        .collect();
    if !recent.is_empty() {
        menus::heading(ui, &tr("ribbon-colors-recent"));
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            for rgba in &recent {
                let name = crate::color::format_hex(*rgba);
                if swatch(ui, color32(*rgba), &name, *rgba == view.color, look).clicked() {
                    picked = Some(*rgba);
                }
            }
        });
        if let Some(rgba) = picked {
            pick_color(&ctx, rgba, out);
            ui.close();
            return;
        }
    }

    menus::heading(ui, &tr("ribbon-tool-colors"));
    let mut picked = None;
    for chunk in PEN_COLORS.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            for (name, rgb) in chunk {
                let rgba = [(rgb >> 16) as u8, (rgb >> 8) as u8, *rgb as u8, u8::MAX];
                let current = rgb_of(view.color) == *rgb;
                if swatch(ui, hex(*rgb), &tr(name), current, look).clicked() {
                    picked = Some(rgba);
                }
            }
        });
    }
    if let Some(rgba) = picked {
        pick_color(&ctx, rgba, out);
        ui.close();
        return;
    }

    ui.separator();
    if menus::row(ui, &tr("ribbon-colors-more"), Preview::None, look).clicked() {
        menus::open_colors_dialog(&ctx, ids::DRAW_COLOR, "color", view.color);
        ui.close();
    }
    if menus::row(ui, &tr("ribbon-tool-eyedropper"), Preview::None, look)
        .on_hover_text(tr("ribbon-tool-eyedropper-tip"))
        .clicked()
    {
        set_eyedropper(&ctx, true);
        ui.close();
    }
    delete_row(ui, index, look, out);
}

/// The Delete Tool row of a tool's menu.
fn delete_row(ui: &mut Ui, index: usize, look: Look<'_>, out: &mut Vec<Clicked>) {
    if menus::row(ui, &tr("ribbon-tool-delete"), Preview::None, look).clicked() {
        out.push(Clicked {
            command: ids::DRAW_TOOL_DELETE,
            args: object(&[("index", Value::from(index))]),
        });
        ui.close();
    }
}

/// Run `draw.color` with `rgba` and remember it among the Recent Colors.
fn pick_color(ctx: &egui::Context, rgba: [u8; 4], out: &mut Vec<Clicked>) {
    let hex = crate::color::format_hex(rgba);
    menus::pick(ctx, ids::DRAW_COLOR, "color", &hex, out);
}

/// A short curve drawn with the tool's color and thickness, so a change shows at once.
fn stroke_preview(ui: &mut Ui, view: ToolView, look: Look<'_>) {
    let tokens = look.tokens;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(MENU_WIDTH, 40.0), Sense::hover());
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Label, true, tr("ribbon-tool-stroke-preview"))
    });
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        CornerRadius::same(tokens.radius),
        mix(tokens.canvas_bg, tokens.text, 0.04),
    );
    let width = (view.width_pt * 96.0 / 72.0).clamp(1.0, 24.0);
    if view.texture != InkTexture::Plain {
        // The same mesh the page paints, so the preview is the look of the stroke.
        let [r, g, b, _] = view.color;
        crate::canvas::paint_pen_sample(
            &painter,
            rect,
            view.texture,
            notecraft_core::InkColor([r, g, b, u8::MAX]),
            width,
        );
        return;
    }
    let mut color = color32(view.color);
    if view.highlighter {
        color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 140);
    }
    let (left, right) = (rect.min.x + 18.0, rect.max.x - 18.0);
    let points: Vec<egui::Pos2> = (0..=32)
        .map(|i| {
            let t = i as f32 / 32.0;
            let x = left + (right - left) * t;
            let y = rect.center().y + (t * std::f32::consts::TAU).sin() * 7.0;
            egui::pos2(x, y)
        })
        .collect();
    if let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) {
        painter.add(Shape::line(points, Stroke::new(width, color)));
        // Round ends, as the pen draws.
        painter.circle_filled(first, width / 2.0, color);
        painter.circle_filled(last, width / 2.0, color);
    }
}

/// The Thickness row: a minus button, the sizes as dots (the current one ringed), a plus.
fn thickness_row(ui: &mut Ui, view: ToolView, look: Look<'_>, out: &mut Vec<Clicked>) {
    let sizes = if view.highlighter {
        &HIGHLIGHTER_SIZES
    } else {
        &PEN_SIZES
    };
    let widest = sizes.last().copied().unwrap_or(1.0);
    let set = |width: f32, out: &mut Vec<Clicked>| {
        out.push(Clicked {
            command: ids::DRAW_THICKNESS,
            args: object(&[("width", Value::from(f64::from(width)))]),
        });
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if step_button(ui, &tr("ribbon-tool-thinner"), false, look).clicked() {
            set(step_width(view.width_pt, false), out);
        }
        for &width in sizes {
            let current = (width - view.width_pt).abs() < 1.0e-3;
            if size_dot(ui, width, widest, current, look).clicked() {
                set(width, out);
            }
        }
        if step_button(ui, &tr("ribbon-tool-thicker"), true, look).clicked() {
            set(step_width(view.width_pt, true), out);
        }
    });
}

/// The minus or plus button of the Thickness row.
fn step_button(ui: &mut Ui, label: &str, plus: bool, look: Look<'_>) -> Response {
    let t = look.tokens;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(t.radius), t.hover);
    }
    let stroke = Stroke::new(1.5, ui.visuals().text_color());
    let c = rect.center();
    ui.painter().hline((c.x - 4.5)..=(c.x + 4.5), c.y, stroke);
    if plus {
        ui.painter().vline(c.x, (c.y - 4.5)..=(c.y + 4.5), stroke);
    }
    response.on_hover_text(label)
}

/// One size of the Thickness row: a dot as wide as the stroke it stands for, ringed when it is
/// the current size.
fn size_dot(ui: &mut Ui, width: f32, widest: f32, current: bool, look: Look<'_>) -> Response {
    let t = look.tokens;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::click());
    let name = tr_args("ribbon-tool-size-pt", &[("width", width.into())]);
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, current, &name));
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(t.radius), t.hover);
    }
    let diameter = 4.0 + 12.0 * (width / widest).clamp(0.0, 1.0);
    ui.painter()
        .circle_filled(rect.center(), diameter / 2.0, ui.visuals().text_color());
    if current {
        ui.painter()
            .circle_stroke(rect.center(), 10.0, Stroke::new(1.5, t.accent));
    }
    response.on_hover_text(name)
}

/// One color swatch; ringed when it is the tool's color. Its accessible name is `name`.
fn swatch(ui: &mut Ui, color: Color32, name: &str, current: bool, look: Look<'_>) -> Response {
    let t = look.tokens;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(CELL, CELL), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, current, name));
    let inner = rect.shrink(3.0);
    let round = CornerRadius::same(4);
    ui.painter().rect_filled(inner, round, color);
    ui.painter()
        .rect_stroke(inner, round, Stroke::new(1.0, t.border), StrokeKind::Inside);
    if current {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(6),
            Stroke::new(2.0, t.accent),
            StrokeKind::Inside,
        );
    } else if response.hovered() || response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            CornerRadius::same(5),
            Stroke::new(1.0, mix(t.border, t.accent, 0.6)),
            StrokeKind::Inside,
        );
    }
    response.on_hover_text(name)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_palette_is_four_by_four_and_distinct() {
        assert_eq!(PEN_COLORS.len(), COLUMNS * 4);
        let unique: BTreeSet<u32> = PEN_COLORS.iter().map(|(_, rgb)| *rgb).collect();
        assert_eq!(unique.len(), PEN_COLORS.len());
        let names: BTreeSet<&str> = PEN_COLORS.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), PEN_COLORS.len());
        assert!(PEN_COLORS.iter().all(|(_, rgb)| *rgb <= 0xFF_FF_FF));
    }

    #[test]
    fn tools_are_named_after_their_color() {
        let view = |highlighter, rgb: u32| ToolView {
            texture: InkTexture::Plain,
            highlighter,
            color: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255],
            width_pt: 1.0,
        };
        assert_eq!(tool_label(view(false, 0x000000)), "Black Pen");
        assert_eq!(tool_label(view(false, 0xE81123)), "Red Pen");
        assert_eq!(tool_label(view(true, 0xFFF176)), "Yellow Highlighter");
        assert_eq!(tool_label(view(true, 0x80DEEA)), "Turquoise Highlighter");
        assert_eq!(color_name(0x123456), "Blue");
        assert_eq!(color_name(0x808080), "Gray");
    }

    #[test]
    fn textured_pens_are_named_for_their_look_and_the_pencil_for_its_color() {
        let view = |texture: InkTexture| ToolView {
            highlighter: false,
            color: texture.swatch().0,
            width_pt: 1.0,
            texture,
        };
        assert_eq!(tool_label(view(InkTexture::Gold)), "Gold Pen");
        assert_eq!(tool_label(view(InkTexture::RoseGold)), "Rose Gold Pen");
        assert_eq!(tool_label(view(InkTexture::Galaxy)), "Galaxy Pen");
        assert_eq!(tool_label(view(InkTexture::Pencil)), "Black Pencil");
        let mut orange = view(InkTexture::Pencil);
        orange.color = [0xE3, 0x6C, 0x09, 255];
        assert_eq!(tool_label(orange), "Burnt Orange Pencil");
        // Every textured pen has a different name, so each is findable.
        let names: BTreeSet<String> = InkTexture::ALL
            .into_iter()
            .map(|t| tool_label(view(t)))
            .collect();
        assert_eq!(names.len(), InkTexture::ALL.len());
    }

    #[test]
    fn thickness_steps_stay_in_range() {
        assert_eq!(step_width(1.0, true), 1.25);
        assert_eq!(step_width(1.0, false), 0.75);
        assert_eq!(step_width(3.0, true), 3.5);
        assert_eq!(step_width(8.0, true), 9.0);
        assert_eq!(step_width(MIN_PEN_POINTS, false), MIN_PEN_POINTS);
        assert_eq!(step_width(MAX_PEN_POINTS, true), MAX_PEN_POINTS);
    }

    #[test]
    fn the_size_rows_are_in_the_range_the_commands_take() {
        for sizes in [PEN_SIZES, HIGHLIGHTER_SIZES] {
            assert!(sizes.windows(2).all(|w| w[0] < w[1]));
            assert!(sizes
                .iter()
                .all(|w| (MIN_PEN_POINTS..=MAX_PEN_POINTS).contains(w)));
        }
    }
}
