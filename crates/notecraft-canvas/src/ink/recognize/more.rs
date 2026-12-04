//! Fits for the presets the line, ellipse, and polygon fits do not reach: a rounded
//! rectangle, a star (drawn as its outline, or as five chords in one stroke), and a cloud.
//!
//! Like the others, each fit finds a box and a turn, and the confidence comes from how far the
//! stroke strays from the outline of the preset that would replace it. The cloud is the one
//! exception: its preset has shallow lobes, so a hand-drawn cloud is judged by its structure
//! (how many lobes, how even, how deep, and whether they are round with a notch between them).

use std::f32::consts::{PI, TAU};

use notecraft_core::{InkColor, ShapeKind, Vec2};

use super::fits::{ellipse_fit, ellipse_pose, winding, with_confidence};
use super::score;
use super::{Recognition, Trace, MIN_SIZE};

/// A turn within this many degrees of upright is made upright.
const SNAP_DEGREES: f32 = 5.0;

fn frame(degrees: f32) -> (Vec2, Vec2) {
    let (s, c) = degrees.to_radians().sin_cos();
    (Vec2::new(c, s), Vec2::new(-s, c))
}

/// The box of `pts` in the frame turned `degrees`: its center and sides.
pub(super) fn boxed(pts: &[Vec2], degrees: f32) -> (Vec2, f32, f32) {
    let (e, f) = frame(degrees);
    let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in pts {
        u0 = u0.min(p.dot(e));
        u1 = u1.max(p.dot(e));
        v0 = v0.min(p.dot(f));
        v1 = v1.max(p.dot(f));
    }
    (
        e * ((u0 + u1) / 2.0) + f * ((v0 + v1) / 2.0),
        u1 - u0,
        v1 - v0,
    )
}

/// Like [`boxed`], but each side is where the stroke runs along it (the mean of the tenth of
/// the points nearest that side), so wobble does not push the box out.
fn trimmed_box(pts: &[Vec2], degrees: f32) -> (Vec2, f32, f32) {
    let (e, f) = frame(degrees);
    let side = |axis: Vec2| -> (f32, f32) {
        let mut values: Vec<f32> = pts.iter().map(|p| p.dot(axis)).collect();
        values.sort_by(f32::total_cmp);
        let k = (values.len() / 20).max(2).min(values.len());
        let low = values.iter().take(k).sum::<f32>() / k as f32;
        let high = values.iter().rev().take(k).sum::<f32>() / k as f32;
        (low, high)
    };
    let ((u0, u1), (v0, v1)) = (side(e), side(f));
    (
        e * ((u0 + u1) / 2.0) + f * ((v0 + v1) / 2.0),
        u1 - u0,
        v1 - v0,
    )
}

fn recognition(kind: ShapeKind, center: Vec2, w: f32, h: f32, rot: f32) -> Recognition {
    Recognition {
        kind,
        x: center.x - w / 2.0,
        y: center.y - h / 2.0,
        w,
        h,
        rot: rot.rem_euclid(360.0),
        confidence: 0.0,
    }
}

fn centroid(t: &Trace) -> Vec2 {
    t.pts.iter().fold(Vec2::ZERO, |acc, p| acc + *p) / t.pts.len().max(1) as f32
}

/// The turn (degrees, from -36 to 36) that brings a tip of a five-pointed star at angle
/// `phase` (radians) to the top. The tips are 72 degrees apart.
fn tip_turn(phase: f32) -> f32 {
    let step = TAU / 5.0;
    let d = (phase + PI / 2.0).rem_euclid(step);
    let d = if d > step / 2.0 { d - step } else { d };
    let degrees = d.to_degrees();
    if degrees.abs() < SNAP_DEGREES {
        0.0
    } else {
        degrees
    }
}

/// A rounded rectangle: a closed stroke that circles once, with the smallest turned box
/// around it for the box of the preset (whose corners have a radius of a quarter of the
/// shorter side, at most 40 units).
pub(super) fn rounded_rectangle(t: &Trace) -> Option<Recognition> {
    if t.gap() > 0.2 {
        return None;
    }
    let c = centroid(t);
    let (sweep, travel) = winding(t, c);
    if sweep.abs() < 5.2 || sweep.abs() < 0.9 * travel {
        return None;
    }
    // A stroke that runs past where it started is a loop from where the end lands near: the
    // lead-in is left out of the box.
    let end = t.last();
    let lead = t
        .pts
        .iter()
        .take(t.pts.len() / 3)
        .enumerate()
        .min_by(|a, b| end.distance(*a.1).total_cmp(&end.distance(*b.1)))
        .map_or(0, |(i, _)| i);
    let ring = t.pts.get(lead..)?;
    // The turn (0 up to 90 degrees) with the smallest box around the stroke.
    let area = |degrees: f32| {
        let (_, w, h) = boxed(ring, degrees);
        w * h
    };
    let mut best = (f32::MAX, 0.0_f32);
    for step in 0..60 {
        let degrees = step as f32 * 1.5;
        let a = area(degrees);
        if a < best.0 {
            best = (a, degrees);
        }
    }
    for step in -6..=6 {
        let degrees = (best.1 + step as f32 * 0.25).rem_euclid(90.0);
        let a = area(degrees);
        if a < best.0 {
            best = (a, degrees);
        }
    }
    // A turn within a few degrees of upright is tried made upright too; the better one wins.
    let mut turns = vec![best.1];
    if !(SNAP_DEGREES..=90.0 - SNAP_DEGREES).contains(&best.1) {
        turns.insert(0, 0.0);
    }
    turns
        .into_iter()
        .filter_map(|rot| rounded_box(t, ring, rot))
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
}

/// The rounded rectangle for the stroke whose box is turned `rot` degrees.
fn rounded_box(t: &Trace, ring: &[Vec2], rot: f32) -> Option<Recognition> {
    let (center, mut w, mut h) = trimmed_box(ring, rot);
    if w.min(h) < 0.2 * w.max(h) || w.min(h) < MIN_SIZE * 0.4 {
        return None;
    }
    if (w - h).abs() < 0.1 * w.max(h) {
        let side = (w + h) / 2.0;
        (w, h) = (side, side);
    }
    // The corners must be cut: the stroke stays a good way inside each corner of its box
    // (about a tenth of the shorter side for a small preset), where a rectangle's reaches it.
    let (e, f) = frame(rot);
    let mut cut = 0.0_f32;
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = center + e * (sx * w / 2.0) + f * (sy * h / 2.0);
        cut += ring
            .iter()
            .map(|p| p.distance(corner))
            .fold(f32::INFINITY, f32::min);
    }
    if cut / 4.0 < MIN_CUT * w.min(h) {
        return None;
    }
    Some(with_confidence(
        t,
        recognition(ShapeKind::RoundedRectangle, center, w, h, rot),
    ))
}

/// The least share of the shorter side a rounded rectangle's corners are cut by.
const MIN_CUT: f32 = 0.05;

/// The least share of the radius the fifth harmonic of a star's outline must have.
const STAR_AMPLITUDE: f32 = 0.12;

/// The star preset for a five-pointed stroke with its tips at angle `phase` (radians): the
/// box of the stroke in the frame that has a tip pointing up.
fn star_box(t: &Trace, phase: f32) -> Recognition {
    let rot = tip_turn(phase);
    let (center, w, h) = boxed(&t.pts, rot);
    recognition(ShapeKind::Star, center, w, h, rot)
}

/// A star drawn along its outline: the stroke circles a center once, its distance from the
/// center rises and falls five times, and the tips are as far from the center as the preset's.
pub(super) fn star(t: &Trace) -> Option<Recognition> {
    if t.gap() > 0.22 {
        return None;
    }
    let c = centroid(t);
    let (sweep, travel) = winding(t, c);
    if !(5.2..=7.6).contains(&sweep.abs()) || sweep.abs() < 0.9 * travel {
        return None;
    }
    let (mut re, mut im, mut total) = (0.0_f32, 0.0_f32, 0.0_f32);
    let (mut near, mut far) = (f32::MAX, 0.0_f32);
    for p in &t.pts {
        let d = *p - c;
        let (r, angle) = (d.length(), d.y.atan2(d.x));
        re += r * (5.0 * angle).cos();
        im += r * (5.0 * angle).sin();
        total += r;
        near = near.min(r);
        far = far.max(r);
    }
    if total <= f32::EPSILON || (re.hypot(im) / total) < STAR_AMPLITUDE || near > 0.7 * far {
        return None;
    }
    Some(with_confidence(t, star_box(t, im.atan2(re) / 5.0)))
}

/// A star drawn as five chords in one stroke, from a tip around to the tip it began at. The
/// stroke turns twice about the center, and its tips are a fifth of a turn apart. The
/// confidence is the distance from the five chords between the tips of the preset that
/// replaces it.
pub(super) fn pentagram(t: &Trace) -> Option<Recognition> {
    if t.gap() > 0.2 {
        return None;
    }
    let c = centroid(t);
    let mut angles = Vec::with_capacity(t.pts.len());
    let mut previous: Option<f32> = None;
    let (mut unwrapped, mut travel) = (0.0_f32, 0.0_f32);
    for p in &t.pts {
        let angle = (p.y - c.y).atan2(p.x - c.x);
        match previous {
            None => unwrapped = angle,
            Some(prev) => {
                let mut delta = angle - prev;
                if delta > PI {
                    delta -= TAU;
                } else if delta < -PI {
                    delta += TAU;
                }
                unwrapped += delta;
                travel += delta.abs();
            }
        }
        previous = Some(angle);
        angles.push(unwrapped);
    }
    let sweep = angles.last().copied().unwrap_or(0.0) - angles.first().copied().unwrap_or(0.0);
    if !(10.0..=14.8).contains(&sweep.abs()) || sweep.abs() < 0.85 * travel {
        return None;
    }
    let (mut re, mut im, mut total) = (0.0_f32, 0.0_f32, 0.0_f32);
    for (p, angle) in t.pts.iter().zip(&angles) {
        let r = (*p - c).length();
        re += r * (2.5 * angle).cos();
        im += r * (2.5 * angle).sin();
        total += r;
    }
    if total <= f32::EPSILON || (re.hypot(im) / total) < 0.2 {
        return None;
    }
    let mut found = star_box(t, im.atan2(re) / 2.5);
    let shape = found.to_shape("probe", InkColor::BLACK, 1.0);
    let outline = crate::shape::paths(&shape);
    let ring = &outline.first()?.points;
    // The tips are the even corners of the outline; the chords join every second tip.
    let tip = |k: usize| ring.get(2 * (k % 5)).copied();
    let mut chords = Vec::with_capacity(5);
    for k in 0..5 {
        chords.push((tip(2 * k)?, tip(2 * k + 2)?));
    }
    found.confidence = score::confidence(score::error_segments(&chords, t));
    Some(found)
}

/// What the lobes of a cloud's outline look like.
struct Lobes {
    /// The middle height of a lobe, in units of the mean radius.
    depth: f32,
    /// The longest gap between lobes over the shortest.
    uneven: f32,
    /// How much sharper the notches are than the lobes' tops.
    cusp: f32,
}

/// The extremes of `profile` that stand out by at least `delta`: (index, value, is a peak).
fn extremes(profile: &[f32], delta: f32) -> Vec<(usize, f32, bool)> {
    let mut out: Vec<(usize, f32, bool)> = Vec::new();
    let Some(&first) = profile.first() else {
        return out;
    };
    let (mut top, mut low) = ((0usize, first), (0usize, first));
    for (i, &v) in profile.iter().enumerate().skip(1) {
        if v > top.1 {
            top = (i, v);
        }
        if v < low.1 {
            low = (i, v);
        }
        match out.last().map(|e| e.2) {
            None => {
                if top.1 - v > delta {
                    out.push((top.0, top.1, true));
                    low = (i, v);
                } else if v - low.1 > delta {
                    out.push((low.0, low.1, false));
                    top = (i, v);
                }
            }
            Some(true) => {
                if v - low.1 > delta {
                    out.push((low.0, low.1, false));
                    top = (i, v);
                }
            }
            Some(false) => {
                if top.1 - v > delta {
                    out.push((top.0, top.1, true));
                    low = (i, v);
                }
            }
        }
    }
    out
}

/// Describe the lobes of a cloud outline, or `None` when `profile` (the radius around the
/// stroke) does not have between 5 and 12 of them.
fn lobes(profile: &[f32]) -> Option<Lobes> {
    let marks = extremes(profile, 0.045);
    // The first and last marks may be the two halves of a lobe the stroke began in the middle
    // of, so only the marks between them count.
    let inner = marks.get(1..marks.len().checked_sub(1)?)?;
    let peaks: Vec<usize> = inner.iter().filter(|m| m.2).map(|m| m.0).collect();
    let notches: Vec<usize> = inner.iter().filter(|m| !m.2).map(|m| m.0).collect();
    let count = peaks.len();
    if !(4..=12).contains(&count) || notches.len().abs_diff(count) > 1 {
        return None;
    }
    let gaps: Vec<f32> = peaks
        .windows(2)
        .filter_map(|w| Some((*w.get(1)? - *w.first()?) as f32))
        .collect();
    let (shortest, longest) = gaps
        .iter()
        .fold((f32::MAX, 0.0_f32), |(lo, hi), g| (lo.min(*g), hi.max(*g)));
    if shortest < 3.0 {
        return None;
    }
    let mut depths: Vec<f32> = Vec::new();
    for pair in inner.windows(2) {
        if let [a, b] = pair {
            depths.push((a.1 - b.1).abs());
        }
    }
    depths.sort_by(f32::total_cmp);
    let depth = depths.get(depths.len() / 2).copied()?;
    // The second difference at each mark, over a reach of a sixth of the gap between lobes.
    let reach = ((longest + shortest) / 12.0).round().max(2.0) as usize;
    let bend = |i: usize| -> Option<f32> {
        let before = *profile.get(i.checked_sub(reach)?)?;
        let after = *profile.get(i + reach)?;
        Some(before + after - 2.0 * *profile.get(i)?)
    };
    let mean = |marks: &[usize], sign: f32| -> f32 {
        let values: Vec<f32> = marks.iter().filter_map(|&i| bend(i)).collect();
        if values.is_empty() {
            return 0.0;
        }
        sign * values.iter().sum::<f32>() / values.len() as f32
    };
    let notch_bend = mean(&notches, 1.0);
    let top_bend = mean(&peaks, -1.0).max(0.02);
    Some(Lobes {
        depth,
        uneven: longest / shortest.max(1.0),
        cusp: notch_bend / top_bend,
    })
}

/// A cloud: an ellipse-like closed stroke whose radius swells into 5 to 12 even, round lobes
/// with a notch between each pair. The confidence is the weakest of how even the lobes are,
/// how deep, and how much sharper the notches are than the lobe tops (a polygon's corners and
/// a star's tips are sharp at the top, so they are not clouds), from 0.55 to 1.
pub(super) fn cloud(t: &Trace) -> Option<Recognition> {
    let fit = ellipse_fit(t, 0.3)?;
    let found = lobes(&fit.normalized)?;
    if !(0.06..=0.5).contains(&found.depth) {
        return None;
    }
    let even = (1.0 - (found.uneven - 1.0) / 1.0).clamp(0.0, 1.0);
    let round = ((found.cusp - 1.6) / 2.4).clamp(0.0, 1.0);
    let deep = ((found.depth - 0.06) / 0.08).clamp(0.0, 1.0);
    let quality = even.min(round).min(deep);
    let (a, b, degrees) = ellipse_pose(fit.theta, fit.a, fit.b);
    let mut out = recognition(ShapeKind::Cloud, fit.c, 2.0 * a, 2.0 * b, degrees);
    out.confidence = 0.55 + 0.45 * quality;
    Some(out)
}
