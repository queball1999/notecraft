//! Shapes for the PDF (docs/architecture.md section 13): each shape is the canvas's own
//! outline geometry (`notecraft_canvas::shape`), turned and moved onto the page, written as
//! vector paths with the shape's outline width, colors, and optional fill, in paint order.

use notecraft_canvas::shape::{fill_area, paths, ShapePath};
use notecraft_core::shape::MAX_SHAPES;
use notecraft_core::{InkColor, Shape};

use super::display::{Rect, ShapeDraw, ShapePart};

fn opacity(color: InkColor) -> f32 {
    f32::from(color.0[3]) / 255.0
}

fn rgb(color: InkColor) -> [u8; 3] {
    [color.0[0], color.0[1], color.0[2]]
}

/// The drawing of `shapes`, in the same order.
pub fn draw(shapes: &[Shape]) -> Vec<ShapeDraw> {
    let mut out = Vec::new();
    for (src, shape) in shapes.iter().enumerate().take(MAX_SHAPES) {
        let shape = shape.clone().bounded();
        let width = shape.width.max(0.25);
        let mut parts = Vec::new();
        if let Some(fill) = shape.fill.filter(|c| c.0[3] > 0) {
            if let Some(area) = fill_area(&shape) {
                parts.push(ShapePart {
                    points: area.iter().map(|p| (p.x, p.y)).collect(),
                    closed: true,
                    fill: Some((rgb(fill), opacity(fill))),
                    stroke: None,
                });
            }
        }
        let line = shape.stroke;
        for ShapePath {
            points,
            closed,
            head,
        } in paths(&shape)
        {
            if points.len() < 2 {
                continue;
            }
            let points: Vec<(f32, f32)> = points.iter().map(|p| (p.x, p.y)).collect();
            parts.push(ShapePart {
                points,
                closed: closed || head,
                // An arrow head is filled with the outline color, as on the canvas.
                fill: head.then(|| (rgb(line), opacity(line))),
                stroke: Some((rgb(line), width, opacity(line))),
            });
        }
        let mut bounds: Option<Rect> = None;
        for part in &parts {
            for p in &part.points {
                let r = Rect::new(p.0, p.1, p.0, p.1);
                bounds = Some(bounds.map_or(r, |old| old.union(r)));
            }
        }
        let Some(b) = bounds else {
            continue;
        };
        let h = width / 2.0;
        out.push(ShapeDraw {
            src,
            parts,
            bounds: Rect::new(b.x0 - h, b.y0 - h, b.x1 + h, b.y1 + h),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use notecraft_core::{ShapeKind, Vec2};

    use super::*;

    fn shape(kind: ShapeKind) -> Shape {
        Shape::from_corners(
            "s1",
            kind,
            Vec2::new(10.0, 20.0),
            Vec2::new(110.0, 70.0),
            InkColor([200, 0, 0, 255]),
            3.0,
        )
    }

    #[test]
    fn a_rectangle_is_a_closed_outline_with_an_optional_fill() {
        let plain = draw(&[shape(ShapeKind::Rectangle)]);
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].parts.len(), 1);
        assert!(plain[0].parts[0].closed && plain[0].parts[0].fill.is_none());
        let mut filled = shape(ShapeKind::Rectangle);
        filled.fill = Some(InkColor([0, 0, 255, 128]));
        let filled = draw(&[filled]);
        assert_eq!(filled[0].parts.len(), 2);
        let (color, alpha) = filled[0].parts[0].fill.expect("fill first");
        assert_eq!(color, [0, 0, 255]);
        assert!((alpha - 0.5).abs() < 0.01);
    }

    #[test]
    fn rotation_is_applied_to_the_points() {
        let mut turned = shape(ShapeKind::Rectangle);
        turned.rot = 90.0;
        let out = draw(&[turned]);
        // A 100 x 50 box turned a quarter about its center is 50 wide and 100 tall, plus
        // the outline width.
        let b = out[0].bounds;
        assert!((b.width() - 53.0).abs() < 0.1, "{b:?}");
        assert!((b.height() - 103.0).abs() < 0.1, "{b:?}");
    }

    #[test]
    fn an_arrow_has_a_line_and_a_filled_head() {
        let out = draw(&[shape(ShapeKind::Arrow)]);
        let parts = &out[0].parts;
        assert!(parts.iter().any(|p| !p.closed && p.fill.is_none()));
        assert!(parts.iter().any(|p| p.closed && p.fill.is_some()));
    }
}
