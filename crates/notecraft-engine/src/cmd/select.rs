//! Selection commands (PR 3.3): `select.region` (lasso or rectangle), `select.set`,
//! `select.clear`, `select.move`, `select.delete`, the Arrange commands (`draw.bring_to_front`
//! and friends), `space.insert` (Insert Space), and the snapping settings.
//!
//! A selection holds ink strokes, shapes, pictures, file attachments, and note containers. The
//! engine knows where strokes and shapes are. The size of a picture, file, or container comes
//! from the page layout, so the front end passes those boxes in `boxes`, each
//! `{ kind, id | src + nth, x, y, w, h }`. Every command that changes the page is one undo
//! step.

use notecraft_canvas::select::Region;
use notecraft_canvas::snap::Axis;
use notecraft_core::{Aabb, Vec2};
use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::selection::{Arrange, LayoutBox, ObjectRef};
use crate::session::Session;

/// Most boxes and loop points a command takes.
const MAX_BOXES: usize = 20_000;
const MAX_LOOP_POINTS: usize = 100_000;

fn invalid(id: CommandId, reason: impl Into<String>) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.into(),
    }
}

fn finite(id: CommandId, args: &Map<String, Value>, name: &str) -> Result<f32, CommandError> {
    args.get(name)
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .map(|n| n as f32)
        .ok_or_else(|| invalid(id, format!("{name} must be a number")))
}

fn point(value: &Value) -> Option<Vec2> {
    let items = value.as_array()?;
    let x = items.first()?.as_f64()?;
    let y = items.get(1)?.as_f64()?;
    (x.is_finite() && y.is_finite()).then(|| Vec2::new(x as f32, y as f32))
}

/// One object from `{ kind, id }` or `{ kind, src, nth }`.
fn object_ref(value: &Value) -> Option<ObjectRef> {
    let kind = value.get("kind")?.as_str()?;
    let id = || value.get("id").and_then(Value::as_str).map(str::to_owned);
    let src = || value.get("src").and_then(Value::as_str).map(str::to_owned);
    let nth = value
        .get("nth")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    match kind {
        "stroke" => id().map(ObjectRef::Stroke),
        "shape" => id().map(ObjectRef::Shape),
        "container" => id().map(ObjectRef::Container),
        "picture" => src().map(|src| ObjectRef::Picture { src, nth }),
        "file" => src().map(|src| ObjectRef::File { src, nth }),
        _ => None,
    }
}

/// The measured boxes, leniently: an entry that does not parse is skipped.
fn boxes_arg(id: CommandId, args: &Map<String, Value>) -> Result<Vec<LayoutBox>, CommandError> {
    let Some(value) = args.get("boxes") else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or_else(|| invalid(id, "boxes must be a list"))?;
    if items.len() > MAX_BOXES {
        return Err(invalid(
            id,
            format!("boxes holds at most {MAX_BOXES} entries"),
        ));
    }
    let number = |item: &Value, name: &str| {
        item.get(name)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .map(|n| n as f32)
    };
    Ok(items
        .iter()
        .filter_map(|item| {
            let object = object_ref(item)?;
            let (x, y) = (number(item, "x")?, number(item, "y")?);
            let (w, h) = (number(item, "w")?, number(item, "h")?);
            Some(LayoutBox {
                object,
                rect: Aabb::new(Vec2::new(x, y), Vec2::new(x + w.max(0.0), y + h.max(0.0))),
            })
        })
        .collect())
}

fn counts(items: &[ObjectRef]) -> Value {
    let count = |word: &str| items.iter().filter(|i| i.kind_word() == word).count();
    json!({
        "count": items.len(),
        "strokes": count("stroke"),
        "shapes": count("shape"),
        "pictures": count("picture"),
        "files": count("file"),
        "containers": count("container"),
    })
}

fn failed(id: CommandId, reason: String) -> CommandError {
    invalid(id, reason)
}

/// `select.region { polygon | rect, add?, boxes? }`: select the objects inside a lasso loop
/// (`polygon`, a list of `[x, y]` page points) or a rectangle (`rect`, `[x0, y0, x1, y1]`). A
/// stroke or shape is picked when at least 60 percent of its sampled points are inside; a
/// picture, file, or container in `boxes` when 60 percent of its area is. With `add` the picks
/// join the selection; otherwise they replace it, and a region that picks nothing (or none
/// given) clears it.
pub(super) fn region(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SELECT_REGION;
    session.editable_page().map_err(|e| failed(id, e))?;
    let add = args.get("add").and_then(Value::as_bool).unwrap_or(false);
    let boxes = boxes_arg(id, args)?;
    let region = if let Some(poly) = args.get("polygon") {
        let items = poly
            .as_array()
            .ok_or_else(|| invalid(id, "polygon must be a list of [x, y] points"))?;
        if items.len() > MAX_LOOP_POINTS {
            return Err(invalid(
                id,
                format!("polygon holds at most {MAX_LOOP_POINTS} points"),
            ));
        }
        Region::polygon(items.iter().filter_map(point))
    } else if let Some(rect) = args.get("rect") {
        let n: Vec<f32> = rect
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_f64)
                    .map(|v| v as f32)
                    .collect()
            })
            .unwrap_or_default();
        match n.as_slice() {
            [x0, y0, x1, y1] => Region::rect(Vec2::new(*x0, *y0), Vec2::new(*x1, *y1)),
            _ => return Err(invalid(id, "rect must be [x0, y0, x1, y1]")),
        }
    } else {
        // No region picks nothing, so the selection is cleared (or kept, with `add`).
        None
    };
    let picked = region
        .map(|r| session.pick_in_region(&r, &boxes))
        .unwrap_or_default();
    session.select_objects(picked, add);
    Ok(CommandOutput {
        value: counts(&session.selected_objects()),
    })
}

/// `select.set { items, add? }`: select the named objects, each `{ kind, id }` for a stroke,
/// shape, or container, or `{ kind, src, nth? }` for a picture or file. Names that are not on
/// the page are skipped.
pub(super) fn set(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SELECT_SET;
    let page = session.editable_page().map_err(|e| failed(id, e))?;
    let add = args.get("add").and_then(Value::as_bool).unwrap_or(false);
    let items = args
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid(id, "items must be a list"))?;
    if items.len() > MAX_BOXES {
        return Err(invalid(
            id,
            format!("items holds at most {MAX_BOXES} entries"),
        ));
    }
    let strokes = session.ink().layer(&page);
    let shapes = session.ink().shape_layer(&page);
    let picked: Vec<ObjectRef> = items
        .iter()
        .filter_map(object_ref)
        .filter(|item| match item {
            ObjectRef::Stroke(sid) => strokes.is_some_and(|l| l.get(sid).is_some()),
            ObjectRef::Shape(sid) => shapes.is_some_and(|l| l.get(sid).is_some()),
            _ => true,
        })
        .collect();
    session.select_objects(picked, add);
    Ok(CommandOutput {
        value: counts(&session.selected_objects()),
    })
}

/// `select.clear`: select nothing.
pub(super) fn clear(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let mut changed = session.clear_object_selection();
    if session.ink().selected_shape.is_some() {
        session.ink_mut().selected_shape = None;
        session.mark_changed();
        changed = true;
    }
    Ok(CommandOutput {
        value: json!({ "cleared": changed }),
    })
}

/// `select.move { dx, dy, boxes? }`: move every selected object by (`dx`, `dy`) page units, as
/// one undo step. The selection cannot be moved off the left or top of the page. A picture,
/// file, or container that flows in the layout needs its box in `boxes`; it leaves the flow.
pub(super) fn move_selection(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SELECT_MOVE;
    let (mut dx, mut dy) = (finite(id, args, "dx")?, finite(id, args, "dy")?);
    let boxes = boxes_arg(id, args)?;
    let items = session.acted_on_objects();
    if items.is_empty() {
        return Err(invalid(id, "nothing is selected"));
    }
    if let Some(bounds) = session.bounds_of(&items, &boxes) {
        dx = dx.max(-bounds.min.x.max(0.0));
        dy = dy.max(-bounds.min.y.max(0.0));
    }
    let moves: Vec<(ObjectRef, Vec2)> = items
        .into_iter()
        .map(|item| (item, Vec2::new(dx, dy)))
        .collect();
    let moved = session
        .move_objects(&moves, &boxes, "Move selection")
        .map_err(|e| failed(id, e))?;
    Ok(CommandOutput {
        value: json!({ "moved": moved, "dx": dx, "dy": dy }),
    })
}

/// `select.delete`: delete the selected objects, as one undo step. A picture, file, or note
/// container is removed from the page text.
pub(super) fn delete(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SELECT_DELETE;
    let items = session.acted_on_objects();
    if items.is_empty() {
        return Err(invalid(id, "nothing is selected"));
    }
    let deleted = session.delete_objects(&items).map_err(|e| failed(id, e))?;
    if let Some(selected) = session.selected_shape_id().map(str::to_owned) {
        if items.contains(&ObjectRef::Shape(selected)) {
            session.ink_mut().selected_shape = None;
            session.mark_changed();
        }
    }
    Ok(CommandOutput {
        value: json!({ "deleted": deleted }),
    })
}

fn arrange(
    session: &mut Session,
    id: CommandId,
    how: Arrange,
) -> Result<CommandOutput, CommandError> {
    if session.acted_on_objects().is_empty() {
        return Err(invalid(id, "nothing is selected"));
    }
    let moved = session.arrange_selection(how);
    Ok(CommandOutput {
        value: json!({ "moved": moved }),
    })
}

/// `draw.bring_to_front`: paint the selected strokes and shapes above the others.
pub(super) fn bring_to_front(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    arrange(session, ids::DRAW_BRING_TO_FRONT, Arrange::ToFront)
}

/// `draw.bring_forward`: move the selected strokes and shapes one place toward the front.
pub(super) fn bring_forward(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    arrange(session, ids::DRAW_BRING_FORWARD, Arrange::Forward)
}

/// `draw.send_backward`: move the selected strokes and shapes one place toward the back.
pub(super) fn send_backward(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    arrange(session, ids::DRAW_SEND_BACKWARD, Arrange::Backward)
}

/// `draw.send_to_back`: paint the selected strokes and shapes below the others.
pub(super) fn send_to_back(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    arrange(session, ids::DRAW_SEND_TO_BACK, Arrange::ToBack)
}

/// `space.insert { at, amount, axis?, boxes? }`: push everything beyond a line along `axis`
/// (`y`, the default: a horizontal line at page y `at` pushes content down; `x`: a vertical
/// line pushes content right) by `amount` page units, or with a negative `amount` pull it
/// back, limited to the empty gap. One undo step across every object that moves. Content the
/// line crosses stays. Returns `{ moved, amount }`.
pub(super) fn insert_space(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SPACE_INSERT;
    let axis = match args.get("axis").and_then(Value::as_str) {
        None | Some("y") => Axis::Y,
        Some("x") => Axis::X,
        Some(_) => return Err(invalid(id, "axis must be \"y\" or \"x\"")),
    };
    let (at, amount) = (finite(id, args, "at")?, finite(id, args, "amount")?);
    let boxes = boxes_arg(id, args)?;
    let (amount, moved) = session
        .insert_space(axis, at, amount, &boxes)
        .map_err(|e| failed(id, e))?;
    Ok(CommandOutput {
        value: json!({ "moved": moved, "amount": amount }),
    })
}

/// The `enabled` argument, or the opposite of `current` when it is left out.
fn enabled_arg(args: &Map<String, Value>, current: bool) -> bool {
    args.get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(!current)
}

/// `view.snap_to_grid { enabled? }`: snap dragged objects to the rule lines or grid of the
/// page. Flips the setting when `enabled` is left out. A setting, not an undo step.
pub(super) fn snap_to_grid(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let on = enabled_arg(args, session.view().snap_to_grid);
    if session.view().snap_to_grid != on {
        session.view_mut().snap_to_grid = on;
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "enabled": on }),
    })
}

/// `view.alignment_guides { enabled? }`: snap dragged objects to the edges and centers of
/// nearby objects and show guide lines. Flips the setting when `enabled` is left out.
pub(super) fn alignment_guides(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let on = enabled_arg(args, session.view().alignment_guides);
    if session.view().alignment_guides != on {
        session.view_mut().alignment_guides = on;
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "enabled": on }),
    })
}
