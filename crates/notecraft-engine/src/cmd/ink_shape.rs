//! Ink to Shape commands (PR 3.2): `draw.ink_to_shape` turns the mode on or off (OneNote's
//! Draw > Ink to Shape), and `ink.to_shape` turns a stroke into the shape the recognizer sees
//! in it. While the mode is on, `ink.add_stroke` calls the same conversion after it adds a pen
//! stroke, so the window and the control channel behave alike.
//!
//! The stroke is added as its own undo step and the conversion is the step after it, so
//! undoing a conversion brings the ink back, and a second undo takes the ink away.

use notecraft_canvas::ink::recognize::{self, THRESHOLD};
use notecraft_core::{InkTool, Shape};
use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::session::Session;
use crate::undo::{Op, Scope, Transaction};

fn invalid(id: CommandId, reason: impl Into<String>) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.into(),
    }
}

/// Replace the pen stroke `stroke_id` of `page` with the shape the recognizer finds in it, if
/// it is sure enough (`threshold`, 0 to 1), as one undo step. The shape has the stroke's color
/// and width and no fill. Returns the shape, or `None` when the stroke stays ink: it is not a
/// pen stroke, the recognizer is not sure, or the page cannot hold another shape.
pub(crate) fn convert(
    session: &mut Session,
    page: &str,
    stroke_id: &str,
    threshold: f32,
) -> Option<Shape> {
    let layer = session.ink().layer(page)?;
    let index = layer.position(stroke_id)?;
    let stroke = layer.strokes().get(index)?.clone();
    if stroke.tool != InkTool::Pen || session.page_is_read_only(page) {
        return None;
    }
    let found = recognize::recognize_with(&stroke.points, threshold)?;
    let shapes = session.page_shapes(page);
    let shape = found.to_shape(
        shapes.map_or_else(|| "sh1".to_owned(), |layer| layer.next_id()),
        stroke.color,
        stroke.width,
    );
    let shape_index = shapes.map_or(0, |layer| layer.len());
    let tx = Transaction::new(Scope::Page(page.to_owned()), "Ink to shape")
        .with(Op::DeleteStroke {
            page: page.to_owned(),
            index,
            stroke,
        })
        .with(Op::EditShape {
            page: page.to_owned(),
            index: shape_index,
            before: None,
            after: Some(shape.clone()),
        });
    session.commit(tx).then_some(shape)
}

/// `draw.ink_to_shape { enabled? }`: turn Ink to Shape on or off; toggled when `enabled` is
/// left out. While it is on, a finished pen stroke that looks like a line, arrow, ellipse,
/// circle, rectangle, triangle, or other preset becomes that shape.
pub(super) fn toggle(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::DRAW_INK_TO_SHAPE;
    let enabled = match args.get("enabled") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_bool()
                .ok_or_else(|| invalid(id, "enabled must be true or false"))?,
        ),
    };
    let ink = session.ink_mut();
    let next = enabled.unwrap_or(!ink.ink_to_shape);
    if ink.ink_to_shape != next {
        ink.ink_to_shape = next;
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "enabled": next }),
    })
}

/// `ink.to_shape { id?, threshold? }`: turn one stroke into a shape. `id` names the stroke
/// (the topmost pen stroke of the page when left out); `threshold` is the confidence from 0
/// to 1 it must reach (the recognizer's own default when left out). Returns `{ "converted":
/// false }` when the stroke stays ink or is not there, else the new shape.
pub(super) fn to_shape(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::INK_TO_SHAPE;
    let page = session
        .selection()
        .page
        .clone()
        .ok_or_else(|| invalid(id, "open a page first"))?;
    if session.page_is_read_only(&page) {
        return Err(invalid(id, "the page is read-only"));
    }
    let threshold = match args.get("threshold") {
        None | Some(Value::Null) => THRESHOLD,
        Some(value) => value
            .as_f64()
            .filter(|n| (0.0..=1.0).contains(n))
            .map(|n| n as f32)
            .ok_or_else(|| invalid(id, "threshold must be a number from 0 to 1"))?,
    };
    let stroke_id = match args.get("id") {
        None | Some(Value::Null) => session.ink().layer(&page).and_then(|layer| {
            layer
                .strokes()
                .iter()
                .rev()
                .find(|s| s.tool == InkTool::Pen)
                .map(|s| s.id.clone())
        }),
        Some(value) => value.as_str().map(str::to_owned),
    };
    // A stroke that is not there (already converted, erased) is nothing to convert.
    let Some(stroke_id) = stroke_id.filter(|wanted| {
        session
            .ink()
            .layer(&page)
            .is_some_and(|layer| layer.get(wanted).is_some())
    }) else {
        return Ok(CommandOutput {
            value: json!({ "converted": false, "reason": "no such stroke" }),
        });
    };
    let value = match convert(session, &page, &stroke_id, threshold) {
        Some(shape) => json!({ "converted": true, "shape": super::shape::shape_json(&shape) }),
        None => json!({ "converted": false }),
    };
    Ok(CommandOutput { value })
}
