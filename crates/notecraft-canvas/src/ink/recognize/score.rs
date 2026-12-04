//! How well a candidate shape matches a stroke: the distance between the stroke and the
//! shape's real outline (the same points the canvas paints), relative to the stroke's size.

use notecraft_core::geometry::distance_to_segment;
use notecraft_core::{Shape, Vec2};

use crate::shape;

use super::Trace;

/// The error (as a share of the stroke's diagonal) at which the confidence reaches 0.
const ZERO_AT: f32 = 0.07;
/// The share of outline points, the farthest from the stroke, left out: a stroke that stops
/// short of closing leaves a gap.
const TRIM: f32 = 0.12;

/// A confidence from an error that is a share of the diagonal.
pub(crate) fn confidence(error: f32) -> f32 {
    (1.0 - error / ZERO_AT).clamp(0.0, 1.0)
}

/// The outline of `shape` as segments (the parts that are not arrow heads).
fn segments(shape: &Shape) -> Vec<(Vec2, Vec2)> {
    let mut out = Vec::new();
    for path in shape::paths(shape) {
        if path.head {
            continue;
        }
        for pair in path.points.windows(2) {
            if let [a, b] = pair {
                out.push((*a, *b));
            }
        }
        if path.closed {
            if let (Some(first), Some(last)) = (path.points.first(), path.points.last()) {
                out.push((*last, *first));
            }
        }
    }
    out
}

fn nearest(p: Vec2, segs: &[(Vec2, Vec2)]) -> f32 {
    segs.iter()
        .map(|(a, b)| distance_to_segment(p, *a, *b))
        .fold(f32::INFINITY, f32::min)
}

fn rms(values: &[f32]) -> f32 {
    if values.is_empty() {
        return f32::INFINITY;
    }
    (values.iter().map(|v| v * v).sum::<f32>() / values.len() as f32).sqrt()
}

/// The error of `shape` against the stroke, as a share of the stroke's diagonal: the larger of
/// how far the stroke strays from the outline, and how far the outline strays from the stroke
/// (with the worst [`TRIM`] of the outline left out).
pub(crate) fn error(shape: &Shape, trace: &Trace) -> f32 {
    error_segments(&segments(shape), trace)
}

/// The segments of a closed polygon with these corners.
pub(crate) fn ring_segments(corners: &[Vec2]) -> Vec<(Vec2, Vec2)> {
    let n = corners.len();
    (0..n)
        .filter_map(|i| Some((*corners.get(i)?, *corners.get((i + 1) % n)?)))
        .collect()
}

/// [`error`] for any outline given as segments (a polygon, or a figure that is not a shape's
/// outline, such as the five chords of a star drawn in one stroke).
pub(crate) fn error_segments(segs: &[(Vec2, Vec2)], trace: &Trace) -> f32 {
    if segs.is_empty() || trace.diag <= f32::EPSILON {
        return f32::INFINITY;
    }
    let from_stroke: Vec<f32> = trace.pts.iter().map(|p| nearest(*p, segs)).collect();
    // Points along the outline, about every 1/48 of the stroke's diagonal.
    let spacing = (trace.diag / 48.0).max(0.5);
    let mut from_outline = Vec::new();
    for (a, b) in segs {
        let count = ((a.distance(*b) / spacing).ceil() as usize).clamp(1, 64);
        for k in 0..count {
            let p = *a + (*b - *a) * (k as f32 / count as f32);
            let d = trace
                .pts
                .windows(2)
                .filter_map(|pair| match pair {
                    [s, e] => Some(distance_to_segment(p, *s, *e)),
                    _ => None,
                })
                .fold(f32::INFINITY, f32::min);
            from_outline.push(d);
        }
    }
    from_outline.sort_by(f32::total_cmp);
    let keep = ((from_outline.len() as f32) * (1.0 - TRIM)).ceil() as usize;
    from_outline.truncate(keep.max(1));
    rms(&from_stroke).max(rms(&from_outline)) / trace.diag
}
