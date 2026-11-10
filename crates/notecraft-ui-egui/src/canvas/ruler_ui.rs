//! The ruler overlay (PR 3.1): a straight edge laid on the page. Drag it to move it, turn it
//! with the mouse wheel while the pointer is over it (a touch screen's two-finger twist turns
//! it too, when the input layer reports one), and start a pen stroke near one of its long
//! edges to lay the stroke along the edge (the engine does that in `ink.add_stroke`, and the
//! stroke being drawn is previewed straight here). The ruler is a view aid: it is not saved.
//!
//! Every change is a `draw.ruler` command, so the ribbon, the tests, and this overlay share
//! one path.

use egui::epaint::PathShape;
use egui::{Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Stroke};
use notecraft_canvas::ruler::{Ruler, CM, THICKNESS, WHEEL_DEGREES};
use notecraft_core::{Aabb, InkPoint, Vec2};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::Session;

use super::PageToScreen;
use crate::ribbon::Clicked;
use crate::themes::{mix, ThemeTokens};

/// How near a ruler edge, in screen points, a pen stroke must start to follow the edge.
pub(crate) const SNAP_PX: f32 = 14.0;
/// Wheel scroll (egui points) that make one notch.
const NOTCH: f32 = 50.0;

/// Ruler state kept between frames.
#[derive(Debug, Default)]
pub(crate) struct RulerUi {
    /// Dragging the ruler: where its center is from the pointer, in page units.
    drag: Option<Vec2>,
    /// The ruler was already brought into view since it was last shown.
    placed: bool,
}

fn command(args: &[(&str, f64)]) -> Clicked {
    let mut map = Map::new();
    for (name, value) in args {
        map.insert((*name).to_owned(), Value::from(*value));
    }
    Clicked {
        command: ids::DRAW_RULER,
        args: Value::Object(map),
    }
}

fn tenth(v: f32) -> f64 {
    (f64::from(v) * 10.0).round() / 10.0
}

/// Whether a press at the screen position lands on the body of the shown ruler.
pub(super) fn body_contains(session: &Session, map: PageToScreen, screen: Pos2) -> bool {
    let (ruler, visible) = session.ink().ruler();
    visible && ruler.contains(map.page(screen))
}

/// `points` laid along the ruler edge when the stroke starts near one, else as they are. Used
/// to draw the stroke in progress the way it will be saved.
pub(super) fn snapped_preview(
    session: &Session,
    map: PageToScreen,
    points: Vec<InkPoint>,
) -> Vec<InkPoint> {
    let (ruler, visible) = session.ink().ruler();
    if !visible {
        return points;
    }
    ruler
        .snap_stroke(&points, SNAP_PX / map.zoom.max(0.01))
        .unwrap_or(points)
}

/// Read this frame's input for the ruler and push the `draw.ruler` commands it asks for.
/// Returns true when the ruler took the pointer.
pub(super) fn interact(
    ui: &egui::Ui,
    response: &egui::Response,
    map: PageToScreen,
    session: &Session,
    state: &mut RulerUi,
    view: Aabb,
    twist: Option<(Pos2, f32)>,
    clicked: &mut Vec<Clicked>,
) -> bool {
    let (ruler, visible) = session.ink().ruler();
    if !visible {
        *state = RulerUi::default();
        return false;
    }
    // A ruler that was left far away from the page shown comes to the middle of the view.
    if !state.placed {
        state.placed = true;
        if !view.contains(ruler.center) {
            let middle = (view.min + view.max) / 2.0;
            clicked.push(command(&[("x", tenth(middle.x)), ("y", tenth(middle.y))]));
        }
    }
    let hover = ui.input(|input| input.pointer.hover_pos());
    let over = hover.is_some_and(|at| ruler.contains(map.page(at)));
    // The wheel turns the ruler while the pointer is over it, and keeps the page still.
    let scroll = ui.input(|input| input.smooth_scroll_delta.y);
    // A trackpad twist (egui's `Event::Rotate`) turns it while the pointer is over it. Two
    // fingers on a touch screen are the touch recognizer's: egui's own multi-touch rotation is
    // left out, or the ruler would turn twice.
    let trackpad = ui.input(|input| {
        if input.multi_touch().is_some() {
            0.0
        } else {
            input.rotation_delta()
        }
    });
    let mut turn = 0.0;
    if over && scroll != 0.0 {
        turn += -scroll / NOTCH * WHEEL_DEGREES;
        ui.input_mut(|input| input.smooth_scroll_delta = egui::Vec2::ZERO);
    }
    if over && trackpad != 0.0 {
        turn += trackpad.to_degrees();
    }
    // Two fingers twisting on the ruler turn it (the touch recognizer decides what is a twist).
    if let Some((at, radians)) = twist {
        if ruler.contains(map.page(at)) && radians.is_finite() {
            turn += radians.to_degrees();
        }
    }
    if turn != 0.0 && turn.is_finite() {
        let angle = (ruler.angle + turn).rem_euclid(360.0);
        clicked.push(command(&[(
            "angle",
            (f64::from(angle) * 100.0).round() / 100.0,
        )]));
        ui.ctx().request_repaint();
    }
    // Dragging the body moves it.
    if response.drag_started_by(PointerButton::Primary) {
        let origin = ui
            .input(|input| input.pointer.press_origin())
            .map(|at| map.page(at));
        if let Some(origin) = origin.filter(|at| ruler.contains(*at)) {
            state.drag = Some(ruler.center - origin);
        }
    }
    let mut took = over;
    if let Some(offset) = state.drag {
        took = true;
        if response.dragged_by(PointerButton::Primary) {
            if let Some(at) = response.interact_pointer_pos() {
                let center = map.page(at) + offset;
                clicked.push(command(&[("x", tenth(center.x)), ("y", tenth(center.y))]));
            }
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            ui.ctx().request_repaint();
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            state.drag = None;
        }
    } else if over {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    took
}

/// The ruler's text: its angle.
fn angle_label(ruler: &Ruler) -> String {
    format!("{:.0}\u{b0}", ruler.angle)
}

/// Paint the ruler: a translucent body, ticks along its first long edge (a long one at every
/// centimeter with its number, a short one at every half and every millimeter that fits), and
/// the angle when it is turned.
pub(super) fn paint(ui: &egui::Ui, map: PageToScreen, session: &Session, tokens: &ThemeTokens) {
    let (ruler, visible) = session.ink().ruler();
    if !visible {
        return;
    }
    let painter = ui.painter();
    let corners: Vec<Pos2> = ruler.corners().iter().map(|c| map.pos(*c)).collect();
    let body = mix(tokens.canvas_bg, tokens.accent, 0.22);
    let body = Color32::from_rgba_unmultiplied(body.r(), body.g(), body.b(), 190);
    painter.add(PathShape::convex_polygon(
        corners,
        body,
        Stroke::new(1.0, tokens.accent),
    ));
    let [(start, _), _] = ruler.edges();
    let dir = ruler.direction();
    let normal = ruler.normal();
    let ink = tokens.text;
    let zoom = map.zoom;
    let mm = CM / 10.0;
    let cms = (ruler.length / CM).floor() as usize;
    let font = FontId::proportional((10.0 * zoom.sqrt()).clamp(8.0, 14.0));
    let numbered_every = if CM * zoom >= 22.0 { 1 } else { 5 };
    let show_mm = mm * zoom >= 4.0;
    let steps = if show_mm { cms * 10 } else { cms * 2 };
    for i in 0..=steps.min(6000) {
        let (along, long, half) = if show_mm {
            (i as f32 * mm, i % 10 == 0, i % 5 == 0)
        } else {
            (i as f32 * CM / 2.0, i % 2 == 0, true)
        };
        let len = if long {
            14.0
        } else if half {
            9.0
        } else {
            5.0
        };
        let from = start + dir * along;
        let to = from + normal * len;
        painter.line_segment([map.pos(from), map.pos(to)], Stroke::new(1.0, ink));
        let cm = if show_mm { i / 10 } else { i / 2 };
        if long && cm > 0 && cm % numbered_every == 0 {
            let at = from + normal * (len + 9.0);
            painter.text(
                map.pos(at),
                Align2::CENTER_CENTER,
                cm.to_string(),
                font.clone(),
                ink,
            );
        }
    }
    if ruler.angle != 0.0 {
        let middle = ruler.center + normal * (THICKNESS / 4.0);
        painter.text(
            map.pos(middle),
            Align2::CENTER_CENTER,
            angle_label(&ruler),
            FontId::proportional(13.0),
            tokens.accent,
        );
    }
}
