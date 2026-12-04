//! Ink for the PDF: a stroke becomes a filled shape whose width follows pressure (docs/printing.md
//! section 4). The shape is the canvas's own triangle mesh (`notecraft_canvas::ink::tessellate`),
//! with every triangle wound the same way so one fill covers the stroke without holes where
//! triangles overlap.
//!
//! A textured pen (rainbow, galaxy, lava, ocean, the metals, the pencil; docs/architecture.md
//! section 10.3a) also carries its texture as pixels: each triangle of the mesh is filled with
//! the texture sampled at the same coordinates the canvas uses, and the writer clips that
//! picture to the stroke shape.

use std::collections::HashMap;
use std::sync::Arc;

use notecraft_canvas::ink::texture::{self, Anchor, TextureImage};
use notecraft_canvas::ink::{tessellate, StrokeMesh, TessParams};
use notecraft_core::{InkTexture, InkTool, Stroke, Vec2};

use super::display::{Bitmap, InkFill, InkShape, Rect};

/// Strength of the highlighter over the page when the stroke's color has no alpha of its own
/// (the same value the canvas uses).
const HIGHLIGHT_ALPHA: f32 = 0.5;
/// Strength of a pencil stroke.
const PENCIL_ALPHA: f32 = 0.8;
/// Most triangles kept for all the ink of one page; the rest of a huge drawing is left out.
const MAX_TRIANGLES: usize = 3_000_000;
/// Pixels per page unit of a textured stroke's picture (2 is 192 dots per inch).
const TEXTURE_SCALE: f32 = 2.0;
/// Most pixels in the picture of one textured stroke.
const MAX_STROKE_PIXELS: usize = 1_500_000;
/// Most pixels in the pictures of all the textured strokes of one page; later strokes are
/// drawn plain in the texture's swatch color.
const MAX_PAGE_PIXELS: usize = 12_000_000;

/// The shapes for `strokes`, in paint order. A stroke with no usable points is skipped. With
/// `textured` a textured pen carries its texture as pixels; without it (the print preview) it is
/// a plain stroke in the texture's swatch color.
pub fn shapes(strokes: &[Stroke], textured: bool) -> Vec<InkShape> {
    let params = TessParams {
        cap_segments: 8,
        fringe: false,
        curve: true,
    };
    let mut out = Vec::new();
    let mut total = 0usize;
    let mut pixels_left = MAX_PAGE_PIXELS;
    let mut images: HashMap<InkTexture, Option<TextureImage>> = HashMap::new();
    for stroke in strokes {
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
        // The color of the plain stroke: the stroke's own, or the one that stands for the
        // texture when the pixels are not drawn.
        let color = if highlighter || stroke.texture.uses_color() {
            [r, g, b]
        } else {
            let s = stroke.texture.swatch().0;
            [s[0], s[1], s[2]]
        };
        let fill = if textured && !highlighter && stroke.texture != InkTexture::Plain {
            images
                .entry(stroke.texture)
                .or_insert_with(|| texture::image(stroke.texture))
                .as_ref()
                .and_then(|image| render_texture(stroke, &mesh, image, bounds, pixels_left))
        } else {
            None
        };
        if let Some(fill) = &fill {
            let used = fill.bitmap.width as usize * fill.bitmap.height as usize;
            pixels_left = pixels_left.saturating_sub(used);
        }
        out.push(InkShape {
            triangles,
            color,
            opacity,
            highlighter,
            bounds,
            texture: fill,
        });
    }
    out
}

/// The texture of a stroke drawn into pixels over `bounds`: every triangle of the mesh is filled
/// with the texture sampled at the coordinates the canvas gives its vertices (`texture::uv`),
/// so the picture is the on-screen look. `None` when the picture would pass the pixel budget.
/// The pixels just outside the stroke repeat the edge, and the writer clips to the stroke
/// shape, so the edge stays smooth. The opacity of the stroke (and the pencil's strength) is in
/// the alpha of the pixels.
fn render_texture(
    stroke: &Stroke,
    mesh: &StrokeMesh,
    image: &TextureImage,
    bounds: Rect,
    pixels_left: usize,
) -> Option<InkFill> {
    let spec = texture::spec(stroke.texture)?;
    let rect = Rect::new(
        bounds.x0.floor() - 1.0,
        bounds.y0.floor() - 1.0,
        bounds.x1.ceil() + 1.0,
        bounds.y1.ceil() + 1.0,
    );
    let width = (rect.width() * TEXTURE_SCALE).ceil();
    let height = (rect.height() * TEXTURE_SCALE).ceil();
    if !(width.is_finite() && height.is_finite()) || width < 1.0 || height < 1.0 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    let count = w.checked_mul(h)?;
    if count > MAX_STROKE_PIXELS.min(pixels_left) {
        return None;
    }
    let [r, g, b, a] = stroke.color.0;
    let strength = f32::from(a) / 255.0
        * if stroke.texture == InkTexture::Pencil {
            PENCIL_ALPHA
        } else {
            1.0
        };
    let tint = spec.tinted.then_some([r, g, b]);
    let mut rgba = vec![0u8; count * 4];
    let to_pixel = |p: Vec2| {
        (
            (p.x - rect.x0) * TEXTURE_SCALE,
            (p.y - rect.y0) * TEXTURE_SCALE,
        )
    };
    for tri in mesh.indices.chunks_exact(3) {
        let vertex = |i: Option<&u32>| -> Option<(Vec2, f32, f32)> {
            let i = *i? as usize;
            Some((
                *mesh.positions.get(i)?,
                *mesh.along.get(i)?,
                *mesh.across.get(i)?,
            ))
        };
        let (Some(v0), Some(v1), Some(v2)) =
            (vertex(tri.first()), vertex(tri.get(1)), vertex(tri.get(2)))
        else {
            continue;
        };
        let (p0, p1, p2) = (to_pixel(v0.0), to_pixel(v1.0), to_pixel(v2.0));
        let area = (p1.0 - p0.0) * (p2.1 - p0.1) - (p2.0 - p0.0) * (p1.1 - p0.1);
        if !area.is_finite() || area.abs() < 1.0e-6 {
            continue;
        }
        // Slack of a pixel so neighboring triangles leave no seams.
        let slack = 1.0_f32;
        let x_min = (p0.0.min(p1.0).min(p2.0) - slack).floor().max(0.0) as usize;
        let x_max = ((p0.0.max(p1.0).max(p2.0) + slack).ceil().max(0.0) as usize).min(w);
        let y_min = (p0.1.min(p1.1).min(p2.1) - slack).floor().max(0.0) as usize;
        let y_max = ((p0.1.max(p1.1).max(p2.1) + slack).ceil().max(0.0) as usize).min(h);
        let edge = |a: (f32, f32), b: (f32, f32), x: f32, y: f32| {
            (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)
        };
        let sign = area.signum();
        let lengths = [
            (p1.0 - p2.0).hypot(p1.1 - p2.1),
            (p2.0 - p0.0).hypot(p2.1 - p0.1),
            (p0.0 - p1.0).hypot(p0.1 - p1.1),
        ];
        for y in y_min..y_max {
            for x in x_min..x_max {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let e0 = edge(p1, p2, cx, cy) * sign;
                let e1 = edge(p2, p0, cx, cy) * sign;
                let e2 = edge(p0, p1, cx, cy) * sign;
                if e0 < -slack * lengths[0] || e1 < -slack * lengths[1] || e2 < -slack * lengths[2]
                {
                    continue;
                }
                // Barycentric weights, clamped so a pixel in the slack reads the edge.
                let total = area.abs();
                let (l0, l1, l2) = (
                    (e0 / total).max(0.0),
                    (e1 / total).max(0.0),
                    (e2 / total).max(0.0),
                );
                let sum = (l0 + l1 + l2).max(1.0e-9);
                let (l0, l1, l2) = (l0 / sum, l1 / sum, l2 / sum);
                let along = v0.1 * l0 + v1.1 * l1 + v2.1 * l2;
                let across = v0.2 * l0 + v1.2 * l1 + v2.2 * l2;
                let pos = v0.0 * l0 + v1.0 * l1 + v2.0 * l2;
                let [u, v] = texture::uv(stroke.texture, stroke.width, along, across, pos);
                let texel = sample(image, spec.anchor, u, v);
                let alpha = (texel[3] / 255.0 * strength).clamp(0.0, 1.0);
                let color = match tint {
                    Some(c) => [f32::from(c[0]), f32::from(c[1]), f32::from(c[2])],
                    None => [texel[0], texel[1], texel[2]],
                };
                let at = (y * w + x) * 4;
                if let Some(px) = rgba.get_mut(at..at + 4) {
                    px[0] = color[0].round().clamp(0.0, 255.0) as u8;
                    px[1] = color[1].round().clamp(0.0, 255.0) as u8;
                    px[2] = color[2].round().clamp(0.0, 255.0) as u8;
                    px[3] = (alpha * 255.0).round() as u8;
                }
            }
        }
    }
    Some(InkFill {
        bitmap: Bitmap {
            width: w as u32,
            height: h as u32,
            rgba: Arc::new(rgba),
            original: None,
        },
        rect,
    })
}

/// The texture image at `(u, v)` with bilinear filtering: it wraps along `u` (and across `v`
/// for a page texture) and stops at the edge across a stroke texture. Channels are 0 to 255.
fn sample(image: &TextureImage, anchor: Anchor, u: f32, v: f32) -> [f32; 4] {
    let (w, h) = (image.width.max(1), image.height.max(1));
    let clean = |t: f32| if t.is_finite() { t } else { 0.0 };
    let x = clean(u) * w as f32 - 0.5;
    let y = clean(v) * h as f32 - 0.5;
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let wrap = |i: f32, n: usize| (i as i64).rem_euclid(n as i64) as usize;
    let fetch = |ix: f32, iy: f32| -> [f32; 4] {
        let px = wrap(ix, w);
        let py = match anchor {
            Anchor::Page => wrap(iy, h),
            Anchor::Stroke => iy.clamp(0.0, (h - 1) as f32) as usize,
        };
        let at = (py * w + px) * 4;
        match image.rgba.get(at..at + 4) {
            Some(t) => [
                f32::from(t[0]),
                f32::from(t[1]),
                f32::from(t[2]),
                f32::from(t[3]),
            ],
            None => [0.0; 4],
        }
    };
    let (a, b, c, d) = (
        fetch(x0, y0),
        fetch(x0 + 1.0, y0),
        fetch(x0, y0 + 1.0),
        fetch(x0 + 1.0, y0 + 1.0),
    );
    let mut out = [0.0; 4];
    for (k, slot) in out.iter_mut().enumerate() {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bottom = c[k] + (d[k] - c[k]) * fx;
        *slot = top + (bottom - top) * fy;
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
        let shapes = shapes(&[stroke(InkTool::Pen, InkColor::BLACK)], true);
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
        let plain = shapes(
            &[stroke(InkTool::Highlighter, InkColor([255, 235, 59, 255]))],
            true,
        );
        assert!(plain[0].highlighter);
        assert_eq!(plain[0].opacity, HIGHLIGHT_ALPHA);
        let faint = shapes(
            &[stroke(InkTool::Highlighter, InkColor([255, 235, 59, 51]))],
            true,
        );
        assert!((faint[0].opacity - 0.2).abs() < 0.01);
    }

    #[test]
    fn a_textured_pen_carries_its_texture_as_pixels() {
        let mut rainbow = stroke(InkTool::Pen, InkColor::BLACK);
        rainbow.texture = InkTexture::Rainbow;
        rainbow.width = 12.0;
        let drawn = shapes(&[rainbow.clone()], true);
        let fill = drawn[0].texture.as_ref().expect("a texture fill");
        assert_eq!(
            fill.bitmap.rgba.len(),
            fill.bitmap.width as usize * fill.bitmap.height as usize * 4
        );
        // Hues differ along the stroke: many distinct opaque colors.
        let mut colors: Vec<[u8; 3]> = fill
            .bitmap
            .rgba
            .chunks_exact(4)
            .filter(|p| p[3] == 255)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        colors.sort_unstable();
        colors.dedup();
        assert!(colors.len() > 20, "{} colors", colors.len());
        // Without textures (the preview) and for plain pens there is no fill.
        assert!(shapes(&[rainbow], false)[0].texture.is_none());
        assert!(
            shapes(&[stroke(InkTool::Pen, InkColor::BLACK)], true)[0]
                .texture
                .is_none()
        );
    }

    #[test]
    fn the_pencil_is_the_stroke_color_with_a_grainy_alpha() {
        let mut pencil = stroke(InkTool::Pen, InkColor([20, 40, 200, 255]));
        pencil.texture = InkTexture::Pencil;
        pencil.width = 10.0;
        let drawn = shapes(&[pencil], true);
        let fill = drawn[0].texture.as_ref().expect("a texture fill");
        let covered: Vec<&[u8]> = fill
            .bitmap
            .rgba
            .chunks_exact(4)
            .filter(|p| p[3] > 0)
            .collect();
        assert!(!covered.is_empty());
        assert!(covered.iter().all(|p| p[..3] == [20, 40, 200]));
        let mut alphas: Vec<u8> = covered.iter().map(|p| p[3]).collect();
        alphas.sort_unstable();
        alphas.dedup();
        assert!(alphas.len() > 5, "grain should vary");
    }

    #[test]
    fn a_huge_textured_stroke_falls_back_to_a_plain_color() {
        let mut big = stroke(InkTool::Pen, InkColor::BLACK);
        big.texture = InkTexture::Lava;
        big.points = vec![
            InkPoint::new(0.0, 0.0, 1.0),
            InkPoint::new(5000.0, 5000.0, 1.0),
        ];
        let drawn = shapes(&[big], true);
        assert!(drawn[0].texture.is_none());
        assert!(!drawn[0].triangles.is_empty());
    }

    #[test]
    fn a_stroke_without_points_is_skipped() {
        let mut empty = stroke(InkTool::Pen, InkColor::BLACK);
        empty.points.clear();
        assert!(shapes(&[empty], true).is_empty());
    }
}
