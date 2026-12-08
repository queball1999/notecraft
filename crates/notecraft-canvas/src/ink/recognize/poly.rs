//! The polygon fit: find the corners of a closed stroke with Ramer-Douglas-Peucker, merge the
//! crowded and the near-straight ones, put each corner where its two sides meet, then try the
//! presets that have that many corners.

use notecraft_core::geometry::distance_to_segment;
use notecraft_core::{ShapeKind, Vec2};

use super::fits::with_confidence;
use super::more::boxed;
use super::score;
use super::{Recognition, Trace, MAX_CORNERS};

/// Tolerances for the Ramer-Douglas-Peucker pass, as shares of the stroke's diagonal, tried
/// from fine to coarse.
const TOLERANCES: [f32; 4] = [0.025, 0.04, 0.055, 0.075];
/// Corners closer than this share of the diagonal are one corner.
const CROWDED: f32 = 0.09;
/// A corner that turns the path less than this many degrees is not a corner.
const STRAIGHT_DEGREES: f32 = 24.0;
/// A turned shape within this many degrees of a right angle turn is made upright.
const SNAP_DEGREES: f32 = 6.0;
/// A triangle with an angle this close to a right angle is a right triangle.
const RIGHT_ANGLE_DEGREES: f32 = 12.0;

/// The item at `i`, or the default when there is none.
fn at<T: Copy + Default>(items: &[T], i: usize) -> T {
    items.get(i).copied().unwrap_or_default()
}

/// Ramer-Douglas-Peucker over an open path: the indexes of the points that remain at
/// tolerance `eps` (always the first and the last).
fn rdp(pts: &[Vec2], eps: f32) -> Vec<usize> {
    let n = pts.len();
    if n < 3 {
        return (0..n).collect();
    }
    let mut keep = vec![false; n];
    for end in [0, n - 1] {
        if let Some(k) = keep.get_mut(end) {
            *k = true;
        }
    }
    let mut stack = vec![(0usize, n - 1)];
    while let Some((s, e)) = stack.pop() {
        let (a, b) = (at(pts, s), at(pts, e));
        let mut far = (s, 0.0_f32);
        for (i, p) in pts.iter().enumerate().take(e).skip(s + 1) {
            let d = distance_to_segment(*p, a, b);
            if d > far.1 {
                far = (i, d);
            }
        }
        if far.1 > eps {
            if let Some(k) = keep.get_mut(far.0) {
                *k = true;
            }
            stack.push((s, far.0));
            stack.push((far.0, e));
        }
    }
    keep.iter()
        .enumerate()
        .filter_map(|(i, kept)| kept.then_some(i))
        .collect()
}

/// A corner of the stroke and the place in the ring of samples it stands for.
#[derive(Clone, Copy, Default)]
struct Corner {
    at: Vec2,
    index: f32,
}

/// The angle in degrees the path turns at `b`, coming from `a` and going to `c`.
fn turn(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    let (u, v) = (b - a, c - b);
    let (lu, lv) = (u.length(), v.length());
    if lu <= f32::EPSILON || lv <= f32::EPSILON {
        return 0.0;
    }
    (u.dot(v) / (lu * lv)).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Merge crowded corners (into their midpoint) and drop corners that are nearly straight,
/// until neither is left or only three corners remain. `ring` is the number of samples.
fn merge(corners: &mut Vec<Corner>, diag: f32, ring: usize) {
    for _ in 0..64 {
        let n = corners.len();
        if n <= 3 {
            return;
        }
        let close = (0..n)
            .find(|&i| at(corners, i).at.distance(at(corners, (i + 1) % n).at) < CROWDED * diag);
        if let Some(i) = close {
            let j = (i + 1) % n;
            let (a, b) = (at(corners, i), at(corners, j));
            let later = if b.index < a.index {
                b.index + ring as f32
            } else {
                b.index
            };
            if let Some(slot) = corners.get_mut(i) {
                *slot = Corner {
                    at: (a.at + b.at) / 2.0,
                    index: ((a.index + later) / 2.0).rem_euclid(ring as f32),
                };
            }
            corners.remove(j);
            continue;
        }
        let flattest = (0..n)
            .map(|i| {
                let (a, b, c) = (
                    at(corners, (i + n - 1) % n),
                    at(corners, i),
                    at(corners, (i + 1) % n),
                );
                (i, turn(a.at, b.at, c.at))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match flattest {
            Some((i, angle)) if angle < STRAIGHT_DEGREES => {
                corners.remove(i);
            }
            _ => return,
        }
    }
}

/// A line through the points (their mean and the direction of most spread), or `None` when
/// there are too few.
fn fit_line(points: &[Vec2]) -> Option<(Vec2, Vec2)> {
    if points.len() < 3 {
        return None;
    }
    let n = points.len() as f32;
    let mean = points.iter().fold(Vec2::ZERO, |acc, p| acc + *p) / n;
    let (mut sxx, mut syy, mut sxy) = (0.0_f32, 0.0_f32, 0.0_f32);
    for p in points {
        let d = *p - mean;
        sxx += d.x * d.x;
        syy += d.y * d.y;
        sxy += d.x * d.y;
    }
    let theta = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    Some((mean, Vec2::new(theta.cos(), theta.sin())))
}

/// Where two lines meet, unless they are nearly parallel.
fn meet(a: (Vec2, Vec2), b: (Vec2, Vec2)) -> Option<Vec2> {
    let cross = a.1.x * b.1.y - a.1.y * b.1.x;
    if cross.abs() < 0.2 {
        return None;
    }
    let d = b.0 - a.0;
    let t = (d.x * b.1.y - d.y * b.1.x) / cross;
    Some(a.0 + a.1 * t)
}

/// Put each corner where the lines fitted to the two sides beside it meet: the corners that
/// Ramer-Douglas-Peucker picks are samples, up to half a step from the true corner. A corner
/// whose sides cannot be fitted keeps its place.
fn refine(ring: &[Vec2], corners: &[Corner]) -> Vec<Vec2> {
    let n = corners.len();
    let m = ring.len();
    let sides: Vec<Option<(Vec2, Vec2)>> = (0..n)
        .map(|i| {
            let from = at(corners, i).index.round() as usize % m;
            let to = at(corners, (i + 1) % n).index.round() as usize % m;
            let len = (to + m - from) % m + 1;
            // Leave out the ends of the side, where it is still turning into the corner.
            let skip = len / 8;
            let points: Vec<Vec2> = (skip..len.saturating_sub(skip))
                .filter_map(|k| ring.get((from + k) % m).copied())
                .collect();
            fit_line(&points)
        })
        .collect();
    (0..n)
        .map(|i| {
            let before = sides.get((i + n - 1) % n).copied().flatten();
            let after = sides.get(i).copied().flatten();
            let here = at(corners, i).at;
            match (before, after) {
                (Some(a), Some(b)) => meet(a, b).unwrap_or(here),
                _ => here,
            }
        })
        .collect()
}

/// The corners of the closed stroke at tolerance `eps`, or `None` when there are too many
/// or too few.
fn corners(t: &Trace, eps: f32) -> Option<Vec<Vec2>> {
    // A stroke that runs past where it started (the pen overshoots the first corner) is a
    // loop from the point the end lands near: the lead-in before it is left out.
    let end = t.last();
    let lead = t
        .pts
        .iter()
        .take(t.pts.len() / 3)
        .enumerate()
        .min_by(|a, b| end.distance(*a.1).total_cmp(&end.distance(*b.1)))
        .map_or(0, |(i, _)| i);
    let ring = t.pts.get(lead..)?;
    let start = *ring.first()?;
    let far = ring
        .iter()
        .enumerate()
        .max_by(|a, b| start.distance(*a.1).total_cmp(&start.distance(*b.1)))
        .map(|(i, _)| i)?;
    let mut back: Vec<Vec2> = ring.get(far..)?.to_vec();
    back.push(start);
    let mut corners: Vec<Corner> = rdp(ring.get(..=far)?, eps)
        .into_iter()
        .map(|i| Corner {
            at: at(ring, i),
            index: i as f32,
        })
        .collect();
    // The second half starts at the corner the first ended on and ends back at the start.
    let second = rdp(&back, eps);
    corners.extend(
        second
            .iter()
            .skip(1)
            .take(second.len().saturating_sub(2))
            .filter_map(|&i| {
                Some(Corner {
                    at: *back.get(i)?,
                    index: (far + i) as f32,
                })
            }),
    );
    merge(&mut corners, t.diag, ring.len());
    if !(3..=MAX_CORNERS).contains(&corners.len()) {
        return None;
    }
    Some(refine(ring, &corners))
}

fn unit(v: Vec2) -> Vec2 {
    let len = v.length();
    if len <= f32::EPSILON {
        Vec2::ZERO
    } else {
        v / len
    }
}

/// Make a turn of `degrees` that is within [`SNAP_DEGREES`] of a quarter turn exact.
fn snap_quarter(degrees: f32) -> f32 {
    let d = degrees.rem_euclid(360.0);
    let nearest = (d / 90.0).round() * 90.0;
    if (d - nearest).abs() < SNAP_DEGREES {
        nearest.rem_euclid(360.0)
    } else {
        d
    }
}

fn found(kind: ShapeKind, center: Vec2, w: f32, h: f32, rot: f32) -> Recognition {
    Recognition {
        kind,
        x: center.x - w / 2.0,
        y: center.y - h / 2.0,
        w,
        h,
        rot,
        confidence: 0.0,
    }
}

/// The smallest rectangle, turned to match an edge, around the corners.
fn rectangle(verts: &[Vec2]) -> Option<Recognition> {
    let n = verts.len();
    let mut best: Option<(f32, Recognition)> = None;
    for i in 0..n {
        let e = unit(at(verts, (i + 1) % n) - at(verts, i));
        if e == Vec2::ZERO {
            continue;
        }
        let f = Vec2::new(-e.y, e.x);
        let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in verts {
            let (u, v) = (p.dot(e), p.dot(f));
            u0 = u0.min(u);
            u1 = u1.max(u);
            v0 = v0.min(v);
            v1 = v1.max(v);
        }
        let (mut w, mut h) = (u1 - u0, v1 - v0);
        let center = e * ((u0 + u1) / 2.0) + f * ((v0 + v1) / 2.0);
        let mut rot = e.y.atan2(e.x).to_degrees().rem_euclid(180.0);
        if rot >= 90.0 {
            rot -= 90.0;
            std::mem::swap(&mut w, &mut h);
        }
        if rot < SNAP_DEGREES {
            rot = 0.0;
        } else if rot > 90.0 - SNAP_DEGREES {
            rot = 0.0;
            std::mem::swap(&mut w, &mut h);
        }
        if (w - h).abs() < 0.1 * w.max(h) {
            let side = (w + h) / 2.0;
            (w, h) = (side, side);
            // A square turned a quarter of a right angle is a diamond.
            if (rot - 45.0).abs() < SNAP_DEGREES {
                continue;
            }
        }
        let area = w * h;
        if best.as_ref().is_none_or(|(a, _)| area < *a) {
            best = Some((area, found(ShapeKind::Rectangle, center, w, h, rot)));
        }
    }
    best.map(|(_, r)| r)
}

/// A diamond: its corners are the ends of two diagonals; the one nearer to horizontal is the
/// width.
fn diamond(verts: &[Vec2]) -> Option<Recognition> {
    let [v0, v1, v2, v3] = verts else { return None };
    let (d1, d2) = (*v2 - *v0, *v3 - *v1);
    let tilt = |d: Vec2| d.y.atan2(d.x).to_degrees().rem_euclid(180.0);
    let off = |d: Vec2| tilt(d).min(180.0 - tilt(d));
    let (dx, dy) = if off(d1) <= off(d2) {
        (d1, d2)
    } else {
        (d2, d1)
    };
    let mut rot = dx.y.atan2(dx.x).to_degrees();
    if rot > 90.0 {
        rot -= 180.0;
    } else if rot <= -90.0 {
        rot += 180.0;
    }
    if rot.abs() < SNAP_DEGREES {
        rot = 0.0;
    } else if (dx.length() - dy.length()).abs() < 0.1 * dx.length().max(dy.length()) {
        // Equal diagonals at an angle: a square, which the rectangle covers.
        return None;
    }
    let center = (*v0 + *v1 + *v2 + *v3) / 4.0;
    Some(found(
        ShapeKind::Diamond,
        center,
        dx.length(),
        dy.length(),
        rot,
    ))
}

/// The upright box around the corners.
fn upright(verts: &[Vec2], kind: ShapeKind, rot: f32) -> Option<Recognition> {
    let first = *verts.first()?;
    let (mut min, mut max) = (first, first);
    for p in verts {
        min = Vec2::new(min.x.min(p.x), min.y.min(p.y));
        max = Vec2::new(max.x.max(p.x), max.y.max(p.y));
    }
    Some(found(
        kind,
        (min + max) / 2.0,
        max.x - min.x,
        max.y - min.y,
        rot,
    ))
}

/// The isosceles triangle of the preset with its apex at corner `apex`: the base is the other
/// two corners, and the axis is perpendicular to it.
fn triangle(verts: &[Vec2], apex: usize) -> Option<Recognition> {
    let a = *verts.get(apex)?;
    let b1 = *verts.get((apex + 1) % 3)?;
    let b2 = *verts.get((apex + 2) % 3)?;
    let base = b2 - b1;
    let w = base.length();
    let e = unit(base);
    let mut up = Vec2::new(e.y, -e.x);
    let mid = (b1 + b2) / 2.0;
    if (a - mid).dot(up) < 0.0 {
        up = -up;
    }
    let h = (a - mid).dot(up);
    if w <= f32::EPSILON || h <= f32::EPSILON {
        return None;
    }
    // A scalene triangle has its apex off the middle of the base. The preset's apex is over
    // the middle, so the axis goes halfway between the two: both are then half as far off.
    let slide = (a - mid).dot(e) / 2.0;
    let rot = snap_quarter(up.x.atan2(-up.y).to_degrees());
    Some(found(
        ShapeKind::Triangle,
        mid + e * slide + up * (h / 2.0),
        w,
        h,
        rot,
    ))
}

/// The right triangle of the preset with its right angle at corner `at`, whose legs run to
/// the other two corners (`first` is the leg along the box's width).
fn right_triangle(verts: &[Vec2], at: usize, first: usize) -> Option<Recognition> {
    let c = *verts.get(at)?;
    let p = *verts.get((at + first) % 3)?;
    let q = *verts.get((at + 3 - first) % 3)?;
    let u = unit(p - c);
    let v = Vec2::new(u.y, -u.x);
    let w = (p - c).length();
    let h = (q - c).dot(v);
    if w <= f32::EPSILON || h <= f32::EPSILON {
        return None;
    }
    let rot = snap_quarter(u.y.atan2(u.x).to_degrees());
    Some(found(
        ShapeKind::RightTriangle,
        c + u * (w / 2.0) + v * (h / 2.0),
        w,
        h,
        rot,
    ))
}

/// A parallelogram or trapezoid, upright or turned: the box of the corners in a frame set by
/// one edge. A parallelogram has an edge along the box's width; a trapezoid has its shorter
/// parallel edge across the top, so the frame is the one whose top faces away from the
/// middle through that edge. Every edge is tried, and a turn near a quarter turn is also
/// tried made exact.
fn turned_quad(verts: &[Vec2], kind: ShapeKind) -> Vec<Recognition> {
    let n = verts.len();
    let center = verts.iter().fold(Vec2::ZERO, |acc, p| acc + *p) / n.max(1) as f32;
    let mut turns: Vec<f32> = Vec::new();
    for i in 0..n {
        let (a, b) = (at(verts, i), at(verts, (i + 1) % n));
        let e = unit(b - a);
        if e == Vec2::ZERO {
            continue;
        }
        let turn = if kind == ShapeKind::Trapezoid {
            let mut out = Vec2::new(e.y, -e.x);
            if ((a + b) / 2.0 - center).dot(out) < 0.0 {
                out = -out;
            }
            out.x.atan2(-out.y).to_degrees().rem_euclid(360.0)
        } else {
            e.y.atan2(e.x).to_degrees().rem_euclid(180.0)
        };
        for turn in [turn, snap_quarter(turn)] {
            let turn = if kind == ShapeKind::Trapezoid {
                turn
            } else {
                turn.rem_euclid(180.0)
            };
            if !turns.iter().any(|t| (t - turn).abs() < 1e-3) {
                turns.push(turn);
            }
        }
    }
    turns
        .into_iter()
        .map(|turn| {
            let (c, w, h) = boxed(verts, turn);
            found(kind, c, w, h, turn)
        })
        .collect()
}

/// Every preset that a polygon with these corners could be.
fn candidates(verts: &[Vec2]) -> Vec<Recognition> {
    let mut out = Vec::new();
    match verts.len() {
        3 => {
            // An angle near a right angle makes a right triangle (a right triangle with equal
            // legs would otherwise also pass for an isosceles one).
            let right = (0..3).find(|&i| {
                let (a, b, c) = (at(verts, (i + 2) % 3), at(verts, i), at(verts, (i + 1) % 3));
                (turn(a, b, c) - 90.0).abs() < RIGHT_ANGLE_DEGREES
            });
            match right {
                // The turn at a vertex is 180 degrees less than the angle inside, and 90 is
                // its own mirror, so the test above is the test for a right angle.
                Some(i) => {
                    out.extend(right_triangle(verts, i, 1));
                    out.extend(right_triangle(verts, i, 2));
                }
                None => (0..3).for_each(|i| out.extend(triangle(verts, i))),
            }
        }
        4 => {
            out.extend(rectangle(verts));
            out.extend(diamond(verts));
            out.extend(turned_quad(verts, ShapeKind::Parallelogram));
            out.extend(turned_quad(verts, ShapeKind::Trapezoid));
        }
        5 => {
            out.extend(upright(verts, ShapeKind::Pentagon, 0.0));
            out.extend(upright(verts, ShapeKind::Pentagon, 180.0));
        }
        6 => out.extend(upright(verts, ShapeKind::Hexagon, 0.0)),
        _ => {}
    }
    out
}

/// A closed stroke whose corners (at most [`MAX_CORNERS`]) match a preset: a triangle, a
/// rectangle, a diamond, and so on. The closest match over every tolerance wins.
pub(super) fn polygon(t: &Trace) -> Option<Recognition> {
    if t.gap() > 0.2 {
        return None;
    }
    let all: Vec<Recognition> = TOLERANCES
        .iter()
        .filter_map(|frac| corners(t, frac * t.diag))
        .flat_map(|verts| {
            candidates(&verts)
                .into_iter()
                .map(|found| score_candidate(t, &verts, found))
                .collect::<Vec<_>>()
        })
        .collect();
    let best = all.iter().map(|c| c.confidence).fold(f32::MIN, f32::max);
    // An equilateral triangle (or a square) is the same outline from any of its corners, so
    // several candidates match about equally and only differ in how they are turned. The one
    // that stands nearest to upright wins: its selection box is level, not tilted.
    all.into_iter()
        .filter(|c| c.confidence >= best - NEAR_TIE)
        .min_by(|a, b| {
            tilt(a.rot)
                .total_cmp(&tilt(b.rot))
                .then(b.confidence.total_cmp(&a.confidence))
        })
}

/// Candidates whose confidence is within this of the best are equally good matches.
const NEAR_TIE: f32 = 0.03;

/// How far `degrees` is from the nearest quarter turn, in degrees.
pub(super) fn tilt(degrees: f32) -> f32 {
    let d = degrees.rem_euclid(90.0);
    d.min(90.0 - d)
}

/// How far a triangle preset may stray from the corners of a scalene triangle: the share of
/// the diagonal, as the RMS distance between corners, at which the confidence reaches 0.
const TRIANGLE_SLACK: f32 = 0.30;

/// The confidence of `found` for the stroke whose corners are `verts`. A triangle preset has
/// its apex over the middle of its base (or a right angle), so a scalene triangle is never
/// near its outline; it is a triangle all the same. For three corners the confidence is
/// therefore also the lesser of how straight the sides of the stroke are and how near the
/// preset's corners are to the stroke's, and the better of the two measures counts.
fn score_candidate(t: &Trace, verts: &[Vec2], found: Recognition) -> Recognition {
    let mut found = with_confidence(t, found);
    if verts.len() != 3 {
        return found;
    }
    let preset = found.to_shape("probe", notecraft_core::InkColor::BLACK, 1.0);
    let Some(path) = crate::shape::paths(&preset).into_iter().next() else {
        return found;
    };
    let own = score::confidence(score::error_segments(&score::ring_segments(verts), t));
    // The corners match in whichever order and direction fits best.
    let mut worst = f32::MAX;
    for flip in [false, true] {
        for shift in 0..3 {
            let sum: f32 = (0..3)
                .map(|i| {
                    let j = if flip {
                        (3 - i + shift) % 3
                    } else {
                        (i + shift) % 3
                    };
                    let d = at(&path.points, j).distance(at(verts, i));
                    d * d
                })
                .sum();
            worst = worst.min((sum / 3.0).sqrt());
        }
    }
    let near = (1.0 - worst / (TRIANGLE_SLACK * t.diag.max(f32::EPSILON))).clamp(0.0, 1.0);
    // A thin sliver is nothing like a preset, however near its corners are.
    let longest = (0..3)
        .map(|i| at(verts, i).distance(at(verts, (i + 1) % 3)))
        .fold(0.0_f32, f32::max);
    let (a, b, c) = (at(verts, 0), at(verts, 1), at(verts, 2));
    let area = ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() / 2.0;
    if longest > f32::EPSILON && 2.0 * area / longest >= 0.25 * longest {
        found.confidence = found.confidence.max(own.min(near));
    }
    found
}
