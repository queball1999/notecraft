//! Shape and ruler commands (PR 3.1): `draw.shape` picks the shape tool, `shape.insert`,
//! `shape.move`, `shape.resize`, `shape.rotate`, `shape.delete`, and `shape.set_style` change the
//! shapes of the page shown (each is one undo step), `shape.select` selects one, and
//! `draw.ruler` shows, hides, moves, and turns the ruler.
//!
//! The canvas previews a drag itself and sends one command when the pointer is released, so a
//! whole drag is one undo step. Every command that names a shape takes an optional `id` and acts
//! on the selected shape when it is left out.

use notecraft_canvas::ruler::Ruler;
use notecraft_canvas::shape::rotate_shape;
use notecraft_core::{InkColor, Shape, ShapeKind, Vec2};
use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::ink::{DrawTool, MAX_PEN_POINTS, MIN_PEN_POINTS, PAGE_UNITS_PER_POINT};
use crate::session::{Restyle, Session};

fn invalid(id: CommandId, reason: impl Into<String>) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.into(),
    }
}

/// A finite number argument, or `None` when it is missing; an error when it is not a number.
fn number(
    id: CommandId,
    args: &Map<String, Value>,
    name: &str,
) -> Result<Option<f32>, CommandError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_f64()
            .filter(|n| n.is_finite())
            .map(|n| Some(n as f32))
            .ok_or_else(|| invalid(id, format!("{name} must be a number"))),
    }
}

fn required(id: CommandId, args: &Map<String, Value>, name: &str) -> Result<f32, CommandError> {
    number(id, args, name)?.ok_or_else(|| invalid(id, format!("{name} is required")))
}

fn kind_arg(id: CommandId, value: &Value) -> Result<ShapeKind, CommandError> {
    value
        .as_str()
        .and_then(ShapeKind::parse)
        .ok_or_else(|| invalid(id, "kind must be one of the 16 shape presets"))
}

/// A color argument: `#RRGGBB[AA]`. With `none_ok`, the word `none` means no color.
fn color(
    id: CommandId,
    args: &Map<String, Value>,
    name: &str,
    none_ok: bool,
) -> Result<Option<Option<InkColor>>, CommandError> {
    let Some(value) = args.get(name) else {
        return Ok(None);
    };
    let text = value.as_str().unwrap_or_default();
    if none_ok && text.eq_ignore_ascii_case("none") {
        return Ok(Some(None));
    }
    match InkColor::parse(text) {
        Some(color) => Ok(Some(Some(color))),
        None => {
            let shown: String = text.chars().take(64).collect();
            Err(invalid(
                id,
                format!("unknown {name} {shown:?}; expected #RRGGBB or #RRGGBBAA"),
            ))
        }
    }
}

/// The outline width argument in points, 0.25 to 72.
fn width_points(id: CommandId, args: &Map<String, Value>) -> Result<Option<f32>, CommandError> {
    match number(id, args, "width")? {
        Some(w) if (MIN_PEN_POINTS..=MAX_PEN_POINTS).contains(&w) => Ok(Some(w)),
        Some(_) => Err(invalid(
            id,
            format!("width must be {MIN_PEN_POINTS} to {MAX_PEN_POINTS} points"),
        )),
        None => Ok(None),
    }
}

/// The page shown, when it can be changed.
fn editable_page(session: &Session, id: CommandId) -> Result<String, CommandError> {
    let page = session
        .selection()
        .page
        .clone()
        .ok_or_else(|| invalid(id, "open a page first"))?;
    if session.page_is_read_only(&page) {
        return Err(invalid(id, "the page is read-only"));
    }
    Ok(page)
}

/// The shape a command acts on: `id` if given, else the selected one. Returns the page, the
/// shape's place in paint order, and the shape.
fn target(
    session: &Session,
    id: CommandId,
    args: &Map<String, Value>,
) -> Result<(String, usize, Shape), CommandError> {
    let page = editable_page(session, id)?;
    let wanted = match args.get("id") {
        None | Some(Value::Null) => session.selected_shape_id().map(str::to_owned),
        Some(value) => value.as_str().map(str::to_owned),
    };
    let wanted = wanted.ok_or_else(|| invalid(id, "no shape is selected"))?;
    let layer = session
        .page_shapes(&page)
        .ok_or_else(|| invalid(id, format!("no shape {wanted:?} on this page")))?;
    let index = layer
        .position(&wanted)
        .ok_or_else(|| invalid(id, format!("no shape {wanted:?} on this page")))?;
    let shape = layer
        .shapes()
        .get(index)
        .cloned()
        .ok_or_else(|| invalid(id, "no such shape"))?;
    Ok((page, index, shape))
}

pub(super) fn shape_json(shape: &Shape) -> Value {
    json!({
        "id": shape.id,
        "kind": shape.kind.id(),
        "x": shape.x,
        "y": shape.y,
        "w": shape.w,
        "h": shape.h,
        "rot": shape.rot,
        "stroke": shape.stroke.to_hex(),
        "width": shape.width,
        "fill": shape.fill.map(InkColor::to_hex),
    })
}

/// Record the change of one shape as one undo step. No step when nothing changed.
fn change(
    session: &mut Session,
    id: CommandId,
    spot: (String, usize, Shape),
    next: Shape,
    label: &str,
) -> Result<CommandOutput, CommandError> {
    let (page, index, old) = spot;
    let next = next.bounded();
    if next != old && !session.commit_shape_edit(&page, index, Some(old), Some(next.clone()), label)
    {
        return Err(invalid(id, "the shape could not be changed"));
    }
    Ok(CommandOutput {
        value: shape_json(&next),
    })
}

/// `draw.shape { kind }`: pick up the shape tool for one of the 16 presets; dragging on the
/// page draws it.
pub(super) fn draw_shape(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::DRAW_SHAPE;
    let kind = match args.get("kind") {
        Some(value) => kind_arg(id, value)?,
        None => session.ink().shape_kind(),
    };
    let ink = session.ink_mut();
    let before = (ink.tool, ink.shape_kind, ink.selected);
    ink.tool = DrawTool::Shape;
    ink.shape_kind = kind;
    ink.selected = None;
    if (ink.tool, ink.shape_kind, ink.selected) != before {
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "tool": "shape", "kind": kind.id() }),
    })
}

/// `shape.insert { x, y, w, h, kind?, rot?, stroke?, width?, fill?, id? }`: add a shape to the
/// page shown, in the box `x`, `y`, `w`, `h` (a line runs from the corner to the opposite
/// corner, so `w` and `h` may be negative). The outline color and width default to the pen's,
/// the fill to none, unless `shape.set_style` set defaults. Returns the shape.
pub(super) fn insert(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SHAPE_INSERT;
    let page = editable_page(session, id)?;
    let kind = match args.get("kind") {
        Some(value) => kind_arg(id, value)?,
        None => session.ink().shape_kind(),
    };
    let (x, y) = (required(id, args, "x")?, required(id, args, "y")?);
    let (w, h) = (required(id, args, "w")?, required(id, args, "h")?);
    let rot = number(id, args, "rot")?.unwrap_or(0.0);
    let (default_stroke, default_width, default_fill) = session.new_shape_style();
    let stroke = color(id, args, "stroke", false)?
        .flatten()
        .unwrap_or(default_stroke);
    let width = width_points(id, args)?.map_or(default_width, |w| w * PAGE_UNITS_PER_POINT);
    let fill = match color(id, args, "fill", true)? {
        Some(fill) => fill,
        None => default_fill,
    };
    let layer = session.page_shapes(&page);
    let new_id = match args.get("id").and_then(Value::as_str) {
        Some(wanted) if layer.is_none_or(|l| l.get(wanted).is_none()) => wanted.to_owned(),
        Some(wanted) => return Err(invalid(id, format!("shape {wanted:?} already exists"))),
        None => layer.map_or_else(|| "sh1".to_owned(), |l| l.next_id()),
    };
    let index = layer.map_or(0, |l| l.len());
    let shape = Shape {
        id: new_id,
        kind,
        x,
        y,
        w,
        h,
        rot,
        stroke,
        width,
        fill,
    }
    .bounded();
    if !session.commit_shape_edit(&page, index, None, Some(shape.clone()), "Draw shape") {
        return Err(invalid(id, "the page cannot hold another shape"));
    }
    Ok(CommandOutput {
        value: shape_json(&shape),
    })
}

/// `shape.move { dx, dy, id? }`: move a shape by (`dx`, `dy`) page units.
pub(super) fn move_shape(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SHAPE_MOVE;
    let (dx, dy) = (required(id, args, "dx")?, required(id, args, "dy")?);
    let spot = target(session, id, args)?;
    let next = spot.2.moved_by(dx, dy);
    change(session, id, spot, next, "Move shape")
}

/// `shape.resize { x, y, w, h, id?, rot? }`: give a shape a new box. A line passes its new end
/// points as the box and `rot` 0.
pub(super) fn resize(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SHAPE_RESIZE;
    let (x, y) = (required(id, args, "x")?, required(id, args, "y")?);
    let (w, h) = (required(id, args, "w")?, required(id, args, "h")?);
    let rot = number(id, args, "rot")?;
    let spot = target(session, id, args)?;
    let next = Shape {
        x,
        y,
        w,
        h,
        rot: rot.unwrap_or(spot.2.rot),
        ..spot.2.clone()
    };
    change(session, id, spot, next, "Resize shape")
}

/// `shape.rotate { degrees, id? }`: turn a shape `degrees` clockwise about its center. A line
/// turns its end points.
pub(super) fn rotate(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SHAPE_ROTATE;
    let degrees = required(id, args, "degrees")?;
    let spot = target(session, id, args)?;
    let next = rotate_shape(&spot.2, degrees);
    change(session, id, spot, next, "Rotate shape")
}

/// `shape.delete { id? }`: remove a shape.
pub(super) fn delete(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SHAPE_DELETE;
    let (page, index, shape) = target(session, id, args)?;
    let removed = shape.id.clone();
    if !session.commit_shape_edit(&page, index, Some(shape), None, "Delete shape") {
        return Err(invalid(id, "the shape could not be deleted"));
    }
    if session.selected_shape_id() == Some(removed.as_str()) {
        session.ink_mut().selected_shape = None;
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "id": removed }),
    })
}

/// `shape.set_style { stroke?, width?, fill?, id? }`: change the outline color, the outline
/// width in points, or the fill (`none` clears it) of a shape. With no shape named or selected
/// it sets what new shapes get instead (not an undo step).
pub(super) fn set_style(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SHAPE_SET_STYLE;
    let stroke = color(id, args, "stroke", false)?.flatten();
    let width = width_points(id, args)?;
    let fill = color(id, args, "fill", true)?;
    let picked = session.selected_objects();
    if args.get("id").is_none_or(Value::is_null) && !picked.is_empty() {
        // Several selected objects: restyle the shapes among them (strokes keep their own
        // color and width; the Draw tab's color and thickness handle those).
        let changed = session.restyle_selection(&Restyle {
            color: stroke,
            width: width.map(|w| w * PAGE_UNITS_PER_POINT),
            fill,
            strokes: false,
        });
        return Ok(CommandOutput {
            value: json!({ "scope": "selection", "changed": changed }),
        });
    }
    let has_target =
        args.get("id").is_some_and(|v| !v.is_null()) || session.selected_shape().is_some();
    if !has_target {
        let style = &mut session.ink_mut().shape_style;
        let before = *style;
        if let Some(stroke) = stroke {
            style.stroke = Some(stroke);
        }
        if let Some(width) = width {
            style.width_pt = Some(width);
        }
        if let Some(fill) = fill {
            style.fill = fill;
        }
        if *style != before {
            session.mark_changed();
        }
        return Ok(CommandOutput {
            value: json!({ "scope": "new shapes" }),
        });
    }
    let spot = target(session, id, args)?;
    let mut next = spot.2.clone();
    if let Some(stroke) = stroke {
        next.stroke = stroke;
    }
    if let Some(width) = width {
        next.width = width * PAGE_UNITS_PER_POINT;
    }
    if let Some(fill) = fill {
        next.fill = fill;
    }
    change(session, id, spot, next, "Format shape")
}

/// `shape.select { id? }`: select the shape `id` of the page shown, or select nothing when `id`
/// is left out. Selecting a shape ends text editing.
pub(super) fn select(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SHAPE_SELECT;
    let wanted = match args.get("id") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .ok_or_else(|| invalid(id, "id must be text"))?
                .to_owned(),
        ),
    };
    if let Some(wanted) = &wanted {
        let found = session
            .current_shapes()
            .is_some_and(|layer| layer.get(wanted).is_some());
        if !found {
            return Err(invalid(id, format!("no shape {wanted:?} on this page")));
        }
        session.clear_text_cursor();
    }
    let page = session.selection().page.clone();
    let next = wanted.clone().zip(page);
    let next = next.map(|(id, page)| (page, id));
    if session.ink().selected_shape != next {
        session.ink_mut().selected_shape = next;
        session.mark_changed();
    }
    if wanted.is_some() {
        // One shape with handles replaces a selection of objects.
        session.clear_object_selection();
    }
    Ok(CommandOutput {
        value: json!({ "id": wanted }),
    })
}

/// `draw.ruler { enabled?, x?, y?, angle?, length? }`: show, hide, move, and turn the ruler.
/// `x` and `y` are the center in page units, `angle` is degrees clockwise. With no `enabled`
/// the ruler is toggled when nothing else is given. The ruler is a view aid: it is never saved
/// and is not an undo step.
pub(super) fn ruler(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::DRAW_RULER;
    let enabled = match args.get("enabled") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_bool()
                .ok_or_else(|| invalid(id, "enabled must be true or false"))?,
        ),
    };
    let x = number(id, args, "x")?;
    let y = number(id, args, "y")?;
    let angle = number(id, args, "angle")?;
    let length = number(id, args, "length")?;
    let moves = x.is_some() || y.is_some() || angle.is_some() || length.is_some();
    let ink = session.ink_mut();
    let before = (ink.ruler, ink.ruler_visible);
    let mut next: Ruler = ink.ruler;
    next.center = Vec2::new(x.unwrap_or(next.center.x), y.unwrap_or(next.center.y));
    if let Some(angle) = angle {
        next.angle = angle;
    }
    if let Some(length) = length {
        next.length = length;
    }
    ink.ruler = next.bounded();
    ink.ruler_visible = match enabled {
        Some(enabled) => enabled,
        // Moving or turning the ruler shows it; a bare command toggles.
        None if moves => true,
        None => !ink.ruler_visible,
    };
    if (ink.ruler, ink.ruler_visible) != before {
        session.mark_changed();
    }
    let (ruler, visible) = session.ink().ruler();
    Ok(CommandOutput {
        value: json!({
            "visible": visible,
            "x": ruler.center.x,
            "y": ruler.center.y,
            "angle": ruler.angle,
            "length": ruler.length,
        }),
    })
}
