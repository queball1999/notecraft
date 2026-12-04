//! Inline SVG and data URIs for the HTML export: note tag icons, ink, shapes, and base64.
//!
//! Tag icons reuse the display-list items of the PDF export (`tags::icon_items`), so the two
//! formats draw the same flat icons. Shapes reuse the canvas geometry through
//! `shapes::draw`. Ink is one filled outline path per stroke, built from the same width
//! function (`width_at`) and smoothed centerline as the canvas mesh the PDF writes.

use std::fmt::Write;

use notecraft_canvas::ink::tessellate::smooth_centerline;
use notecraft_canvas::ink::width_at;
use notecraft_core::{InkTool, Shape, Stroke};
use notecraft_markdown::TagIcon;

use super::display::{Item, Rect, Rgb, ShapeDraw};
use super::{shapes, tags};

/// The highlighter's strength when its color has no alpha of its own (same as the canvas).
const HIGHLIGHT_ALPHA: f32 = 0.5;
/// Room kept around the content of the ink overlay, in page units.
const OVERLAY_PAD: f32 = 24.0;

/// A number for an attribute: at most two decimals, no trailing zeros, finite.
pub fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".to_owned();
    }
    let text = format!("{v:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// `#rrggbb`.
pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Standard base64 with padding.
pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk.first().copied().unwrap_or(0),
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let at = |shift: u32| {
            char::from(
                ABC.get(((n >> shift) & 63) as usize)
                    .copied()
                    .unwrap_or(b'A'),
            )
        };
        out.push(at(18));
        out.push(at(12));
        out.push(if chunk.len() > 1 { at(6) } else { '=' });
        out.push(if chunk.len() > 2 { at(0) } else { '=' });
    }
    out
}

/// One display-list item as an SVG element. Items the icons do not use are skipped.
fn item(item: &Item, out: &mut String) {
    match item {
        Item::Fill { rect, color } => {
            let _ = write!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
                num(rect.x0),
                num(rect.y0),
                num(rect.width()),
                num(rect.height()),
                hex(*color)
            );
        }
        Item::RoundFill {
            rect,
            color,
            radius,
        } => {
            let _ = write!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\"/>",
                num(rect.x0),
                num(rect.y0),
                num(rect.width()),
                num(rect.height()),
                num(*radius),
                hex(*color)
            );
        }
        Item::Frame {
            rect,
            color,
            width,
            radius,
        } => {
            let h = width / 2.0;
            let _ = write!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>",
                num(rect.x0 + h),
                num(rect.y0 + h),
                num((rect.width() - width).max(0.0)),
                num((rect.height() - width).max(0.0)),
                num(*radius),
                hex(*color),
                num(*width)
            );
        }
        Item::Line {
            from,
            to,
            color,
            width,
        } => {
            let _ = write!(
                out,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                num(from.0),
                num(from.1),
                num(to.0),
                num(to.1),
                hex(*color),
                num(*width)
            );
        }
        Item::Disc {
            center,
            radius,
            color,
        } => {
            let _ = write!(
                out,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"/>",
                num(center.0),
                num(center.1),
                num(*radius),
                hex(*color)
            );
        }
        Item::Poly {
            points,
            closed,
            fill,
            stroke,
        } => {
            let pts: Vec<String> = points
                .iter()
                .map(|p| format!("{},{}", num(p.0), num(p.1)))
                .collect();
            let tag = if *closed || fill.is_some() {
                "polygon"
            } else {
                "polyline"
            };
            let _ = write!(
                out,
                "<{tag} points=\"{}\" fill=\"{}\"",
                pts.join(" "),
                fill.map_or_else(|| "none".to_owned(), hex)
            );
            if let Some((color, width)) = stroke {
                let _ = write!(
                    out,
                    " stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"",
                    hex(*color),
                    num(*width)
                );
            }
            out.push_str("/>");
        }
        Item::Text(_) | Item::Image { .. } | Item::Link { .. } => {}
    }
}

/// A note tag icon of `color` (0xRRGGBB) as an inline `<svg>` element, 16 units square.
pub fn tag_icon(icon: TagIcon, color: u32) -> String {
    let mut items = Vec::new();
    tags::icon_items(
        Rect::from_size(0.0, 0.0, 16.0, 16.0),
        icon,
        color,
        &mut items,
    );
    let mut out = String::from(
        "<svg class=\"tag\" xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" viewBox=\"0 0 16 16\" aria-hidden=\"true\">",
    );
    for it in &items {
        item(it, &mut out);
    }
    out.push_str("</svg>");
    out
}

fn shape_group(shape: &ShapeDraw, out: &mut String) {
    out.push_str("<g>");
    for part in &shape.parts {
        let mut d = String::new();
        for (i, p) in part.points.iter().enumerate() {
            let _ = write!(
                d,
                "{}{} {}",
                if i == 0 { "M" } else { "L" },
                num(p.0),
                num(p.1)
            );
        }
        if part.closed {
            d.push('Z');
        }
        let _ = write!(out, "<path d=\"{d}\"");
        match part.fill {
            Some((c, o)) => {
                let _ = write!(out, " fill=\"{}\"", hex(c));
                if o < 1.0 {
                    let _ = write!(out, " fill-opacity=\"{}\"", num(o));
                }
            }
            None => out.push_str(" fill=\"none\""),
        }
        if let Some((c, w, o)) = part.stroke {
            let _ = write!(
                out,
                " stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"",
                hex(c),
                num(w)
            );
            if o < 1.0 {
                let _ = write!(out, " stroke-opacity=\"{}\"", num(o));
            }
        }
        out.push_str("/>");
    }
    out.push_str("</g>");
}

/// The color a stroke is drawn in and its opacity.
fn stroke_look(stroke: &Stroke) -> (Rgb, f32, bool) {
    let [r, g, b, a] = stroke.color.0;
    let alpha = f32::from(a) / 255.0;
    let highlighter = stroke.tool == InkTool::Highlighter;
    let opacity = if highlighter {
        if a == u8::MAX {
            HIGHLIGHT_ALPHA
        } else {
            alpha
        }
    } else {
        alpha
    };
    let color = if highlighter || stroke.texture.uses_color() {
        [r, g, b]
    } else {
        let s = stroke.texture.swatch().0;
        [s[0], s[1], s[2]]
    };
    (color, opacity, highlighter)
}

/// A turn sharper than this (cosine of the angle between segments) gets a round join, as in
/// the canvas's tessellation.
const JOIN_COS: f32 = 0.85;
/// The outline's offset at a bend is stretched by at most this factor (as on the canvas).
const MAX_MITER: f32 = 2.0;
/// Centerline points closer than this to the previous one are skipped.
const MIN_STEP: f32 = 0.2;

fn unit(v: (f32, f32)) -> (f32, f32) {
    let len = v.0.hypot(v.1);
    if len > 1.0e-6 && len.is_finite() {
        (v.0 / len, v.1 / len)
    } else {
        (0.0, 0.0)
    }
}

/// The outline of a stroke as one closed path, `None` for a stroke with no usable point. The
/// half width at every point is `width_at(width, pressure) / 2`, the function the canvas mesh
/// (and so the PDF) uses, along the same smoothed centerline; the ends are round caps and a
/// sharp turn gets a round join disc. One subpath for the ribbon plus one per join, all wound
/// the same way so the nonzero fill leaves no hole.
fn outline_path(stroke: &Stroke) -> Option<String> {
    let mut nodes: Vec<((f32, f32), f32)> = Vec::new();
    for p in smooth_centerline(&stroke.points) {
        if !(p.x.is_finite() && p.y.is_finite()) {
            continue;
        }
        let r = width_at(stroke.width, p.pressure) / 2.0;
        match nodes.last_mut() {
            Some(last) if (last.0 .0 - p.x).hypot(last.0 .1 - p.y) < MIN_STEP => {
                last.1 = last.1.max(r);
            }
            _ => nodes.push(((p.x, p.y), r)),
        }
    }
    let first = *nodes.first()?;
    let mut d = String::new();
    let circle = |d: &mut String, c: (f32, f32), r: f32, sweep: u8| {
        let r = r.max(0.05);
        let _ = write!(
            d,
            "M{} {}A{r} {r} 0 1 {sweep} {} {}A{r} {r} 0 1 {sweep} {} {}Z",
            num(c.0 + r),
            num(c.1),
            num(c.0 - r),
            num(c.1),
            num(c.0 + r),
            num(c.1),
            r = num(r),
        );
    };
    if nodes.len() == 1 {
        circle(&mut d, first.0, first.1, 1);
        return Some(d);
    }
    let dirs: Vec<(f32, f32)> = nodes
        .windows(2)
        .map(|w| match w {
            [a, b] => unit((b.0 .0 - a.0 .0, b.0 .1 - a.0 .1)),
            _ => (0.0, 0.0),
        })
        .collect();
    let dir_at = |i: usize| dirs.get(i).copied().unwrap_or((0.0, 0.0));
    let perp = |v: (f32, f32)| (v.1, -v.0);
    let mut left = Vec::with_capacity(nodes.len());
    let mut right = Vec::with_capacity(nodes.len());
    let mut joins = Vec::new();
    for (i, (pos, r)) in nodes.iter().enumerate() {
        let offset = if i == 0 {
            perp(dir_at(0))
        } else if i + 1 == nodes.len() {
            perp(dir_at(i - 1))
        } else {
            let (a, b) = (dir_at(i - 1), dir_at(i));
            let n = unit((perp(a).0 + perp(b).0, perp(a).1 + perp(b).1));
            let cos_half = (n.0 * perp(a).0 + n.1 * perp(a).1).max(1.0 / MAX_MITER);
            if a.0 * b.0 + a.1 * b.1 < JOIN_COS {
                joins.push((*pos, *r));
            }
            (n.0 / cos_half, n.1 / cos_half)
        };
        left.push((pos.0 + offset.0 * r, pos.1 + offset.1 * r));
        right.push((pos.0 - offset.0 * r, pos.1 - offset.1 * r));
    }
    // Orientation of the outline (positive area is the positive angle direction in SVG's
    // y-down space): the caps and join discs are swept the same way.
    let cap_sweep = |center: (f32, f32), from: (f32, f32), forward: (f32, f32)| -> u8 {
        let a = (from.0 - center.0, from.1 - center.1);
        u8::from(a.0 * forward.1 - a.1 * forward.0 > 0.0)
    };
    let (Some(last_node), Some(&last_left), Some(&last_right)) =
        (nodes.last(), left.last(), right.last())
    else {
        return None;
    };
    let (&first_left, &first_right) = (left.first()?, right.first()?);
    let end_dir = dir_at(dirs.len().saturating_sub(1));
    let start_dir = dir_at(0);
    let end_c = last_node.0;
    let end_r = last_node.1.max(0.05);
    let start_c = first.0;
    let start_r = first.1.max(0.05);
    let end_front = (end_c.0 + end_dir.0 * end_r, end_c.1 + end_dir.1 * end_r);
    let start_front = (
        start_c.0 - start_dir.0 * start_r,
        start_c.1 - start_dir.1 * start_r,
    );
    let end_sweep = cap_sweep(end_c, last_left, end_front);
    let start_sweep = cap_sweep(start_c, first_right, start_front);
    for (i, p) in left.iter().enumerate() {
        let _ = write!(
            d,
            "{}{} {}",
            if i == 0 { "M" } else { "L" },
            num(p.0),
            num(p.1)
        );
    }
    let _ = write!(
        d,
        "A{r} {r} 0 0 {end_sweep} {} {}",
        num(last_right.0),
        num(last_right.1),
        r = num(end_r)
    );
    for p in right.iter().rev().skip(1) {
        let _ = write!(d, "L{} {}", num(p.0), num(p.1));
    }
    let _ = write!(
        d,
        "A{r} {r} 0 0 {start_sweep} {} {}Z",
        num(first_left.0),
        num(first_left.1),
        r = num(start_r)
    );
    // Round joins at sharp turns, wound like the ribbon (the cap sweep says which way that is).
    for (pos, r) in joins {
        circle(&mut d, pos, r, end_sweep);
    }
    Some(d)
}

fn stroke_group(stroke: &Stroke, out: &mut String) {
    let Some(d) = outline_path(stroke) else {
        return;
    };
    let (color, opacity, highlighter) = stroke_look(stroke);
    let mut style = String::new();
    if opacity < 1.0 {
        let _ = write!(style, " opacity=\"{}\"", num(opacity));
    }
    if highlighter {
        style.push_str(" style=\"mix-blend-mode:multiply\"");
    }
    let _ = write!(out, "<path d=\"{d}\" fill=\"{}\"{style}/>", hex(color));
}

/// The ink and shapes of a page as one inline `<svg>` laid over the page, or `None` when the
/// page has neither. The second value is the width and height the overlay covers, in page
/// units.
pub fn overlay(strokes: &[Stroke], shape_list: &[Shape]) -> Option<(String, f32, f32)> {
    let drawn = shapes::draw(shape_list);
    let (w, h) = overlay_extent(strokes, &drawn)?;
    let mut out = overlay_open(w, h, None);
    for s in &drawn {
        shape_group(s, &mut out);
    }
    // The canvas paints highlighter ink first, then the pens.
    for s in strokes.iter().filter(|s| s.tool == InkTool::Highlighter) {
        stroke_group(s, &mut out);
    }
    for s in strokes.iter().filter(|s| s.tool != InkTool::Highlighter) {
        stroke_group(s, &mut out);
    }
    out.push_str("</svg>");
    Some((out, w, h))
}

/// [`overlay`] for a page with its own paint order: one `<svg>` per run of shapes or ink in
/// `layers` (each with its `z-index`, the rank given beside it), so a note or a picture can sit
/// between them. The size is the same as [`overlay`]'s.
pub fn overlay_layers(
    strokes: &[Stroke],
    shape_list: &[Shape],
    layers: &[(&super::order::Layer, usize)],
) -> Option<(String, f32, f32)> {
    use super::order::Layer;
    let drawn = shapes::draw(shape_list);
    let (w, h) = overlay_extent(strokes, &drawn)?;
    let mut out = String::new();
    for (layer, rank) in layers {
        match layer {
            Layer::Layout(_) => {}
            Layer::Shapes(srcs) => {
                let mut svg = overlay_open(w, h, Some(*rank));
                for src in srcs {
                    if let Some(s) = drawn.iter().find(|d| d.src == *src) {
                        shape_group(s, &mut svg);
                    }
                }
                svg.push_str("</svg>");
                out.push_str(&svg);
            }
            Layer::Ink(srcs) => {
                let mut svg = overlay_open(w, h, Some(*rank));
                let picked: Vec<&Stroke> = srcs.iter().filter_map(|i| strokes.get(*i)).collect();
                for s in picked.iter().filter(|s| s.tool == InkTool::Highlighter) {
                    stroke_group(s, &mut svg);
                }
                for s in picked.iter().filter(|s| s.tool != InkTool::Highlighter) {
                    stroke_group(s, &mut svg);
                }
                svg.push_str("</svg>");
                out.push_str(&svg);
            }
        }
    }
    Some((out, w, h))
}

/// The opening tag of an overlay `<svg>`, with a `z-index` when the page has its own order.
fn overlay_open(w: f32, h: f32, rank: Option<usize>) -> String {
    let style = rank.map_or_else(String::new, |r| format!(" style=\"z-index:{r}\""));
    format!(
        "<svg class=\"ink\" xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"{style} aria-label=\"Ink and shapes\">",
        w = num(w),
        h = num(h)
    )
}

/// The width and height the overlay covers, or `None` when there is nothing to draw.
fn overlay_extent(strokes: &[Stroke], drawn: &[super::display::ShapeDraw]) -> Option<(f32, f32)> {
    let mut max_x = 0.0f32;
    let mut max_y = 0.0f32;
    let mut any = false;
    for s in drawn {
        max_x = max_x.max(s.bounds.x1);
        max_y = max_y.max(s.bounds.y1);
        any = true;
    }
    for s in strokes {
        for p in &s.points {
            if p.x.is_finite() && p.y.is_finite() {
                max_x = max_x.max(p.x + s.width);
                max_y = max_y.max(p.y + s.width);
                any = true;
            }
        }
    }
    if !any {
        return None;
    }
    Some((max_x.max(1.0) + OVERLAY_PAD, max_y.max(1.0) + OVERLAY_PAD))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard_alphabet() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn numbers_are_short_and_finite() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(1.256), "1.26");
        assert_eq!(num(-0.001), "0");
        assert_eq!(num(f32::NAN), "0");
    }
}
