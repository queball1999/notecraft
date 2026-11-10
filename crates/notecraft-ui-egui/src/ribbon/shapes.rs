//! The Shapes gallery under Draw > Shapes (PR 3.1): one cell for each of the 16 presets, each
//! drawn with the same outline code the canvas uses, so the cell shows what dragging draws.
//! Picking a cell runs `draw.shape { kind }`, which picks up the shape tool.

use crate::i18n::tr;
use egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, WidgetType,
};
use notecraft_canvas::shape::paths;
use notecraft_core::{InkColor, Shape, ShapeKind};
use notecraft_engine::cmd::ids;

use super::spec::{ArgValue, Item, ShapesMenu};
use super::{Clicked, Look};
use crate::themes::mix;

/// Size of a cell, in points.
const CELL: egui::Vec2 = egui::vec2(48.0, 40.0);
/// Cells in a row.
const COLUMNS: usize = 4;
/// Space between cells.
const GAP: f32 = 4.0;

/// The preset an item names with its `kind` argument.
fn item_kind(item: &Item) -> Option<ShapeKind> {
    item.args
        .iter()
        .find(|arg| arg.name == "kind")
        .and_then(|arg| match arg.value {
            ArgValue::Str(text) => ShapeKind::parse(text),
            _ => None,
        })
}

/// Paint a thumbnail of `kind` filling `rect`: the outline in `color`, nothing inside. A line
/// is drawn rising to the right so it reads as a line, not a rule.
pub(crate) fn paint_thumbnail(painter: &Painter, rect: Rect, kind: ShapeKind, color: Color32) {
    let (w, h) = (rect.width(), rect.height());
    if !(w.is_finite() && h.is_finite()) || w < 2.0 || h < 2.0 {
        return;
    }
    let shape = if kind.is_line() {
        Shape {
            x: rect.min.x,
            y: rect.max.y,
            w,
            h: -h,
            ..thumbnail_base(kind)
        }
    } else {
        Shape {
            x: rect.min.x,
            y: rect.min.y,
            w,
            h,
            ..thumbnail_base(kind)
        }
    };
    let stroke = Stroke::new(1.5, color);
    for path in paths(&shape) {
        let points: Vec<Pos2> = path.points.iter().map(|p| egui::pos2(p.x, p.y)).collect();
        if path.head {
            painter.add(egui::Shape::convex_polygon(points, color, stroke));
        } else if path.closed {
            painter.add(egui::Shape::closed_line(points, stroke));
        } else {
            painter.add(egui::Shape::line(points, stroke));
        }
    }
}

fn thumbnail_base(kind: ShapeKind) -> Shape {
    Shape {
        id: String::new(),
        kind,
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
        rot: 0.0,
        stroke: InkColor::BLACK,
        width: 1.5,
        fill: None,
    }
}

/// One cell. Screen readers hear a radio button named like the preset.
fn cell(ui: &mut Ui, label: &str, kind: ShapeKind, selected: bool, look: Look<'_>) -> Response {
    let t = look.tokens;
    let (rect, response) = ui.allocate_exact_size(CELL, Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, label));
    let painter = ui.painter_at(rect.expand(2.0));
    let outline = if selected {
        Stroke::new(2.0, t.accent)
    } else if response.hovered() || response.has_focus() {
        Stroke::new(2.0, mix(t.border, t.accent, 0.6))
    } else {
        Stroke::new(1.0, t.border)
    };
    if response.hovered() {
        painter.rect_filled(
            rect,
            CornerRadius::same(2),
            mix(t.ribbon_bg, t.accent, 0.12),
        );
    }
    painter.rect_stroke(rect, CornerRadius::same(2), outline, StrokeKind::Inside);
    paint_thumbnail(
        &painter,
        rect.shrink2(egui::vec2(10.0, 9.0)),
        kind,
        t.ribbon_text,
    );
    response.on_hover_text(label)
}

/// The gallery: the items as a grid of cells, in order. The items stay the source of truth: a
/// cell runs its item's command with its arguments, and picking one closes the menu.
pub(super) fn gallery(ui: &mut Ui, menu: &ShapesMenu, look: Look<'_>, out: &mut Vec<Clicked>) {
    ui.set_min_width(COLUMNS as f32 * (CELL.x + GAP));
    super::menus::heading(ui, &tr("ribbon-shapes-heading"));
    let cells: Vec<(&Item, ShapeKind)> = menu
        .kinds
        .iter()
        .filter_map(|item| item_kind(item).map(|kind| (item, kind)))
        .collect();
    for chunk in cells.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
            for (item, kind) in chunk {
                let selected = look.shape == Some(kind.id());
                if cell(ui, &item.text(), *kind, selected, look).clicked() {
                    out.push(Clicked::new(item.command, item.args));
                    ui.close();
                }
            }
        });
    }
    ui.separator();
    // These change the selected shape; with none selected they set what the next shapes get.
    ui.menu_button(tr("ribbon-shapes-fill"), |ui| {
        super::menus::colors(ui, ids::SHAPE_SET_STYLE, &menu.fill, look, out);
    });
    ui.menu_button(tr("ribbon-shapes-outline"), |ui| {
        super::menus::colors(ui, ids::SHAPE_SET_STYLE, &menu.outline, look, out);
    });
    ui.menu_button(tr("ribbon-shapes-weight"), |ui| {
        super::menus::items(ui, menu.weights, look, out);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_has_a_cell_in_the_gallery_spec() {
        let spec_items = super::super::spec::shape_gallery_items();
        let kinds: Vec<ShapeKind> = spec_items.iter().filter_map(item_kind).collect();
        assert_eq!(kinds, ShapeKind::ALL);
        for (item, kind) in spec_items.iter().zip(ShapeKind::ALL) {
            assert_eq!(item.text(), kind.name());
        }
    }
}
