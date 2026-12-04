//! The fits for a line, an arrow, and an ellipse.

use std::f32::consts::{PI, TAU};

use notecraft_core::geometry::distance_to_segment;
use notecraft_core::{InkColor, ShapeKind, Vec2};

use super::score;
use super::{Recognition, Trace, MIN_SIZE};

/// Set the confidence of `found` from how well its real outline matches the stroke.
pub(super) fn with_confidence(trace: &Trace, mut found: Recognition) -> Recognition {
    let shape = found.to_shape("probe", InkColor::BLACK, 1.0);
    found.confidence = score::confidence(score::error(&shape, trace));
    found
}

/// A line: the stroke stays near the chord between its ends (6 percent of the chord's length
/// gives a confidence of 0.6), and the path is not much longer than the chord. A line within
/// four degrees of horizontal or vertical is made exactly so.
pub(super) fn line(t: &Trace) -> Option<Recognition> {
    let (a, b) = (t.first(), t.last());
    let chord = a.distance(b);
    if chord < MIN_SIZE || chord < 0.85 * t.length {
        return None;
    }
    let deviation = t
        .pts
        .iter()
        .map(|p| distance_to_segment(*p, a, b))
        .fold(0.0_f32, f32::max);
    let rel = deviation / chord;
    if rel > 0.12 {
        return None;
    }
    let (mut a, mut b) = (a, b);
    let tan4 = 4.0_f32.to_radians().tan();
    let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    if dy <= dx * tan4 {
        let y = (a.y + b.y) / 2.0;
        (a.y, b.y) = (y, y);
    } else if dx <= dy * tan4 {
        let x = (a.x + b.x) / 2.0;
        (a.x, b.x) = (x, x);
    }
    Some(Recognition {
        kind: ShapeKind::Line,
        x: a.x,
        y: a.y,
        w: b.x - a.x,
        h: b.y - a.y,
        rot: 0.0,
        confidence: (1.0 - rel / 0.15).clamp(0.0, 1.0),
    })
}

/// How far from a tip, as a share of the shaft's length, a barb may reach back.
const HEAD_ZONE: f32 = 0.42;
/// The least a barb must stand out from the shaft, as a share of the shaft's length.
const BARB_MIN: f32 = 0.07;

/// The two points of the stroke farthest from each other.
fn farthest_pair(pts: &[Vec2]) -> (usize, usize) {
    let mut best = (0, 0, -1.0_f32);
    for (i, a) in pts.iter().enumerate() {
        for (j, b) in pts.iter().enumerate().skip(i + 1) {
            let d = a.distance(*b);
            if d > best.2 {
                best = (i, j, d);
            }
        }
    }
    (best.0, best.1)
}

/// Whether the points near one end of the shaft form a head: stroke on both sides of the
/// shaft, behind the tip, at an angle a barb could have. `behind` and `side` are the points'
/// distance back from the tip and sideways from the shaft. Returns how even the two barbs are
/// (0 to 1).
fn head(local: &[(f32, f32)], length: f32) -> Option<f32> {
    let mut left = (0.0_f32, 0.0_f32);
    let mut right = (0.0_f32, 0.0_f32);
    for &(behind, side) in local {
        if behind < 0.03 * length || behind > HEAD_ZONE * length {
            continue;
        }
        if side > left.0 {
            left = (side, behind);
        }
        if -side > right.0 {
            right = (-side, behind);
        }
    }
    let min = BARB_MIN * length;
    if left.0 < min || right.0 < min {
        return None;
    }
    let angle_ok = |(side, behind): (f32, f32)| {
        let angle = side.atan2(behind).to_degrees();
        behind >= 0.05 * length && (10.0..=75.0).contains(&angle)
    };
    (angle_ok(left) && angle_ok(right)).then(|| left.0.min(right.0) / left.0.max(right.0))
}

/// An arrow or a double arrow in one stroke: a straight shaft, and near one end (or both) a
/// head, which is the stroke leaving the tip to one side and coming back, and then to the
/// other side. The tip is the end of the shaft with the head.
pub(super) fn arrow(t: &Trace) -> Option<Recognition> {
    let (ia, ib) = farthest_pair(&t.pts);
    let (a, b) = (*t.pts.get(ia)?, *t.pts.get(ib)?);
    let s = a.distance(b);
    if s < MIN_SIZE * 0.8 {
        return None;
    }
    let extra = t.length - s;
    if extra < 0.2 * s || t.length > 4.2 * s {
        return None;
    }
    let dir = (b - a) / s;
    let perp = Vec2::new(-dir.y, dir.x);
    // Along the shaft from `a`, and sideways.
    let along: Vec<(f32, f32)> = t
        .pts
        .iter()
        .map(|p| ((*p - a).dot(dir), (*p - a).dot(perp)))
        .collect();
    let at_b: Vec<(f32, f32)> = along.iter().map(|&(x, y)| (s - x, y)).collect();
    let head_b = head(&at_b, s);
    let head_a = head(&along, s);
    if head_a.is_none() && head_b.is_none() {
        return None;
    }
    let (mut sum, mut count, mut worst) = (0.0_f32, 0usize, 0.0_f32);
    for &(x, y) in &along {
        let in_head = (head_a.is_some() && x < HEAD_ZONE * s)
            || (head_b.is_some() && x > (1.0 - HEAD_ZONE) * s);
        if !in_head {
            sum += y * y;
            count += 1;
            worst = worst.max(y.abs());
        }
    }
    if count < 4 || worst > 0.11 * s {
        return None;
    }
    let rms = (sum / count.max(1) as f32).sqrt() / s;
    let even = match (head_a, head_b) {
        (Some(x), Some(y)) => (x + y) / 2.0,
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => return None,
    };
    let confidence = ((1.0 - rms / 0.06) * (0.8 + 0.2 * even)).clamp(0.0, 1.0);
    let (kind, from, to) = match (head_a.is_some(), head_b.is_some()) {
        (true, true) => (ShapeKind::DoubleArrow, a, b),
        (false, true) => (ShapeKind::Arrow, a, b),
        _ => (ShapeKind::Arrow, b, a),
    };
    Some(Recognition {
        kind,
        x: from.x,
        y: from.y,
        w: to.x - from.x,
        h: to.y - from.y,
        rot: 0.0,
        confidence,
    })
}

/// How far the stroke turns about `c` (radians, signed) and how far it turns counting each
/// step without its sign. A stroke that goes once around has a sweep near a full turn and a
/// travel close to it.
pub(super) fn winding(t: &Trace, c: Vec2) -> (f32, f32) {
    let (mut sweep, mut travel) = (0.0_f32, 0.0_f32);
    let mut previous: Option<f32> = None;
    for p in &t.pts {
        let angle = (p.y - c.y).atan2(p.x - c.x);
        if let Some(prev) = previous {
            let mut delta = angle - prev;
            if delta > PI {
                delta -= TAU;
            } else if delta < -PI {
                delta += TAU;
            }
            sweep += delta;
            travel += delta.abs();
        }
        previous = Some(angle);
    }
    (sweep, travel)
}

/// The ellipse around a stroke that goes once around a center: the box of the stroke in the
/// frame of its principal axes.
pub(super) struct EllipseFit {
    pub c: Vec2,
    /// The turn of the first (longer) axis, in radians.
    pub theta: f32,
    pub a: f32,
    pub b: f32,
    /// Each sample's distance from the center in units of the ellipse's radius that way.
    pub normalized: Vec<f32>,
}

/// The box and the pose of an ellipse with half axes `a` and `b` at `theta` radians: nearly
/// round ellipses are circles, and ones within seven degrees of upright are made upright.
/// Gives the half axes and the turn in degrees.
pub(super) fn ellipse_pose(theta: f32, mut a: f32, mut b: f32) -> (f32, f32, f32) {
    let mut degrees = theta.to_degrees().rem_euclid(180.0);
    if a / b < 1.12 {
        let r = (a + b) / 2.0;
        (a, b) = (r, r);
        degrees = 0.0;
    } else if !(7.0..=173.0).contains(&degrees) {
        degrees = 0.0;
    } else if (degrees - 90.0).abs() < 7.0 {
        (a, b) = (b, a);
        degrees = 0.0;
    }
    (a, b, degrees)
}

/// An ellipse, turned or not: the stroke circles a center once, and the RMS of its distance
/// from the center, in units of the fitted ellipse's radius in that direction, is small.
/// Nearly round ellipses become circles, and ellipses within seven degrees of upright are
/// made upright.
pub(super) fn ellipse(t: &Trace) -> Option<Recognition> {
    let fit = ellipse_fit(t, 0.2)?;
    let (a, b, degrees) = ellipse_pose(fit.theta, fit.a, fit.b);
    let c = fit.c;
    Some(with_confidence(
        t,
        Recognition {
            kind: ShapeKind::Ellipse,
            x: c.x - a,
            y: c.y - b,
            w: 2.0 * a,
            h: 2.0 * b,
            rot: degrees,
            confidence: 0.0,
        },
    ))
}

/// The ellipse around a closed stroke that circles once, when the spread of its normalized
/// radius is at most `max_spread`.
pub(super) fn ellipse_fit(t: &Trace, max_spread: f32) -> Option<EllipseFit> {
    if t.gap() > 0.22 {
        return None;
    }
    let n = t.pts.len() as f32;
    let c = t.pts.iter().fold(Vec2::ZERO, |acc, p| acc + *p) / n;
    // The stroke must go around the center once, in one direction.
    let (sweep, travel) = winding(t, c);
    if sweep.abs() < 5.2 || sweep.abs() < 0.9 * travel {
        return None;
    }
    let (mut sxx, mut syy, mut sxy) = (0.0_f32, 0.0_f32, 0.0_f32);
    for p in &t.pts {
        let d = *p - c;
        sxx += d.x * d.x;
        syy += d.y * d.y;
        sxy += d.x * d.y;
    }
    let mut theta = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let frame = |theta: f32| {
        let e = Vec2::new(theta.cos(), theta.sin());
        (e, Vec2::new(-e.y, e.x))
    };
    let radii = |theta: f32| {
        let (e, f) = frame(theta);
        let (mut uu, mut vv) = (0.0_f32, 0.0_f32);
        for p in &t.pts {
            let d = *p - c;
            uu += d.dot(e).powi(2);
            vv += d.dot(f).powi(2);
        }
        ((2.0 * uu / n).sqrt(), (2.0 * vv / n).sqrt())
    };
    // The first axis is the longer one.
    let (ra, rb) = radii(theta);
    if ra < rb {
        theta += PI / 2.0;
    }
    // The box of the stroke in the ellipse's own frame gives the radii and the center.
    let (e, f) = frame(theta);
    let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in &t.pts {
        let d = *p - c;
        u0 = u0.min(d.dot(e));
        u1 = u1.max(d.dot(e));
        v0 = v0.min(d.dot(f));
        v1 = v1.max(d.dot(f));
    }
    let c = c + e * ((u0 + u1) / 2.0) + f * ((v0 + v1) / 2.0);
    let (a, b) = ((u1 - u0) / 2.0, (v1 - v0) / 2.0);
    if b < 0.15 * a || b < MIN_SIZE * 0.2 {
        return None;
    }
    // How evenly the stroke keeps to that ellipse: the spread of its normalized radius.
    let normalized: Vec<f32> = t
        .pts
        .iter()
        .map(|p| {
            let d = *p - c;
            ((d.dot(e) / a).powi(2) + (d.dot(f) / b).powi(2)).sqrt()
        })
        .collect();
    let mean = normalized.iter().sum::<f32>() / n;
    if mean <= f32::EPSILON {
        return None;
    }
    let spread = (normalized
        .iter()
        .map(|r| (r / mean - 1.0).powi(2))
        .sum::<f32>()
        / n)
        .sqrt();
    if spread > max_spread {
        return None;
    }
    Some(EllipseFit {
        c,
        theta,
        a,
        b,
        normalized,
    })
}
