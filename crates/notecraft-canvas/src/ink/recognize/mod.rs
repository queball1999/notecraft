//! Ink to Shape: a geometric recognizer that decides whether a finished pen stroke was meant
//! as a shape (PR 3.2, docs/architecture.md section 10.5).
//!
//! The recognizer is bounded and dependency-free. A stroke is resampled to [`SAMPLES`] evenly
//! spaced points, so the cost never depends on how many points the pen reported, and then
//! tried against the fits in a fixed order: line, arrow (a shaft with a barb on each side of
//! its tip, at one end or both), ellipse (the RMS of the normalized radius), and a polygon of
//! at most [`MAX_CORNERS`] corners found with Ramer-Douglas-Peucker, with crowded and
//! near-straight corners merged. Rectangles and ellipses may be turned. Every fit ends in a
//! confidence from 0 to 1, from how far the stroke strays from the shape that would replace
//! it, relative to the size of the stroke; a stroke is converted only when the confidence is
//! at least the threshold, and a stroke under [`MIN_SIZE`] stays ink.

mod fits;
mod more;
mod poly;
mod score;
#[cfg(test)]
mod tests;

use notecraft_core::{InkColor, InkPoint, Shape, ShapeKind, Vec2};

/// A stroke whose box has a diagonal under this many page units stays ink: handwriting, dots,
/// and small marks are not shapes.
pub const MIN_SIZE: f32 = 48.0;
/// The confidence a stroke needs to become a shape.
pub const THRESHOLD: f32 = 0.6;
/// Most corners a polygon may have.
pub const MAX_CORNERS: usize = 8;
/// How much more sure a rounded rectangle must be than a rectangle to win.
const ROUNDED_MARGIN: f32 = 0.04;
/// Points the stroke is resampled to.
pub(crate) const SAMPLES: usize = 128;

/// What a stroke was recognized as: the shape's kind and box (the same fields as
/// [`Shape`]), and how sure the recognizer is.
#[derive(Clone, Debug, PartialEq)]
pub struct Recognition {
    pub kind: ShapeKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Degrees clockwise about the center of the box.
    pub rot: f32,
    /// From 0 to 1; 1 is a perfect match.
    pub confidence: f32,
}

impl Recognition {
    /// The shape this stands for, in `stroke` color and `width` page units, with no fill.
    pub fn to_shape(&self, id: impl Into<String>, stroke: InkColor, width: f32) -> Shape {
        Shape {
            id: id.into(),
            kind: self.kind,
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
            rot: self.rot,
            stroke,
            width,
            fill: None,
        }
        .bounded()
    }
}

/// A stroke resampled to evenly spaced points, with its measures.
pub(crate) struct Trace {
    pub pts: Vec<Vec2>,
    /// Path length.
    pub length: f32,
    /// Diagonal of the bounding box.
    pub diag: f32,
}

impl Trace {
    pub fn first(&self) -> Vec2 {
        self.pts.first().copied().unwrap_or(Vec2::ZERO)
    }

    pub fn last(&self) -> Vec2 {
        self.pts.last().copied().unwrap_or(Vec2::ZERO)
    }

    /// The distance between the ends, as a share of the path length.
    pub fn gap(&self) -> f32 {
        self.first().distance(self.last()) / self.length.max(f32::EPSILON)
    }
}

/// Resample `points` to [`SAMPLES`] points evenly spaced along the path. `None` when the
/// stroke is too small, too short, or has too few usable points.
fn trace(points: &[InkPoint]) -> Option<Trace> {
    let mut path: Vec<Vec2> = Vec::new();
    for p in points {
        let v = p.pos();
        if !v.is_finite() {
            continue;
        }
        if path.last().is_none_or(|last| last.distance(v) > 1e-3) {
            path.push(v);
        }
    }
    if path.len() < 2 {
        return None;
    }
    let (mut min, mut max) = (*path.first()?, *path.first()?);
    let mut length = 0.0_f32;
    for pair in path.windows(2) {
        if let [a, b] = pair {
            length += a.distance(*b);
        }
    }
    for p in &path {
        min = Vec2::new(min.x.min(p.x), min.y.min(p.y));
        max = Vec2::new(max.x.max(p.x), max.y.max(p.y));
    }
    let diag = min.distance(max);
    if !length.is_finite() || diag < MIN_SIZE || length < MIN_SIZE * 1.2 {
        return None;
    }
    let step = length / (SAMPLES - 1) as f32;
    let mut pts = Vec::with_capacity(SAMPLES);
    pts.push(*path.first()?);
    let mut carried = 0.0_f32;
    let mut wanted = step;
    for pair in path.windows(2) {
        let [a, b] = pair else { continue };
        let seg = a.distance(*b);
        while carried + seg >= wanted && pts.len() < SAMPLES - 1 {
            let t = (wanted - carried) / seg.max(f32::EPSILON);
            pts.push(*a + (*b - *a) * t);
            wanted += step;
        }
        carried += seg;
    }
    pts.push(*path.last()?);
    (pts.len() >= SAMPLES / 2).then_some(Trace { pts, length, diag })
}

/// Recognize `points` as a shape, if the confidence reaches [`THRESHOLD`].
pub fn recognize(points: &[InkPoint]) -> Option<Recognition> {
    recognize_with(points, THRESHOLD)
}

/// [`recognize`] with a chosen confidence threshold (0 to 1).
pub fn recognize_with(points: &[InkPoint], threshold: f32) -> Option<Recognition> {
    let trace = trace(points)?;
    let threshold = if threshold.is_finite() {
        threshold.clamp(0.0, 1.0)
    } else {
        THRESHOLD
    };
    // A line and an arrow settle it at once. A closed stroke is both an ellipse candidate and a
    // polygon candidate (a hexagon is nearly round), so the better match of the two wins.
    if let Some(found) = [fits::line, fits::arrow]
        .iter()
        .filter_map(|fit| fit(&trace))
        .find(|found| found.confidence >= threshold)
    {
        return Some(found);
    }
    let found: Vec<Recognition> = [
        fits::ellipse(&trace),
        poly::polygon(&trace),
        more::rounded_rectangle(&trace),
        more::star(&trace),
        more::pentagram(&trace),
        more::cloud(&trace),
    ]
    .into_iter()
    .flatten()
    .filter(|found| found.confidence >= threshold)
    .collect();
    // A cloud's lobes are round with a notch between them, which no polygon is, so a stroke
    // that passes as a cloud is one.
    if let Some(cloud) = found.iter().find(|f| f.kind == ShapeKind::Cloud) {
        return Some(cloud.clone());
    }
    // A rounded rectangle has to beat a plain one by a margin: a rectangle drawn with soft
    // corners is a rectangle.
    let rank = |found: &Recognition| {
        if found.kind == ShapeKind::RoundedRectangle {
            found.confidence - ROUNDED_MARGIN
        } else {
            found.confidence
        }
    };
    found
        .into_iter()
        .max_by(|a, b| rank(a).total_cmp(&rank(b)))
        .map(Recognition::squared_up)
}

/// A stored turn this close to a quarter turn (in degrees) is made exact.
const SQUARE_UP_DEGREES: f32 = 4.0;

impl Recognition {
    /// The same shape with a turn that is within [`SQUARE_UP_DEGREES`] of a quarter turn made
    /// exact (0, 90, 180, or 270), so a shape that looks upright is stored upright: its
    /// selection box is level and the file does not hold a rotation like 119.7.
    fn squared_up(mut self) -> Self {
        if !self.rot.is_finite() {
            return self;
        }
        let nearest = (self.rot / 90.0).round() * 90.0;
        if (self.rot - nearest).abs() <= SQUARE_UP_DEGREES {
            self.rot = nearest.rem_euclid(360.0);
        }
        self
    }
}
