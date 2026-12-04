//! Ink for the PDF: a stroke becomes a filled shape whose width follows pressure (docs/printing.md
//! section 4). The shape is the canvas's own triangle mesh (`notecraft_canvas::ink::tessellate`),
//! with every triangle wound the same way so one fill covers the stroke without holes where
//! triangles overlap.

use notecraft_canvas::ink::{tessellate, TessParams};
use notecraft_core::{InkTexture, InkTool, Stroke};

use super::display::{InkShape, Rect};

/// Strength of the highlighter over the page when the stroke's color has no alpha of its own
/// (the same value the canvas uses).
const HIGHLIGHT_ALPHA: f32 = 0.5;
/// Strength of a pencil stroke.
const PENCIL_ALPHA: f32 = 0.8;
/// Most triangles kept for all the ink of one page; the rest of a huge drawing is left out.
const MAX_TRIANGLES: usize = 3_000_000;

/// The shapes for `strokes`, in paint order. A stroke with no usable points is skipped.
pub fn shapes(strokes: &[Stroke]) -> Vec<InkShape> {
    let params = TessParams {
        cap_segments: 8,
        fringe: false,
        curve: true,
    };
    let mut out = Vec::new();
    let mut total = 0usize;
    for (src, stroke) in strokes.iter().enumerate() {
        if total >= MAX_TRIANGLES {
            break;
        }
        let mesh = tessellate(&stroke.points, stroke.width, params);
        if mesh.is_empty() {
            continue;
        }
        let mut triangles = Vec::with_capacity(mesh.triangle_count());
        let mut bounds: Option<Rect> = None;
        for tri in mesh.indices.chunks_exact(3) {
            let point = |i: Option<&u32>| {
                i.and_then(|i| mesh.positions.get(*i as usize))
                    .map(|p| (p.x, p.y))
            };
            let (Some(a), Some(mut b), Some(mut c)) =
                (point(tri.first()), point(tri.get(1)), point(tri.get(2)))
            else {
                continue;
            };
            // Wind every triangle the same way (the nonzero fill rule would cut a hole where
            // two triangles of opposite winding overlap).
            let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
            if !area.is_finite() || area == 0.0 {
                continue;
            }
            if area < 0.0 {
                std::mem::swap(&mut b, &mut c);
            }
            for p in [a, b, c] {
                let r = Rect::new(p.0, p.1, p.0, p.1);
                bounds = Some(bounds.map_or(r, |old| old.union(r)));
            }
            triangles.push([a, b, c]);
        }
        let Some(bounds) = bounds else {
            continue;
        };
        total += triangles.len();
        let [r, g, b, a] = stroke.color.0;
        let alpha = f32::from(a) / 255.0;
        let highlighter = stroke.tool == InkTool::Highlighter;
        let opacity = if highlighter {
            if a == u8::MAX {
                HIGHLIGHT_ALPHA
            } else {
                alpha
            }
        } else if stroke.texture == InkTexture::Pencil {
            alpha * PENCIL_ALPHA
        } else {
            alpha
        };
        // A textured pen has a look of its own on the canvas; on paper it is a plain stroke
        // in the color that stands for the texture.
        let color = if highlighter || stroke.texture.uses_color() {
            [r, g, b]
        } else {
            let s = stroke.texture.swatch().0;
            [s[0], s[1], s[2]]
        };
        out.push(InkShape {
            src,
            triangles,
            color,
            opacity,
            highlighter,
            bounds,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use notecraft_core::{InkColor, InkPoint};

    use super::*;

    fn stroke(tool: InkTool, color: InkColor) -> Stroke {
        Stroke {
            id: "s1".into(),
            tool,
            color,
            width: 4.0,
            texture: InkTexture::Plain,
            points: vec![
                InkPoint::new(10.0, 10.0, 0.5),
                InkPoint::new(60.0, 30.0, 1.0),
                InkPoint::new(120.0, 20.0, 0.2),
            ],
        }
    }

    #[test]
    fn a_stroke_becomes_consistently_wound_triangles() {
        let shapes = shapes(&[stroke(InkTool::Pen, InkColor::BLACK)]);
        assert_eq!(shapes.len(), 1);
        let shape = &shapes[0];
        assert!(!shape.triangles.is_empty());
        assert!(!shape.highlighter);
        assert_eq!(shape.opacity, 1.0);
        for [a, b, c] in &shape.triangles {
            let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
            assert!(area > 0.0);
        }
        assert!(shape.bounds.x0 < 10.0 && shape.bounds.x1 > 120.0);
    }

    #[test]
    fn the_highlighter_is_half_strength_unless_it_has_its_own_alpha() {
        let plain = shapes(&[stroke(InkTool::Highlighter, InkColor([255, 235, 59, 255]))]);
        assert!(plain[0].highlighter);
        assert_eq!(plain[0].opacity, HIGHLIGHT_ALPHA);
        let faint = shapes(&[stroke(InkTool::Highlighter, InkColor([255, 235, 59, 51]))]);
        assert!((faint[0].opacity - 0.2).abs() < 0.01);
    }

    #[test]
    fn a_stroke_without_points_is_skipped() {
        let mut empty = stroke(InkTool::Pen, InkColor::BLACK);
        empty.points.clear();
        assert!(shapes(&[empty]).is_empty());
    }
}
