//! Shapes on the canvas (PR 3.1): painting them, dragging a new one out with the shape tool,
//! and selecting, moving, resizing, and rotating one.
//!
//! The engine owns the shapes. This module previews a drag itself (the shape under the pointer
//! is drawn from the drag state) and sends one command when the pointer is released, so a
//! whole drag is one undo step: `shape.insert` for a new shape, `shape.move`, `shape.resize`,
//! or `shape.rotate` for a selected one, and `shape.select` for a click. Hold Shift while
//! dragging for square and circle proportions, 45 degree lines, and 15 degree turns.

use egui::epaint::{Mesh, PathShape, Vertex, WHITE_UV};
use egui::{Color32, CursorIcon, Painter, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind};
use notecraft_canvas::shape::{
    constrained_corner, handles, local_fill_area, paths, resized, rotate_shape, rotation_for,
    to_page, triangulate, Handle, ShapePath,
};
use notecraft_core::{Aabb, InkColor, Shape, ShapeKind, Vec2};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::selection::ObjectRef;
use notecraft_engine::{DrawTool, Session};
use serde_json::json;

use super::select_ui::SnapContext;
use super::PageToScreen;
use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;

/// Side of a handle, in screen points.
const HANDLE: f32 = 9.0;
/// How far above the shape the rotate knob sits, in screen points.
const KNOB: f32 = 26.0;
/// How close to an outline a click must be to select the shape, in screen points.
const REACH: f32 = 5.0;
/// A drag shorter than this, in screen points, draws no shape.
const MIN_DRAG: f32 = 4.0;
/// A move shorter than this, in page units, is not a move.
const MIN_MOVE: f32 = 0.5;

/// A shape being dragged out with the shape tool.
#[derive(Clone, Copy, Debug)]
struct Drawing {
    kind: ShapeKind,
    start: Vec2,
    now: Vec2,
    shift: bool,
}

/// What a drag of a selected shape does.
#[derive(Clone, Copy, Debug)]
enum Action {
    /// The shape follows the pointer from where it was pressed.
    Move { start: Vec2, now: Vec2 },
    /// A handle follows the pointer. `start` is where the handle was.
    Handle {
        handle: Handle,
        start: Vec2,
        now: Vec2,
    },
}

/// A drag of a selected shape: the shape as it was and what the pointer did since.
#[derive(Clone, Debug)]
struct Edit {
    orig: Shape,
    action: Action,
    shift: bool,
}

impl Edit {
    /// The shape as the drag would leave it.
    fn preview(&self) -> Shape {
        match self.action {
            Action::Move { start, now } => self.orig.moved_by(now.x - start.x, now.y - start.y),
            Action::Handle {
                handle: Handle::Rotate,
                start,
                now,
            } => rotate_shape(&self.orig, rotation_for(&self.orig, start, now, self.shift)),
            Action::Handle { handle, now, .. } => resized(&self.orig, handle, now, self.shift),
        }
    }
}

/// Shape state kept between frames.
#[derive(Debug, Default)]
pub(crate) struct ShapeUi {
    drawing: Option<Drawing>,
    edit: Option<Edit>,
}

fn color32(color: InkColor) -> Color32 {
    let [r, g, b, a] = color.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// A number rounded to a tenth, for a command argument.
fn tenth(v: f32) -> Value {
    Value::from((f64::from(v) * 10.0).round() / 10.0)
}

fn command(id: notecraft_engine::cmd::CommandId, args: Value) -> Clicked {
    Clicked { command: id, args }
}

fn with_id(shape: &Shape, mut args: Map<String, Value>) -> Value {
    args.insert("id".to_owned(), Value::from(shape.id.clone()));
    Value::Object(args)
}

/// The commands that finish a drag of a selected shape: nothing when it did not change.
fn finish_edit(edit: &Edit) -> Option<Clicked> {
    let mut args = Map::new();
    match edit.action {
        Action::Move { start, now } => {
            let (dx, dy) = (now.x - start.x, now.y - start.y);
            if dx.abs().max(dy.abs()) < MIN_MOVE {
                return None;
            }
            args.insert("dx".to_owned(), tenth(dx));
            args.insert("dy".to_owned(), tenth(dy));
            Some(command(ids::SHAPE_MOVE, with_id(&edit.orig, args)))
        }
        Action::Handle {
            handle: Handle::Rotate,
            start,
            now,
        } => {
            let degrees = rotation_for(&edit.orig, start, now, edit.shift);
            if degrees.abs() < 0.05 {
                return None;
            }
            let hundredth = (f64::from(degrees) * 100.0).round() / 100.0;
            args.insert("degrees".to_owned(), Value::from(hundredth));
            Some(command(ids::SHAPE_ROTATE, with_id(&edit.orig, args)))
        }
        Action::Handle { .. } => {
            let next = edit.preview();
            if next == edit.orig {
                return None;
            }
            for (name, v) in [("x", next.x), ("y", next.y), ("w", next.w), ("h", next.h)] {
                args.insert(name.to_owned(), tenth(v));
            }
            args.insert("rot".to_owned(), tenth(next.rot));
            Some(command(ids::SHAPE_RESIZE, with_id(&edit.orig, args)))
        }
    }
}

fn select_command(id: Option<&str>) -> Clicked {
    let value = match id {
        Some(id) => json!({ "id": id }),
        None => Value::Null,
    };
    command(ids::SHAPE_SELECT, value)
}

/// The label a screen reader hears for a handle.
fn handle_label(handle: Handle) -> &'static str {
    match handle {
        Handle::Rotate => "Rotate shape",
        Handle::Endpoint(0) => "Move the start of the line",
        Handle::Endpoint(_) => "Move the end of the line",
        Handle::Resize { sx, sy } => match (sx, sy) {
            (-1, -1) => "Resize shape from the top left",
            (1, -1) => "Resize shape from the top right",
            (1, 1) => "Resize shape from the bottom right",
            (-1, 1) => "Resize shape from the bottom left",
            (0, -1) => "Resize shape from the top",
            (1, 0) => "Resize shape from the right",
            (0, 1) => "Resize shape from the bottom",
            _ => "Resize shape from the left",
        },
    }
}

fn handle_cursor(handle: Handle) -> CursorIcon {
    match handle {
        Handle::Rotate => CursorIcon::Alias,
        Handle::Endpoint(_) => CursorIcon::Crosshair,
        Handle::Resize { sx, sy } => match (sx, sy) {
            (0, _) => CursorIcon::ResizeVertical,
            (_, 0) => CursorIcon::ResizeHorizontal,
            _ if sx * sy > 0 => CursorIcon::ResizeNwSe,
            _ => CursorIcon::ResizeNeSw,
        },
    }
}

/// Read this frame's pointer input for shapes and push the commands it asks for. Returns true
/// when the shape layer took the pointer, so the page text must not treat it as a click or a
/// drag of its own.
pub(super) fn interact(
    ui: &egui::Ui,
    response: &egui::Response,
    map: PageToScreen,
    session: &Session,
    state: &mut ShapeUi,
    snap: &SnapContext<'_>,
    clicked: &mut Vec<Clicked>,
) -> bool {
    let tool = session.ink().tool();
    let editable = session
        .selection()
        .page
        .as_deref()
        .is_some_and(|page| session.page_is_editable(page));
    let shift = ui.input(|input| input.modifiers.shift);
    if !editable || !matches!(tool, DrawTool::Type | DrawTool::Shape) {
        state.drawing = None;
        state.edit = None;
        return false;
    }
    let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if tool == DrawTool::Shape {
        state.edit = None;
        draw_with_tool(ui, response, map, session, state, shift, escape, clicked);
        return true;
    }
    state.drawing = None;
    if escape && state.edit.is_none() && session.selected_shape().is_some() {
        clicked.push(select_command(None));
    }
    let layer = session.current_shapes();
    let selected = session.selected_shape().cloned();

    // Handles of the selected shape first: they sit on top of the page.
    let mut took = state.edit.is_some();
    if let Some(shape) = &selected {
        took |= handle_widgets(ui, map, shape, state, shift, clicked);
    } else {
        state.edit = None;
    }

    // The body of a shape: a click selects it and a drag moves it.
    if state.edit.is_none() {
        let reach = REACH / map.zoom.max(0.01);
        // A shape in a selection of several objects moves with the selection (select_ui).
        let picked = session.selected_objects();
        let hit_at = |screen: Pos2| {
            layer
                .and_then(|l| l.topmost_at(map.page(screen), reach))
                .filter(|shape| !picked.contains(&ObjectRef::Shape(shape.id.clone())))
                .cloned()
        };
        if response.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|input| input.pointer.press_origin());
            if let Some(hit) = origin.and_then(hit_at) {
                if selected.as_ref().map(|s| &s.id) != Some(&hit.id) {
                    clicked.push(select_command(Some(&hit.id)));
                }
                let start = origin.map_or(Vec2::ZERO, |o| map.page(o));
                state.edit = Some(Edit {
                    orig: hit,
                    action: Action::Move { start, now: start },
                    shift,
                });
                took = true;
            }
        } else if response.clicked_by(PointerButton::Primary) {
            let at = response.interact_pointer_pos();
            match at.and_then(hit_at) {
                Some(hit) => {
                    if selected.as_ref().map(|s| &s.id) != Some(&hit.id) {
                        clicked.push(select_command(Some(&hit.id)));
                    }
                    took = true;
                }
                None if selected.is_some() => clicked.push(select_command(None)),
                None => {}
            }
        }
    }
    if let Some(edit) = state.edit.as_mut() {
        if let Action::Move { start, now } = &mut edit.action {
            if response.dragged_by(PointerButton::Primary) {
                if let Some(at) = response.interact_pointer_pos() {
                    // The shape lines up with the rule lines and nearby objects (Alt turns
                    // that off).
                    let raw = map.page(at) - *start;
                    let this = [ObjectRef::Shape(edit.orig.id.clone())];
                    let own = notecraft_canvas::shape::bounds(&edit.orig);
                    *now = *start + snap.snap(ui.ctx(), own, raw, &this);
                }
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                ui.ctx().request_repaint();
            }
            edit.shift = shift;
            if response.drag_stopped_by(PointerButton::Primary) {
                clicked.extend(finish_edit(edit));
                state.edit = None;
            }
        }
    }
    // Delete removes the selected shape.
    let delete = ui.input(|input| {
        input.key_pressed(egui::Key::Delete) || input.key_pressed(egui::Key::Backspace)
    });
    if delete && state.edit.is_none() && selected.is_some() && !ui.ctx().text_edit_focused() {
        clicked.push(command(ids::SHAPE_DELETE, Value::Null));
    }
    took
}

/// Drag out a new shape with the shape tool, and send it when the pointer is released.
#[allow(clippy::too_many_arguments)]
fn draw_with_tool(
    ui: &egui::Ui,
    response: &egui::Response,
    map: PageToScreen,
    session: &Session,
    state: &mut ShapeUi,
    shift: bool,
    escape: bool,
    clicked: &mut Vec<Clicked>,
) {
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    }
    if escape {
        state.drawing = None;
        clicked.push(command(ids::DRAW_TYPE, Value::Null));
        return;
    }
    if response.drag_started_by(PointerButton::Primary) {
        if let Some(origin) = ui.input(|input| input.pointer.press_origin()) {
            let start = map.page(origin);
            state.drawing = Some(Drawing {
                kind: session.ink().shape_kind(),
                start,
                now: start,
                shift,
            });
        }
    }
    let Some(drawing) = state.drawing.as_mut() else {
        return;
    };
    if response.dragged_by(PointerButton::Primary) {
        if let Some(at) = response.interact_pointer_pos() {
            drawing.now = map.page(at);
        }
        ui.ctx().request_repaint();
    }
    drawing.shift = shift;
    if !response.drag_stopped_by(PointerButton::Primary) {
        return;
    }
    let Some(drawing) = state.drawing.take() else {
        return;
    };
    let end = if drawing.shift {
        constrained_corner(drawing.kind, drawing.start, drawing.now)
    } else {
        drawing.now
    };
    if (end - drawing.start).length() * map.zoom < MIN_DRAG {
        return;
    }
    let (style_stroke, style_width, _) = session.new_shape_style();
    let shape = Shape::from_corners(
        "new",
        drawing.kind,
        drawing.start,
        end,
        style_stroke,
        style_width,
    );
    let next_id = session
        .current_shapes()
        .map_or_else(|| "sh1".to_owned(), |layer| layer.next_id());
    let mut args = Map::new();
    args.insert("kind".to_owned(), Value::from(drawing.kind.id()));
    for (name, v) in [
        ("x", shape.x),
        ("y", shape.y),
        ("w", shape.w),
        ("h", shape.h),
    ] {
        args.insert(name.to_owned(), tenth(v));
    }
    clicked.push(command(ids::SHAPE_INSERT, Value::Object(args)));
    // After one shape the tool goes back to selecting, with the new shape selected.
    clicked.push(command(ids::DRAW_TYPE, Value::Null));
    clicked.push(select_command(Some(&next_id)));
}

/// The handle widgets of the selected shape (or of its preview while it is dragged). Returns
/// true when a handle is being dragged.
fn handle_widgets(
    ui: &egui::Ui,
    map: PageToScreen,
    selected: &Shape,
    state: &mut ShapeUi,
    shift: bool,
    clicked: &mut Vec<Clicked>,
) -> bool {
    // The geometry the handles follow: the preview while a drag is on.
    let shape = state
        .edit
        .as_ref()
        .filter(|edit| edit.orig.id == selected.id)
        .map_or_else(|| selected.clone(), Edit::preview);
    let knob = KNOB / map.zoom.max(0.01);
    let mut dragging = false;
    for (index, (handle, at)) in handles(&shape, knob).into_iter().enumerate() {
        let center = map.pos(at);
        let rect = Rect::from_center_size(center, egui::vec2(HANDLE + 6.0, HANDLE + 6.0));
        let id = ui.id().with(("shape_handle", index));
        let response = ui.interact(rect, id, Sense::drag());
        let label = handle_label(handle);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, label));
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(handle_cursor(handle));
        }
        if response.drag_started_by(PointerButton::Primary) {
            state.edit = Some(Edit {
                orig: selected.clone(),
                action: Action::Handle {
                    handle,
                    start: at,
                    now: at,
                },
                shift,
            });
        }
        if response.dragged_by(PointerButton::Primary) {
            dragging = true;
            if let (Some(edit), Some(pos)) = (state.edit.as_mut(), response.interact_pointer_pos())
            {
                if let Action::Handle { now, .. } = &mut edit.action {
                    *now = map.page(pos);
                }
                edit.shift = shift;
            }
            ui.ctx().request_repaint();
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            dragging = true;
            if let Some(edit) = state.edit.take() {
                clicked.extend(finish_edit(&edit));
            }
        }
    }
    dragging || state.edit.is_some()
}

/// Paint one shape. Fills go under the outline; arrow heads are filled with the outline color.
pub(crate) fn paint_shape(painter: &Painter, map: PageToScreen, shape: &Shape) {
    let line = Stroke::new((shape.width * map.zoom).max(0.75), color32(shape.stroke));
    let on_screen = |points: &[notecraft_core::Vec2]| -> Vec<Pos2> {
        points.iter().map(|p| map.pos(*p)).collect()
    };
    if let Some(fill) = shape.fill {
        if let Some(area) = local_fill_area(shape) {
            let fill = color32(fill);
            let pts: Vec<Pos2> = area.iter().map(|p| map.pos(to_page(shape, *p))).collect();
            let mut mesh = Mesh {
                vertices: pts
                    .iter()
                    .map(|&pos| Vertex {
                        pos,
                        uv: WHITE_UV,
                        color: fill,
                    })
                    .collect(),
                ..Mesh::default()
            };
            for [a, b, c] in triangulate(&area) {
                mesh.add_triangle(a, b, c);
            }
            if !mesh.is_empty() {
                painter.add(egui::Shape::mesh(mesh));
            }
        }
    }
    for ShapePath {
        points,
        closed,
        head,
    } in paths(shape)
    {
        let pts = on_screen(&points);
        if head {
            painter.add(PathShape::convex_polygon(pts, line.color, line));
        } else if closed {
            painter.add(PathShape::closed_line(pts, line));
        } else {
            painter.add(PathShape::line(pts, line));
        }
    }
}

/// Paint the page's shapes that touch `visible`, the shape being drawn, and the selected
/// shape's frame and handles.
pub(super) fn paint(
    ui: &egui::Ui,
    map: PageToScreen,
    visible: Aabb,
    session: &Session,
    state: &ShapeUi,
    tokens: &ThemeTokens,
) {
    paint_shapes(ui, map, visible, session, state, None);
    paint_overlay(ui, map, session, state, tokens);
}

/// Paint the page's shapes that touch `visible`: all of them, or only the ones with the ids in
/// `only` (one run of the page's paint order, docs/markdown.md section 3.4).
pub(super) fn paint_shapes(
    ui: &egui::Ui,
    map: PageToScreen,
    visible: Aabb,
    session: &Session,
    state: &ShapeUi,
    only: Option<&std::collections::HashSet<String>>,
) {
    let painter = ui.painter();
    let editing = state
        .edit
        .as_ref()
        .map(|edit| (edit.orig.id.clone(), edit.preview()));
    if let Some(layer) = session.current_shapes() {
        for shape in layer.shapes_in(visible) {
            if only.is_some_and(|set| !set.contains(&shape.id)) {
                continue;
            }
            match &editing {
                Some((id, preview)) if *id == shape.id => paint_shape(painter, map, preview),
                _ => paint_shape(painter, map, shape),
            }
        }
    }
}

/// The shape being drawn, and the frame and handles of the selected shape. Over the rest.
pub(super) fn paint_overlay(
    ui: &egui::Ui,
    map: PageToScreen,
    session: &Session,
    state: &ShapeUi,
    tokens: &ThemeTokens,
) {
    let painter = ui.painter();
    let editing = state
        .edit
        .as_ref()
        .map(|edit| (edit.orig.id.clone(), edit.preview()));
    if let Some(drawing) = state.drawing {
        let end = if drawing.shift {
            constrained_corner(drawing.kind, drawing.start, drawing.now)
        } else {
            drawing.now
        };
        let (stroke, width, fill) = session.new_shape_style();
        let mut preview =
            Shape::from_corners("new", drawing.kind, drawing.start, end, stroke, width);
        preview.fill = fill.filter(|_| drawing.kind.is_closed());
        paint_shape(painter, map, &preview);
    }
    if session.ink().tool() != DrawTool::Type {
        return;
    }
    let Some(selected) = session.selected_shape() else {
        return;
    };
    let shown = editing
        .as_ref()
        .filter(|(id, _)| *id == selected.id)
        .map_or_else(|| selected.clone(), |(_, preview)| preview.clone());
    paint_selection(painter, map, &shown, tokens);
}

/// The frame around a selected shape and its handles.
fn paint_selection(painter: &Painter, map: PageToScreen, shape: &Shape, tokens: &ThemeTokens) {
    let accent = Stroke::new(1.5, tokens.accent);
    if !shape.kind.is_line() {
        let (hw, hh) = (shape.w / 2.0, shape.h / 2.0);
        let corners: Vec<Pos2> = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
            .iter()
            .map(|&(x, y)| map.pos(to_page(shape, Vec2::new(x, y))))
            .collect();
        painter.add(PathShape::closed_line(
            corners,
            Stroke::new(1.0, tokens.accent),
        ));
    }
    let hs = handles(shape, KNOB / map.zoom.max(0.01));
    // A stem from the shape to the rotate knob.
    if let Some((_, knob)) = hs.iter().find(|(h, _)| *h == Handle::Rotate) {
        let base = if shape.kind.is_line() {
            shape.center()
        } else {
            to_page(shape, Vec2::new(0.0, -shape.h / 2.0))
        };
        painter.line_segment([map.pos(base), map.pos(*knob)], accent);
    }
    for (handle, at) in hs {
        let center = map.pos(at);
        if handle == Handle::Rotate {
            painter.circle_filled(center, HANDLE / 2.0 + 1.0, tokens.accent);
            painter.circle_stroke(center, HANDLE / 2.0 + 1.0, Stroke::new(1.0, Color32::WHITE));
        } else {
            let rect = Rect::from_center_size(center, egui::vec2(HANDLE, HANDLE));
            painter.rect_filled(rect, 1.5, tokens.accent);
            painter.rect_stroke(
                rect,
                1.5,
                Stroke::new(1.0, Color32::WHITE),
                StrokeKind::Inside,
            );
        }
    }
}
