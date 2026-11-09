//! Selection geometry (PR 3.3, docs/architecture.md section 10.4): the lasso and rectangle
//! regions, and the rule that decides which objects they pick.
//!
//! Every object is reduced to sample points (a stroke's own points, points along the outline
//! of a shape, a grid over the box of a picture, file, or note container). A region picks an
//! object when at least [`PICK_PERCENT`] percent of its samples fall inside it. That is the
//! rule of WordCraft's lasso: it beats "box inside" and "any point inside" for loose loops.
//! Long strokes and thin, long loops are thinned to a fixed number of points first, so a
//! hostile stroke or loop costs a bounded amount of work.

use notecraft_core::{Aabb, Shape, Stroke, Vec2};

use crate::ink::InkLayer;
use crate::shape::{paths, point_in_polygon, ShapeLayer};

/// The share of an object's sample points that must be inside the region, in percent.
pub const PICK_PERCENT: usize = 60;
/// Most sample points of one object that are tested.
pub const MAX_SAMPLES: usize = 256;
/// Most corners a loop keeps; a longer loop is thinned evenly.
pub const MAX_LOOP_POINTS: usize = 512;
/// Side of the grid of samples laid over a box.
const BOX_GRID: usize = 7;

/// A closed region of the page: a freehand loop or a rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    points: Vec<Vec2>,
    bounds: Aabb,
}

impl Region {
    /// A region from the points of a loop. Points that are not finite are dropped and a long
    /// loop is thinned to [`MAX_LOOP_POINTS`]. `None` for a loop that cannot hold anything:
    /// fewer than three points, or flat on one axis.
    pub fn polygon(points: impl IntoIterator<Item = Vec2>) -> Option<Self> {
        let all: Vec<Vec2> = points.into_iter().filter(|p| p.is_finite()).collect();
        let points = thin(all, MAX_LOOP_POINTS);
        if points.len() < 3 {
            return None;
        }
        let first = *points.first()?;
        let bounds = points
            .iter()
            .fold(Aabb::from_point(first), |b, p| b.include(*p));
        let flat = bounds.max.x - bounds.min.x <= f32::EPSILON
            || bounds.max.y - bounds.min.y <= f32::EPSILON;
        (!flat).then_some(Self { points, bounds })
    }

    /// The rectangle with opposite corners `a` and `b`. `None` when it is flat or a corner
    /// is not finite.
    pub fn rect(a: Vec2, b: Vec2) -> Option<Self> {
        let r = Aabb::from_corners(a, b);
        Self::polygon([
            r.min,
            Vec2::new(r.max.x, r.min.y),
            r.max,
            Vec2::new(r.min.x, r.max.y),
        ])
    }

    /// The box around the region.
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }

    /// Whether `p` is inside the region.
    pub fn contains(&self, p: Vec2) -> bool {
        self.bounds.contains(p) && point_in_polygon(&self.points, p)
    }

    /// Whether at least [`PICK_PERCENT`] percent of `samples` are inside. No samples pick
    /// nothing.
    pub fn picks(&self, samples: &[Vec2]) -> bool {
        if samples.is_empty() {
            return false;
        }
        let inside = samples.iter().filter(|p| self.contains(**p)).count();
        inside * 100 >= samples.len() * PICK_PERCENT
    }

    pub fn picks_stroke(&self, stroke: &Stroke) -> bool {
        self.picks(&stroke_samples(stroke))
    }

    pub fn picks_shape(&self, shape: &Shape) -> bool {
        self.picks(&shape_samples(shape))
    }

    /// A picture, file attachment, or note container, by its box on the page.
    pub fn picks_box(&self, rect: Aabb) -> bool {
        self.picks(&box_samples(rect))
    }

    /// Ids of the strokes of `layer` this region picks, in paint order (back to front).
    pub fn pick_strokes(&self, layer: &InkLayer) -> Vec<String> {
        layer
            .strokes_in(self.bounds)
            .filter(|s| self.picks_stroke(s))
            .map(|s| s.id.clone())
            .collect()
    }

    /// Ids of the shapes of `layer` this region picks, in paint order (back to front).
    pub fn pick_shapes(&self, layer: &ShapeLayer) -> Vec<String> {
        layer
            .shapes_in(self.bounds)
            .filter(|s| self.picks_shape(s))
            .map(|s| s.id.clone())
            .collect()
    }
}

/// `points` thinned evenly to at most `max` points, keeping the first and last.
fn thin(points: Vec<Vec2>, max: usize) -> Vec<Vec2> {
    let n = points.len();
    if n <= max || max < 2 {
        return points;
    }
    let denom = max - 1;
    (0..max)
        .filter_map(|i| points.get(i * (n - 1) / denom).copied())
        .collect()
}

/// The sample points of a stroke: its own points, thinned to [`MAX_SAMPLES`].
pub fn stroke_samples(stroke: &Stroke) -> Vec<Vec2> {
    let all: Vec<Vec2> = stroke
        .points
        .iter()
        .map(|p| p.pos())
        .filter(|p| p.is_finite())
        .collect();
    thin(all, MAX_SAMPLES)
}

/// The sample points of a shape: points spaced evenly along every part of its outline.
pub fn shape_samples(shape: &Shape) -> Vec<Vec2> {
    let parts = paths(shape);
    let each = (MAX_SAMPLES / parts.len().max(1)).clamp(2, MAX_SAMPLES);
    let mut out = Vec::new();
    for part in parts {
        out.extend(resample(&part.points, part.closed, each));
    }
    out.truncate(MAX_SAMPLES);
    if out.is_empty() {
        out.push(shape.center());
    }
    out
}

/// `count` points spaced evenly by length along a polyline (closed: back to the start).
fn resample(points: &[Vec2], closed: bool, count: usize) -> Vec<Vec2> {
    let mut corners: Vec<Vec2> = points.iter().copied().filter(|p| p.is_finite()).collect();
    let Some(first) = corners.first().copied() else {
        return Vec::new();
    };
    if closed {
        corners.push(first);
    }
    let segments = || corners.iter().zip(corners.iter().skip(1));
    let total: f32 = segments().map(|(a, b)| a.distance(*b)).sum();
    if count < 2 || total <= f32::EPSILON {
        return vec![first];
    }
    let step = total / (count - 1) as f32;
    let mut out = Vec::with_capacity(count);
    let mut next = 0.0_f32;
    let mut walked = 0.0_f32;
    for (a, b) in segments() {
        let (a, b) = (*a, *b);
        let len = a.distance(b);
        while next <= walked + len + 1e-4 && out.len() < count {
            let t = if len > f32::EPSILON {
                ((next - walked) / len).clamp(0.0, 1.0)
            } else {
                0.0
            };
            out.push(a + (b - a) * t);
            next += step;
        }
        walked += len;
    }
    out
}

/// A grid of points over `rect`, edges included.
pub fn box_samples(rect: Aabb) -> Vec<Vec2> {
    if !(rect.min.is_finite() && rect.max.is_finite()) {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(BOX_GRID * BOX_GRID);
    for row in 0..BOX_GRID {
        for col in 0..BOX_GRID {
            let fx = col as f32 / (BOX_GRID - 1) as f32;
            let fy = row as f32 / (BOX_GRID - 1) as f32;
            out.push(Vec2::new(
                rect.min.x + (rect.max.x - rect.min.x) * fx,
                rect.min.y + (rect.max.y - rect.min.y) * fy,
            ));
        }
    }
    out
}

/// The smallest box holding every box in `boxes`, or `None` for none.
pub fn union(boxes: impl IntoIterator<Item = Aabb>) -> Option<Aabb> {
    boxes
        .into_iter()
        .reduce(|a, b| a.include(b.min).include(b.max))
}

#[cfg(test)]
mod tests {
    use notecraft_core::{InkColor, InkPoint, InkTool, ShapeKind};

    use super::*;

    fn stroke(id: &str, points: &[(f32, f32)]) -> Stroke {
        Stroke {
            id: id.into(),
            tool: InkTool::Pen,
            color: InkColor::BLACK,
            width: 2.0,
            texture: Default::default(),
            points: points
                .iter()
                .map(|&(x, y)| InkPoint::new(x, y, 1.0))
                .collect(),
        }
    }

    fn square() -> Region {
        Region::rect(Vec2::new(0.0, 0.0), Vec2::new(100.0, 100.0)).expect("a square")
    }

    #[test]
    fn a_stroke_is_picked_at_sixty_percent_of_its_points() {
        // Ten points; the first `inside` are in the square, the rest far outside.
        let at = |inside: usize| {
            let pts: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    if i < inside {
                        (10.0 * i as f32, 50.0)
                    } else {
                        (500.0, 50.0)
                    }
                })
                .collect();
            stroke("s", &pts)
        };
        assert!(square().picks_stroke(&at(10)));
        assert!(square().picks_stroke(&at(6)), "exactly 60 percent picks");
        assert!(!square().picks_stroke(&at(5)), "50 percent does not");
        assert!(!square().picks_stroke(&at(0)));
    }

    #[test]
    fn a_dot_is_picked_by_its_one_point() {
        assert!(square().picks_stroke(&stroke("d", &[(50.0, 50.0)])));
        assert!(!square().picks_stroke(&stroke("d", &[(150.0, 50.0)])));
    }

    #[test]
    fn a_loop_is_not_a_box_test() {
        // A triangle covering the lower left half of the square.
        let tri = Region::polygon([
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 100.0),
            Vec2::new(100.0, 100.0),
        ])
        .expect("triangle");
        // A stroke along the other half is mostly outside, though its box overlaps.
        let upper = stroke(
            "u",
            &[(10.0, 5.0), (30.0, 12.0), (60.0, 30.0), (90.0, 50.0)],
        );
        assert!(!tri.picks_stroke(&upper));
        let lower = stroke("l", &[(10.0, 50.0), (30.0, 70.0), (60.0, 90.0)]);
        assert!(tri.picks_stroke(&lower));
    }

    #[test]
    fn flat_and_tiny_loops_pick_nothing() {
        assert!(Region::polygon([Vec2::ZERO, Vec2::new(5.0, 5.0)]).is_none());
        assert!(Region::polygon([Vec2::ZERO, Vec2::new(5.0, 0.0), Vec2::new(9.0, 0.0)]).is_none());
        assert!(Region::rect(Vec2::ZERO, Vec2::new(f32::NAN, 4.0)).is_none());
        let nan = Region::polygon([
            Vec2::new(f32::NAN, 0.0),
            Vec2::ZERO,
            Vec2::new(4.0, 0.0),
            Vec2::new(4.0, 4.0),
            Vec2::new(0.0, 4.0),
        ]);
        assert!(nan.is_some(), "a bad point is dropped, not fatal");
    }

    #[test]
    fn a_huge_loop_and_a_huge_stroke_are_thinned() {
        let big: Vec<Vec2> = (0..100_000)
            .map(|i| {
                let a = i as f32 / 100_000.0 * std::f32::consts::TAU;
                Vec2::new(50.0 + 40.0 * a.cos(), 50.0 + 40.0 * a.sin())
            })
            .collect();
        let region = Region::polygon(big).expect("circle");
        assert!(region.points.len() <= MAX_LOOP_POINTS);
        let pts: Vec<(f32, f32)> = (0..50_000).map(|i| (50.0, i as f32 / 1000.0)).collect();
        let long = stroke("long", &pts);
        assert!(stroke_samples(&long).len() <= MAX_SAMPLES);
        assert!(region.picks_stroke(&stroke("in", &[(50.0, 50.0), (51.0, 52.0)])));
    }

    #[test]
    fn shapes_are_picked_by_their_outline() {
        let make = |id: &str, kind, a: (f32, f32), b: (f32, f32)| {
            Shape::from_corners(
                id,
                kind,
                Vec2::new(a.0, a.1),
                Vec2::new(b.0, b.1),
                InkColor::BLACK,
                2.0,
            )
        };
        let rect = make("sh1", ShapeKind::Rectangle, (10.0, 10.0), (90.0, 90.0));
        assert!(square().picks_shape(&rect));
        let half_out = make("sh2", ShapeKind::Rectangle, (60.0, 10.0), (300.0, 90.0));
        assert!(!square().picks_shape(&half_out));
        let line = make("sh3", ShapeKind::Line, (10.0, 10.0), (90.0, 90.0));
        assert!(square().picks_shape(&line));
    }

    #[test]
    fn boxes_are_picked_by_area() {
        let r = |x0: f32, x1: f32| Aabb::new(Vec2::new(x0, 10.0), Vec2::new(x1, 90.0));
        assert!(square().picks_box(r(10.0, 90.0)));
        // 70 percent of the width is inside.
        assert!(square().picks_box(r(30.0, 130.0)));
        assert!(!square().picks_box(r(50.0, 250.0)));
        assert!(!square().picks_box(Aabb::new(Vec2::new(f32::NAN, 0.0), Vec2::new(5.0, 5.0))));
    }

    #[test]
    fn layers_report_picks_in_paint_order() {
        let mut ink = InkLayer::new();
        ink.add(stroke("s1", &[(10.0, 10.0), (20.0, 20.0)]));
        ink.add(stroke("s2", &[(500.0, 10.0), (520.0, 20.0)]));
        ink.add(stroke("s3", &[(40.0, 40.0), (60.0, 60.0)]));
        assert_eq!(square().pick_strokes(&ink), ["s1", "s3"]);
        let layer = ShapeLayer::from_shapes([Shape::from_corners(
            "sh1",
            ShapeKind::Ellipse,
            Vec2::new(20.0, 20.0),
            Vec2::new(60.0, 60.0),
            InkColor::BLACK,
            1.0,
        )]);
        assert_eq!(square().pick_shapes(&layer), ["sh1"]);
    }

    #[test]
    fn a_union_of_boxes() {
        let a = Aabb::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0));
        let b = Aabb::new(Vec2::new(5.0, -4.0), Vec2::new(30.0, 8.0));
        assert_eq!(
            union([a, b]),
            Some(Aabb::new(Vec2::new(0.0, -4.0), Vec2::new(30.0, 10.0)))
        );
        assert_eq!(union([]), None);
    }
}
