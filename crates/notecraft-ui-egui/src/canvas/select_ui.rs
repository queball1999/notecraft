//! Selecting and arranging objects on the canvas (PR 3.3): the Lasso Select tool, the
//! rubber-band rectangle of Select Objects or Type, the selection box that moves its objects
//! together, snapping while objects are dragged (to the rule lines and to nearby objects, with
//! guide lines), and the Insert Space tool.
//!
//! The engine owns the selection and every change. This module reads the pointer, previews a
//! drag, and sends one command when it ends, so each action is one undo step:
//! `select.region` for a lasso or rectangle, `select.set` for a click on ink, `select.move`,
//! `select.delete`, `select.clear`, and `space.insert`. Pictures, files, and note containers are
//! measured by the page layout, so their boxes travel with the commands.

use egui::{Color32, CursorIcon, Painter, PointerButton, Pos2, Rect, Stroke};
use notecraft_canvas::snap::{snap_move, Axis, Grid, Guide, Snapped, SNAP_REACH_POINTS};
use notecraft_core::{Aabb, Vec2};
use notecraft_engine::cmd::{ids, Map, Value};
use notecraft_engine::selection::{LayoutBox, ObjectRef};
use notecraft_engine::{DrawTool, Session};
use notecraft_markdown::ContainerRun;
use serde_json::json;

use super::flow::Flow;
use super::PageToScreen;
use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;

/// A drag shorter than this, in screen points, is a click.
const MIN_DRAG: f32 = 4.0;
/// A move shorter than this, in page units, is not a move.
const MIN_MOVE: f32 = 0.5;
/// How near a click must be to ink to select it, in screen points.
const INK_REACH: f32 = 5.0;
/// Most points a lasso loop keeps while it is drawn.
const MAX_LOOP: usize = 4096;
/// Spacing of the points of a loop, in screen points.
const LOOP_STEP: f32 = 2.0;
/// Most selected objects that get their own outline.
const MAX_OUTLINES: usize = 300;

/// A drag of the selection.
#[derive(Clone, Debug)]
struct MoveDrag {
    /// The box around the selection when the drag started.
    bounds: Aabb,
    /// Where the pointer went down, in page units.
    start: Vec2,
    /// The displacement after snapping.
    delta: Vec2,
}

/// An Insert Space drag.
#[derive(Clone, Copy, Debug)]
struct SpaceDrag {
    start: Vec2,
    now: Vec2,
}

impl SpaceDrag {
    /// The axis and the signed distance: a mostly vertical drag pushes content down, a mostly
    /// horizontal one pushes it right.
    fn plan(self) -> (Axis, f32, f32) {
        let (dx, dy) = (self.now.x - self.start.x, self.now.y - self.start.y);
        if dy.abs() >= dx.abs() {
            (Axis::Y, self.start.y, dy)
        } else {
            (Axis::X, self.start.x, dx)
        }
    }
}

/// Selection state kept between frames.
#[derive(Debug, Default)]
pub(crate) struct SelectUi {
    /// The loop being drawn with the lasso, in page units.
    lasso: Option<Vec<Vec2>>,
    /// The rectangle being dragged out, from where it started to where the pointer is.
    rubber: Option<(Vec2, Vec2)>,
    /// The selection being dragged.
    moving: Option<MoveDrag>,
    /// The Insert Space drag.
    space: Option<SpaceDrag>,
}

fn guide_id() -> egui::Id {
    egui::Id::new("notecraft.canvas.snap_guides")
}

/// Remember the alignment guides to draw this pass.
pub(super) fn set_guides(ctx: &egui::Context, guides: Vec<Guide>) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(guide_id(), (pass, guides)));
}

/// What dragged objects snap to: the page's rule lines (View > Snap to Grid), and the edges
/// and centers of the other objects (View > Alignment Guides). Alt, or Command on macOS,
/// held during the drag turns snapping off.
pub(super) struct SnapContext<'a> {
    session: &'a Session,
    flow: Option<&'a Flow>,
    runs: &'a [ContainerRun],
    zoom: f32,
    off: bool,
}

impl<'a> SnapContext<'a> {
    pub(super) fn new(
        ui: &egui::Ui,
        session: &'a Session,
        flow: Option<&'a Flow>,
        runs: &'a [ContainerRun],
        zoom: f32,
    ) -> Self {
        let off = ui.input(|input| {
            input.modifiers.alt || (cfg!(target_os = "macos") && input.modifiers.command)
        });
        Self {
            session,
            flow,
            runs,
            zoom,
            off,
        }
    }

    /// Snap a drag of the box `start` by `delta`, ignoring the objects in `exclude`. Shows the
    /// guides when the snap lines something up.
    pub(super) fn snap(
        &self,
        ctx: &egui::Context,
        start: Aabb,
        delta: Vec2,
        exclude: &[ObjectRef],
    ) -> Vec2 {
        let view = self.session.view();
        if self.off || !(view.snap_to_grid || view.alignment_guides) {
            return delta;
        }
        let grid = view
            .snap_to_grid
            .then(|| Grid::of(self.session.page_style().rule_lines))
            .flatten();
        let others = if view.alignment_guides {
            self.others(exclude)
        } else {
            Vec::new()
        };
        let reach = SNAP_REACH_POINTS / self.zoom.max(0.01);
        let Snapped { delta, guides } = snap_move(start, delta, &others, grid, reach);
        set_guides(ctx, guides);
        delta
    }

    /// The boxes of the objects a drag may line up with: shapes, pictures, files, and
    /// containers (ink is left out; there is too much of it, and it has no clean edges).
    fn others(&self, exclude: &[ObjectRef]) -> Vec<Aabb> {
        let mut out = Vec::new();
        if let Some(shapes) = self.session.current_shapes() {
            for shape in shapes.shapes() {
                if !exclude.contains(&ObjectRef::Shape(shape.id.clone())) {
                    out.push(notecraft_canvas::shape::bounds(shape));
                }
            }
        }
        if let Some(flow) = self.flow {
            for b in layout_boxes(flow, self.runs) {
                if !exclude.contains(&b.object) {
                    out.push(b.rect);
                }
            }
        }
        out
    }
}

fn aabb(rect: Rect) -> Aabb {
    Aabb::new(
        Vec2::new(rect.min.x, rect.min.y),
        Vec2::new(rect.max.x, rect.max.y),
    )
}

fn screen_rect(map: PageToScreen, b: Aabb) -> Rect {
    Rect::from_min_max(map.pos(b.min), map.pos(b.max))
}

/// The pictures, files, and containers of the layout, in page units.
pub(super) fn layout_boxes(flow: &Flow, runs: &[ContainerRun]) -> Vec<LayoutBox> {
    let mut out = Vec::new();
    for cb in &flow.containers {
        if cb.rect.height() <= 0.0 {
            continue;
        }
        if let Some(run) = runs.get(cb.run) {
            out.push(LayoutBox {
                object: ObjectRef::Container(run.id.clone()),
                rect: aabb(cb.rect),
            });
        }
    }
    for hit in &flow.picture_hits {
        out.push(LayoutBox {
            object: ObjectRef::Picture {
                src: hit.link.clone(),
                nth: hit.nth,
            },
            rect: aabb(hit.rect),
        });
    }
    for hit in &flow.files {
        out.push(LayoutBox {
            object: ObjectRef::File {
                src: hit.link.clone(),
                nth: hit.nth,
            },
            rect: aabb(hit.rect),
        });
    }
    out
}

fn tenth(v: f32) -> f64 {
    (f64::from(v) * 10.0).round() / 10.0
}

/// The `boxes` argument for the commands.
fn boxes_json(boxes: &[LayoutBox]) -> Value {
    let items: Vec<Value> = boxes
        .iter()
        .map(|b| {
            let mut item = json!({
                "kind": b.object.kind_word(),
                "x": tenth(b.rect.min.x),
                "y": tenth(b.rect.min.y),
                "w": tenth(b.rect.max.x - b.rect.min.x),
                "h": tenth(b.rect.max.y - b.rect.min.y),
            });
            if let Some(map) = item.as_object_mut() {
                match &b.object {
                    ObjectRef::Container(id) => {
                        map.insert("id".to_owned(), json!(id));
                    }
                    ObjectRef::Picture { src, nth } | ObjectRef::File { src, nth } => {
                        map.insert("src".to_owned(), json!(src));
                        map.insert("nth".to_owned(), json!(nth));
                    }
                    _ => {}
                }
            }
            item
        })
        .collect();
    Value::Array(items)
}

fn command(id: notecraft_engine::cmd::CommandId, args: Value) -> Clicked {
    Clicked { command: id, args }
}

fn point_json(p: Vec2) -> Value {
    json!([tenth(p.x), tenth(p.y)])
}

/// Thin a loop to at most `max` points, keeping the first and last.
fn thinned(points: &[Vec2], max: usize) -> Vec<Vec2> {
    if points.len() <= max || max < 2 {
        return points.to_vec();
    }
    let denom = max - 1;
    (0..max)
        .filter_map(|i| points.get(i * (points.len() - 1) / denom).copied())
        .collect()
}

/// The selected objects and their measured boxes this frame.
struct Picked {
    items: Vec<ObjectRef>,
    boxes: Vec<LayoutBox>,
    bounds: Option<Aabb>,
}

fn picked(session: &Session, flow: &Flow, runs: &[ContainerRun]) -> Picked {
    let items = session.selected_objects();
    let all = layout_boxes(flow, runs);
    // Only the selected layout objects, and only those the layout still has.
    let items: Vec<ObjectRef> = items
        .into_iter()
        .filter(|item| !item.is_layout() || all.iter().any(|b| &b.object == item))
        .collect();
    let boxes: Vec<LayoutBox> = all
        .into_iter()
        .filter(|b| items.contains(&b.object))
        .collect();
    let bounds = session.bounds_of(&items, &boxes);
    Picked {
        items,
        boxes,
        bounds,
    }
}

/// Read this frame's pointer and keys for the selection tools and push the commands they ask
/// for. Returns true when the selection layer took the pointer, so the page text must not treat
/// it as a click or a drag of its own.
#[allow(clippy::too_many_arguments)]
pub(super) fn interact(
    ui: &egui::Ui,
    response: &egui::Response,
    map: PageToScreen,
    session: &Session,
    flow: &Flow,
    runs: &[ContainerRun],
    panning: bool,
    state: &mut SelectUi,
    clicked: &mut Vec<Clicked>,
) -> bool {
    let tool = session.ink().tool();
    let editable = session
        .selection()
        .page
        .as_deref()
        .is_some_and(|page| session.page_is_editable(page));
    if !editable
        || panning
        || !matches!(
            tool,
            DrawTool::Type | DrawTool::Lasso | DrawTool::InsertSpace
        )
    {
        *state = SelectUi::default();
        return false;
    }
    let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
    let shift = ui.input(|input| input.modifiers.shift);
    let ctx = ui.ctx();
    let pointer_page = response
        .interact_pointer_pos()
        .map(|at| map.page(at))
        .or_else(|| {
            ui.input(|input| input.pointer.hover_pos())
                .map(|at| map.page(at))
        });

    if tool == DrawTool::InsertSpace {
        state.lasso = None;
        state.rubber = None;
        state.moving = None;
        space_tool(ui, response, map, flow, runs, state, escape, clicked);
        return true;
    }
    state.space = None;

    let sel = picked(session, flow, runs);
    let inside_selection = |page: Vec2| {
        sel.bounds.is_some_and(|b| {
            let reach = 4.0 / map.zoom.max(0.01);
            b.inflate(reach).contains(page)
        })
    };

    if escape {
        let busy = state.lasso.is_some() || state.rubber.is_some() || state.moving.is_some();
        *state = SelectUi::default();
        if !busy && !sel.items.is_empty() {
            clicked.push(command(ids::SELECT_CLEAR, Value::Null));
        } else if !busy && tool == DrawTool::Lasso {
            clicked.push(command(ids::DRAW_TYPE, Value::Null));
        }
        if busy || !sel.items.is_empty() {
            return true;
        }
    }

    // Hover: the selection can be dragged.
    if let (Some(at), true) = (pointer_page, response.hovered()) {
        if state.moving.is_none() && inside_selection(at) {
            ctx.set_cursor_icon(CursorIcon::Move);
        } else if tool == DrawTool::Lasso {
            ctx.set_cursor_icon(CursorIcon::Crosshair);
        }
    }

    let mut took = state.moving.is_some() || state.lasso.is_some() || state.rubber.is_some();

    if response.drag_started_by(PointerButton::Primary) {
        let origin = ui
            .input(|input| input.pointer.press_origin())
            .map(|o| map.page(o));
        if let Some(origin) = origin {
            if let (Some(bounds), true) = (sel.bounds, inside_selection(origin)) {
                state.moving = Some(MoveDrag {
                    bounds,
                    start: origin,
                    delta: Vec2::ZERO,
                });
                took = true;
            } else if tool == DrawTool::Lasso {
                state.lasso = Some(vec![origin]);
                took = true;
            } else if empty_at(session, flow, map, origin) {
                state.rubber = Some((origin, origin));
                took = true;
            }
        }
    }

    if response.dragged_by(PointerButton::Primary) {
        if let Some(now) = response
            .interact_pointer_pos()
            .map(|at| map.page(at))
            .filter(|_| took)
        {
            ctx.request_repaint();
            if let Some(moving) = state.moving.as_mut() {
                let raw = Vec2::new(now.x - moving.start.x, now.y - moving.start.y);
                let snap = SnapContext::new(ui, session, Some(flow), runs, map.zoom);
                moving.delta = snap.snap(ctx, moving.bounds, raw, &sel.items);
                // Keep the selection on the page.
                moving.delta = Vec2::new(
                    moving.delta.x.max(-moving.bounds.min.x.max(0.0)),
                    moving.delta.y.max(-moving.bounds.min.y.max(0.0)),
                );
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            } else if let Some(points) = state.lasso.as_mut() {
                let step = LOOP_STEP / map.zoom.max(0.01);
                let far = points.last().is_none_or(|last| last.distance(now) >= step);
                if far && points.len() < MAX_LOOP {
                    points.push(now);
                }
            } else if let Some((_, end)) = state.rubber.as_mut() {
                *end = now;
            }
        }
    }

    if response.drag_stopped_by(PointerButton::Primary) {
        if let Some(moving) = state.moving.take() {
            let d = moving.delta;
            if d.x.abs().max(d.y.abs()) >= MIN_MOVE {
                let mut args = Map::new();
                args.insert("dx".to_owned(), json!(tenth(d.x)));
                args.insert("dy".to_owned(), json!(tenth(d.y)));
                args.insert("boxes".to_owned(), boxes_json(&sel.boxes));
                clicked.push(command(ids::SELECT_MOVE, Value::Object(args)));
            }
            set_guides(ctx, Vec::new());
        } else if let Some(points) = state.lasso.take() {
            let all = layout_boxes(flow, runs);
            let mut args = Map::new();
            let loop_points = thinned(&points, 512);
            args.insert(
                "polygon".to_owned(),
                Value::Array(loop_points.into_iter().map(point_json).collect()),
            );
            args.insert("add".to_owned(), Value::Bool(shift));
            args.insert("boxes".to_owned(), boxes_json(&all));
            clicked.push(command(ids::SELECT_REGION, Value::Object(args)));
        } else if let Some((a, b)) = state.rubber.take() {
            let long = Vec2::new(b.x - a.x, b.y - a.y).length() * map.zoom;
            if long >= MIN_DRAG {
                let all = layout_boxes(flow, runs);
                let mut args = Map::new();
                args.insert(
                    "rect".to_owned(),
                    json!([tenth(a.x), tenth(a.y), tenth(b.x), tenth(b.y)]),
                );
                args.insert("add".to_owned(), Value::Bool(shift));
                args.insert("boxes".to_owned(), boxes_json(&all));
                clicked.push(command(ids::SELECT_REGION, Value::Object(args)));
            }
        }
    }

    // A click: on ink it selects the stroke; elsewhere it ends the selection.
    if response.clicked_by(PointerButton::Primary) && !response.double_clicked() {
        if let Some(at) = response.interact_pointer_pos().map(|at| map.page(at)) {
            let reach = INK_REACH / map.zoom.max(0.01);
            let stroke = session
                .current_ink()
                .and_then(|layer| layer.topmost_at(Vec2::new(at.x, at.y), reach))
                .map(str::to_owned);
            match stroke {
                Some(id) => {
                    let mut args = Map::new();
                    args.insert("items".to_owned(), json!([{ "kind": "stroke", "id": id }]));
                    args.insert("add".to_owned(), Value::Bool(shift));
                    clicked.push(command(ids::SELECT_SET, Value::Object(args)));
                    took = true;
                }
                None if !sel.items.is_empty() && !inside_selection(at) => {
                    clicked.push(command(ids::SELECT_CLEAR, Value::Null));
                }
                None => {}
            }
        }
    }

    // Delete removes the selection.
    let delete = ui.input(|input| {
        input.key_pressed(egui::Key::Delete) || input.key_pressed(egui::Key::Backspace)
    });
    if delete && state.moving.is_none() && !sel.items.is_empty() && !ctx.text_edit_focused() {
        clicked.push(command(ids::SELECT_DELETE, Value::Null));
    }
    took || tool == DrawTool::Lasso
}

/// True when the page point is empty canvas: not inside a note container, picture, or file.
/// (A shape was already offered the pointer.)
fn empty_at(session: &Session, flow: &Flow, map: PageToScreen, at: Vec2) -> bool {
    let p = Pos2::new(at.x, at.y);
    let inside_box = flow
        .containers
        .iter()
        .any(|b| b.rect.height() > 0.0 && b.rect.contains(p))
        || flow.picture_hits.iter().any(|h| h.rect.contains(p))
        || flow.files.iter().any(|h| h.rect.contains(p));
    let reach = INK_REACH / map.zoom.max(0.01);
    let on_shape = session
        .current_shapes()
        .is_some_and(|l| l.topmost_at(at, reach).is_some());
    !inside_box && !on_shape
}

/// The Insert Space tool: press on the page and drag. A mostly vertical drag pushes everything
/// below the press point down by the drag distance (up pulls the space back); a mostly
/// horizontal drag moves everything to the right. Releasing sends one `space.insert`, and the
/// tool goes back to typing.
#[allow(clippy::too_many_arguments)]
fn space_tool(
    ui: &egui::Ui,
    response: &egui::Response,
    map: PageToScreen,
    flow: &Flow,
    runs: &[ContainerRun],
    state: &mut SelectUi,
    escape: bool,
    clicked: &mut Vec<Clicked>,
) {
    let ctx = ui.ctx();
    if response.hovered() {
        ctx.set_cursor_icon(CursorIcon::Crosshair);
    }
    if escape {
        state.space = None;
        clicked.push(command(ids::DRAW_TYPE, Value::Null));
        return;
    }
    if response.drag_started_by(PointerButton::Primary) {
        if let Some(origin) = ui
            .input(|input| input.pointer.press_origin())
            .map(|o| map.page(o))
        {
            state.space = Some(SpaceDrag {
                start: origin,
                now: origin,
            });
        }
    }
    let Some(drag) = state.space.as_mut() else {
        return;
    };
    if response.dragged_by(PointerButton::Primary) {
        if let Some(now) = response.interact_pointer_pos().map(|at| map.page(at)) {
            drag.now = now;
        }
        ctx.request_repaint();
    }
    if !response.drag_stopped_by(PointerButton::Primary) {
        return;
    }
    let Some(drag) = state.space.take() else {
        return;
    };
    let (axis, at, amount) = drag.plan();
    if amount.abs() * map.zoom >= MIN_DRAG {
        let mut args = Map::new();
        args.insert(
            "axis".to_owned(),
            Value::from(if axis == Axis::Y { "y" } else { "x" }),
        );
        args.insert("at".to_owned(), json!(tenth(at)));
        args.insert("amount".to_owned(), json!(tenth(amount)));
        args.insert("boxes".to_owned(), boxes_json(&layout_boxes(flow, runs)));
        clicked.push(command(ids::SPACE_INSERT, Value::Object(args)));
    }
    clicked.push(command(ids::DRAW_TYPE, Value::Null));
}

fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Paint the selection: an outline on each selected object, the box around them (moved with
/// the drag), the lasso loop or rubber band, the alignment guides, and the Insert Space line.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint(
    ui: &egui::Ui,
    map: PageToScreen,
    session: &Session,
    flow: Option<&Flow>,
    runs: &[ContainerRun],
    state: &SelectUi,
    tokens: &ThemeTokens,
    visible: Rect,
) {
    let painter = ui.painter();
    let accent = tokens.accent;
    if let Some(flow) = flow {
        let sel = picked(session, flow, runs);
        if let Some(bounds) = sel.bounds {
            let shift = state.moving.as_ref().map_or(Vec2::ZERO, |m| m.delta);
            let moved = Aabb::new(bounds.min + shift, bounds.max + shift);
            for (n, item) in sel.items.iter().enumerate() {
                if n >= MAX_OUTLINES {
                    break;
                }
                let own = if item.is_layout() {
                    sel.boxes.iter().find(|b| &b.object == item).map(|b| b.rect)
                } else {
                    session.object_bounds(item)
                };
                if let Some(own) = own {
                    let shifted = Aabb::new(own.min + shift, own.max + shift);
                    painter.rect_stroke(
                        screen_rect(map, shifted),
                        1.0,
                        Stroke::new(1.0, with_alpha(accent, 150)),
                        egui::StrokeKind::Outside,
                    );
                }
            }
            if state.moving.is_some() {
                ghost(painter, map, session, &sel.items, shift, accent);
            }
            let rect = screen_rect(map, moved).expand(4.0);
            painter.rect_filled(rect, 2.0, with_alpha(accent, 18));
            painter.add(egui::Shape::dashed_line(
                &[
                    rect.left_top(),
                    rect.right_top(),
                    rect.right_bottom(),
                    rect.left_bottom(),
                    rect.left_top(),
                ],
                Stroke::new(1.5, accent),
                6.0,
                4.0,
            ));
            for corner in [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ] {
                painter.rect_filled(
                    Rect::from_center_size(corner, egui::vec2(6.0, 6.0)),
                    1.0,
                    accent,
                );
            }
        }
    }
    if let Some(points) = state.lasso.as_ref().filter(|p| p.len() > 1) {
        let mut line: Vec<Pos2> = points.iter().map(|p| map.pos(*p)).collect();
        if let Some(first) = line.first().copied() {
            line.push(first);
        }
        painter.add(egui::Shape::dashed_line(
            &line,
            Stroke::new(1.5, accent),
            6.0,
            4.0,
        ));
    }
    if let Some((a, b)) = state.rubber {
        let rect = Rect::from_two_pos(map.pos(a), map.pos(b));
        painter.rect_filled(rect, 0.0, with_alpha(accent, 28));
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, accent),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(drag) = state.space {
        paint_space(painter, map, drag, visible, tokens);
    }
    paint_guides(ui, map);
}

/// Translucent copies of the selected shapes and strokes where the drag would put them.
fn ghost(
    painter: &Painter,
    map: PageToScreen,
    session: &Session,
    items: &[ObjectRef],
    shift: Vec2,
    accent: Color32,
) {
    let ink = session.current_ink();
    let shapes = session.current_shapes();
    let tint = with_alpha(accent, 110);
    for item in items.iter().take(MAX_OUTLINES) {
        match item {
            ObjectRef::Stroke(id) => {
                let Some(stroke) = ink.and_then(|l| l.get(id)) else {
                    continue;
                };
                let points: Vec<Pos2> = stroke
                    .points
                    .iter()
                    .map(|p| map.pos(Vec2::new(p.x + shift.x, p.y + shift.y)))
                    .collect();
                let width = (stroke.width * map.zoom).max(1.0);
                painter.add(egui::Shape::line(points, Stroke::new(width, tint)));
            }
            ObjectRef::Shape(id) => {
                if let Some(shape) = shapes.and_then(|l| l.get(id)) {
                    super::shape_ui::paint_shape(painter, map, &shape.moved_by(shift.x, shift.y));
                }
            }
            _ => {}
        }
    }
}

/// The Insert Space line where the press went down, the line where the pointer is now, and
/// the band between them with the distance.
fn paint_space(
    painter: &Painter,
    map: PageToScreen,
    drag: SpaceDrag,
    visible: Rect,
    tokens: &ThemeTokens,
) {
    let (axis, at, amount) = drag.plan();
    let accent = tokens.accent;
    let (from, to) = match axis {
        Axis::Y => (
            Pos2::new(visible.min.x, map.pos(Vec2::new(0.0, at)).y),
            Pos2::new(visible.max.x, map.pos(Vec2::new(0.0, at + amount)).y),
        ),
        Axis::X => (
            Pos2::new(map.pos(Vec2::new(at, 0.0)).x, visible.min.y),
            Pos2::new(map.pos(Vec2::new(at + amount, 0.0)).x, visible.max.y),
        ),
    };
    let band = Rect::from_two_pos(from, to);
    painter.rect_filled(band, 0.0, with_alpha(accent, 30));
    let line = Stroke::new(1.5, accent);
    match axis {
        Axis::Y => {
            painter.hline(visible.x_range(), from.y, line);
            painter.hline(
                visible.x_range(),
                to.y,
                Stroke::new(1.0, with_alpha(accent, 160)),
            );
        }
        Axis::X => {
            painter.vline(from.x, visible.y_range(), line);
            painter.vline(
                to.x,
                visible.y_range(),
                Stroke::new(1.0, with_alpha(accent, 160)),
            );
        }
    }
    let label = format!("{:+.0}", amount);
    painter.text(
        band.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(13.0),
        accent,
    );
}

/// The guides the last snap set in this pass.
fn paint_guides(ui: &egui::Ui, map: PageToScreen) {
    let ctx = ui.ctx();
    let pass = ctx.cumulative_pass_nr();
    let stored: Option<(u64, Vec<Guide>)> = ctx.data(|d| d.get_temp(guide_id()));
    let Some((seen, guides)) = stored else {
        return;
    };
    if seen != pass {
        return;
    }
    let color = Color32::from_rgb(0xE0, 0x40, 0xFB);
    for guide in guides {
        let (a, b) = match guide.axis {
            Axis::X => (
                map.pos(Vec2::new(guide.at, guide.from)),
                map.pos(Vec2::new(guide.at, guide.to)),
            ),
            Axis::Y => (
                map.pos(Vec2::new(guide.from, guide.at)),
                map.pos(Vec2::new(guide.to, guide.at)),
            ),
        };
        ui.painter().line_segment([a, b], Stroke::new(1.0, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vertical_drag_pushes_down_and_a_horizontal_one_pushes_right() {
        let down = SpaceDrag {
            start: Vec2::new(100.0, 200.0),
            now: Vec2::new(110.0, 260.0),
        };
        assert_eq!(down.plan(), (Axis::Y, 200.0, 60.0));
        let up = SpaceDrag {
            start: Vec2::new(100.0, 200.0),
            now: Vec2::new(90.0, 150.0),
        };
        assert_eq!(up.plan(), (Axis::Y, 200.0, -50.0));
        let right = SpaceDrag {
            start: Vec2::new(100.0, 200.0),
            now: Vec2::new(180.0, 210.0),
        };
        assert_eq!(right.plan(), (Axis::X, 100.0, 80.0));
    }

    #[test]
    fn a_loop_is_thinned_evenly() {
        let points: Vec<Vec2> = (0..1000).map(|i| Vec2::new(i as f32, 0.0)).collect();
        let thin = thinned(&points, 10);
        assert_eq!(thin.len(), 10);
        assert_eq!(thin.first().map(|p| p.x), Some(0.0));
        assert_eq!(thin.last().map(|p| p.x), Some(999.0));
        assert_eq!(thinned(&points[..5], 10).len(), 5);
    }
}
