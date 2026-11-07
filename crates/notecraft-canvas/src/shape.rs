//! Shape geometry: the outline of each of the 16 presets, the area a fill covers, hit testing,
//! the resize and rotate handles, and the maths a drag uses (docs/architecture.md section 10.7).
//!
//! A shape is a box (`x`, `y`, `w`, `h`) turned `rot` degrees about its center
//! ([`notecraft_core::Shape`]). Every preset is first built in the box's own frame, with the
//! origin at the center and the axes unturned, and then turned and moved onto the page. Curves
//! are flattened to polylines here, so the UI paints and the tests measure the same points.
//! Nothing in this module touches egui.

use notecraft_core::geometry::distance_to_segment;
use notecraft_core::shape::{MAX_SHAPES, MIN_SHAPE_SIDE};
use notecraft_core::{Aabb, Shape, ShapeKind, Vec2};

/// Segments in a flattened ellipse.
const ELLIPSE_SEGMENTS: usize = 64;
/// Segments in a flattened corner of a rounded rectangle.
const CORNER_SEGMENTS: usize = 8;
/// Points in the outline of the cloud.
const CLOUD_POINTS: usize = 96;
/// Degrees between the angles a held Shift rotates to.
pub const ROTATE_SNAP_DEGREES: f32 = 15.0;

/// One part of a shape's drawing: a polyline, closed or not, or a filled arrow head.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapePath {
    pub points: Vec<Vec2>,
    /// The last point joins the first.
    pub closed: bool,
    /// An arrow head: filled with the stroke color (not the shape's fill).
    pub head: bool,
}

impl ShapePath {
    fn line(points: Vec<Vec2>) -> Self {
        Self {
            points,
            closed: false,
            head: false,
        }
    }

    fn ring(points: Vec<Vec2>) -> Self {
        Self {
            points,
            closed: true,
            head: false,
        }
    }

    fn head(points: Vec<Vec2>) -> Self {
        Self {
            points,
            closed: true,
            head: true,
        }
    }
}

fn rotate(v: Vec2, degrees: f32) -> Vec2 {
    let (s, c) = degrees.to_radians().sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// The point `local` of the box frame (origin at the center, axes unturned) on the page.
pub fn to_page(shape: &Shape, local: Vec2) -> Vec2 {
    shape.center() + rotate(local, shape.rot)
}

/// The page point `page` in the box frame of `shape`.
pub fn to_local(shape: &Shape, page: Vec2) -> Vec2 {
    rotate(page - shape.center(), -shape.rot)
}

/// A regular polygon or star in the unit circle, scaled so its extent fills the box
/// `w` by `h` exactly (so a pentagon touches all four sides of its box).
fn fitted(unit: &[Vec2], w: f32, h: f32) -> Vec<Vec2> {
    let mut lo = Vec2::new(f32::MAX, f32::MAX);
    let mut hi = Vec2::new(f32::MIN, f32::MIN);
    for p in unit {
        lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    let span = Vec2::new(
        (hi.x - lo.x).max(f32::EPSILON),
        (hi.y - lo.y).max(f32::EPSILON),
    );
    unit.iter()
        .map(|p| {
            Vec2::new(
                ((p.x - lo.x) / span.x - 0.5) * w,
                ((p.y - lo.y) / span.y - 0.5) * h,
            )
        })
        .collect()
}

fn ellipse_points(w: f32, h: f32, count: usize) -> Vec<Vec2> {
    (0..count)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / count as f32;
            Vec2::new(w / 2.0 * t.cos(), h / 2.0 * t.sin())
        })
        .collect()
}

fn rounded_rectangle(w: f32, h: f32) -> Vec<Vec2> {
    let r = (w.min(h) * 0.25).min(40.0);
    let (hw, hh) = (w / 2.0, h / 2.0);
    let mut out = Vec::with_capacity(4 * (CORNER_SEGMENTS + 1));
    // Each corner: its arc center and the angle the arc starts at (clockwise on screen).
    let corners = [
        (Vec2::new(hw - r, -hh + r), -90.0_f32),
        (Vec2::new(hw - r, hh - r), 0.0),
        (Vec2::new(-hw + r, hh - r), 90.0),
        (Vec2::new(-hw + r, -hh + r), 180.0),
    ];
    for (center, start) in corners {
        for i in 0..=CORNER_SEGMENTS {
            let a = (start + 90.0 * i as f32 / CORNER_SEGMENTS as f32).to_radians();
            out.push(Vec2::new(center.x + r * a.cos(), center.y + r * a.sin()));
        }
    }
    out
}

fn star_points(w: f32, h: f32) -> Vec<Vec2> {
    let unit: Vec<Vec2> = (0..10)
        .map(|k| {
            let radius = if k % 2 == 0 { 1.0 } else { 0.382 };
            let a = (-90.0 + 36.0 * k as f32).to_radians();
            Vec2::new(radius * a.cos(), radius * a.sin())
        })
        .collect();
    fitted(&unit, w, h)
}

fn pentagon_points(w: f32, h: f32) -> Vec<Vec2> {
    let unit: Vec<Vec2> = (0..5)
        .map(|k| {
            let a = (-90.0 + 72.0 * k as f32).to_radians();
            Vec2::new(a.cos(), a.sin())
        })
        .collect();
    fitted(&unit, w, h)
}

/// A scalloped outline: an ellipse whose radius swells into eight lobes with a notch between
/// each pair. Star-shaped about the center, so it is a simple polygon.
fn cloud_points(w: f32, h: f32) -> Vec<Vec2> {
    (0..CLOUD_POINTS)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / CLOUD_POINTS as f32;
            let r = 0.8 + 0.2 * (4.0 * t).cos().abs();
            Vec2::new(w / 2.0 * r * t.cos(), h / 2.0 * r * t.sin())
        })
        .collect()
}

/// The size of an arrow head on a line of `length` drawn `width` wide.
fn head_size(width: f32, length: f32) -> f32 {
    (6.0 + 3.0 * width).min(length * 0.5).max(0.0)
}

/// An arrow head with its tip at `tip`, pointing along `dir` (a unit vector), and the point
/// where the shaft should end so it does not poke through the tip.
fn arrow_head(tip: Vec2, dir: Vec2, size: f32) -> (ShapePath, Vec2) {
    let back = tip - dir * size;
    let side = Vec2::new(-dir.y, dir.x) * (size * 0.45);
    let path = ShapePath::head(vec![tip, back + side, back - side]);
    (path, tip - dir * (size * 0.8))
}

fn unit_toward(from: Vec2, to: Vec2) -> Option<Vec2> {
    let d = to - from;
    let len = d.length();
    (len > f32::EPSILON).then(|| d / len)
}

/// A shaft from `a` to `b`, with an arrow head at either end.
fn arrow_line(a: Vec2, b: Vec2, width: f32, at_start: bool, at_end: bool) -> Vec<ShapePath> {
    let length = a.distance(b);
    let size = head_size(width, length);
    let mut out = Vec::new();
    let (mut from, mut to) = (a, b);
    if let Some(dir) = unit_toward(a, b) {
        if at_end {
            let (head, end) = arrow_head(b, dir, size);
            to = end;
            out.push(head);
        }
        if at_start {
            let (head, end) = arrow_head(a, -dir, size);
            from = end;
            out.push(head);
        }
    }
    out.insert(0, ShapePath::line(vec![from, to]));
    out
}

/// The drawing of `shape` in its own box frame (origin at the center, axes unturned).
pub fn local_paths(shape: &Shape) -> Vec<ShapePath> {
    let (w, h) = (shape.w, shape.h);
    let (hw, hh) = (w / 2.0, h / 2.0);
    let p = Vec2::new;
    match shape.kind {
        ShapeKind::Line => arrow_line(p(-hw, -hh), p(hw, hh), shape.width, false, false),
        ShapeKind::Arrow => arrow_line(p(-hw, -hh), p(hw, hh), shape.width, false, true),
        ShapeKind::DoubleArrow => arrow_line(p(-hw, -hh), p(hw, hh), shape.width, true, true),
        ShapeKind::Rectangle => vec![ShapePath::ring(vec![
            p(-hw, -hh),
            p(hw, -hh),
            p(hw, hh),
            p(-hw, hh),
        ])],
        ShapeKind::RoundedRectangle => vec![ShapePath::ring(rounded_rectangle(w, h))],
        ShapeKind::Ellipse => vec![ShapePath::ring(ellipse_points(w, h, ELLIPSE_SEGMENTS))],
        ShapeKind::Triangle => vec![ShapePath::ring(vec![p(0.0, -hh), p(hw, hh), p(-hw, hh)])],
        ShapeKind::RightTriangle => {
            vec![ShapePath::ring(vec![p(-hw, -hh), p(hw, hh), p(-hw, hh)])]
        }
        ShapeKind::Diamond => vec![ShapePath::ring(vec![
            p(0.0, -hh),
            p(hw, 0.0),
            p(0.0, hh),
            p(-hw, 0.0),
        ])],
        ShapeKind::Pentagon => vec![ShapePath::ring(pentagon_points(w, h))],
        ShapeKind::Hexagon => vec![ShapePath::ring(vec![
            p(-hw / 2.0, -hh),
            p(hw / 2.0, -hh),
            p(hw, 0.0),
            p(hw / 2.0, hh),
            p(-hw / 2.0, hh),
            p(-hw, 0.0),
        ])],
        ShapeKind::Parallelogram => vec![ShapePath::ring(vec![
            p(-hw / 2.0, -hh),
            p(hw, -hh),
            p(hw / 2.0, hh),
            p(-hw, hh),
        ])],
        ShapeKind::Trapezoid => vec![ShapePath::ring(vec![
            p(-hw * 0.6, -hh),
            p(hw * 0.6, -hh),
            p(hw, hh),
            p(-hw, hh),
        ])],
        ShapeKind::Star => vec![ShapePath::ring(star_points(w, h))],
        ShapeKind::Cloud => vec![ShapePath::ring(cloud_points(w, h))],
        ShapeKind::Axes => {
            // The origin is the bottom left; the y axis points up and the x axis right.
            let size = head_size(shape.width, w.min(h)).min(w.min(h) * 0.3);
            // The axes sit half a head inside the box, so the heads stay in it.
            let inset = size * 0.5;
            let origin = p(-hw + inset, hh - inset);
            let (mut up, mut right) = (p(-hw + inset, -hh), p(hw, hh - inset));
            let mut out = Vec::new();
            let (head, end) = arrow_head(up, Vec2::new(0.0, -1.0), size);
            up = end;
            out.push(head);
            let (head, end) = arrow_head(right, Vec2::new(1.0, 0.0), size);
            right = end;
            out.push(head);
            out.insert(0, ShapePath::line(vec![up, origin, right]));
            out
        }
    }
}

/// The drawing of `shape` on the page: [`local_paths`] turned and moved.
pub fn paths(shape: &Shape) -> Vec<ShapePath> {
    local_paths(shape)
        .into_iter()
        .map(|mut path| {
            for point in &mut path.points {
                *point = to_page(shape, *point);
            }
            path
        })
        .collect()
}

/// The outline of the area a fill covers, in the box frame, or `None` for a line or the axes.
pub fn local_fill_area(shape: &Shape) -> Option<Vec<Vec2>> {
    if !shape.kind.is_closed() {
        return None;
    }
    local_paths(shape)
        .into_iter()
        .find(|path| path.closed && !path.head)
        .map(|path| path.points)
}

/// The outline of the area a fill covers, on the page.
pub fn fill_area(shape: &Shape) -> Option<Vec<Vec2>> {
    local_fill_area(shape).map(|points| points.into_iter().map(|p| to_page(shape, p)).collect())
}

fn cross(o: Vec2, a: Vec2, b: Vec2) -> f32 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

fn in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let (d1, d2, d3) = (cross(a, b, p), cross(b, c, p), cross(c, a, p));
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// Whether `p` is inside the polygon `poly` (even-odd rule).
pub fn point_in_polygon(poly: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let mut prev = match poly.last() {
        Some(last) => *last,
        None => return false,
    };
    for &cur in poly {
        if (cur.y > p.y) != (prev.y > p.y)
            && p.x < (prev.x - cur.x) * (p.y - cur.y) / (prev.y - cur.y) + cur.x
        {
            inside = !inside;
        }
        prev = cur;
    }
    inside
}

/// Triangles (indices into `poly`) that cover a simple polygon, by ear clipping. A polygon that
/// is not simple, or has fewer than three points, gives what could be cut (possibly nothing);
/// the work is bounded by the square of the point count.
pub fn triangulate(poly: &[Vec2]) -> Vec<[u32; 3]> {
    let n = poly.len();
    if n < 3 || n > 4096 {
        return Vec::new();
    }
    let area: f32 = poly
        .iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    let mut order: Vec<usize> = (0..n).collect();
    if area < 0.0 {
        order.reverse();
    }
    let at = |i: usize| poly.get(i).copied().unwrap_or(Vec2::ZERO);
    let mut out = Vec::with_capacity(n - 2);
    let mut guard = n * n;
    while order.len() > 3 && guard > 0 {
        guard -= 1;
        let m = order.len();
        let mut clipped = false;
        for k in 0..m {
            let (Some(&i0), Some(&i1), Some(&i2)) = (
                order.get((k + m - 1) % m),
                order.get(k),
                order.get((k + 1) % m),
            ) else {
                continue;
            };
            let (a, b, c) = (at(i0), at(i1), at(i2));
            if cross(a, b, c) <= f32::EPSILON {
                continue;
            }
            let blocked = order
                .iter()
                .filter(|&&j| j != i0 && j != i1 && j != i2)
                .any(|&j| in_triangle(at(j), a, b, c));
            if blocked {
                continue;
            }
            out.push([i0 as u32, i1 as u32, i2 as u32]);
            order.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            // Not a simple polygon: drop the flattest corner so the loop always ends.
            order.remove(0);
        }
    }
    if let [a, b, c] = order[..] {
        out.push([a as u32, b as u32, c as u32]);
    }
    out
}

/// The box around the drawn shape on the page, with half the outline width added.
pub fn bounds(shape: &Shape) -> Aabb {
    let mut points = paths(shape).into_iter().flat_map(|path| path.points);
    let first = points.next().unwrap_or_else(|| shape.center());
    points
        .fold(Aabb::from_point(first), Aabb::include)
        .inflate(shape.width / 2.0)
}

fn polyline_distance(points: &[Vec2], closed: bool, p: Vec2) -> f32 {
    let mut best = f32::INFINITY;
    let mut prev = match points.first() {
        Some(first) => *first,
        None => return best,
    };
    if points.len() == 1 {
        return p.distance(prev);
    }
    for &next in points.iter().skip(1) {
        best = best.min(distance_to_segment(p, prev, next));
        prev = next;
    }
    if closed {
        if let Some(first) = points.first() {
            best = best.min(distance_to_segment(p, prev, *first));
        }
    }
    best
}

/// Whether `point` (page units) is on `shape`: within `reach` of its outline (plus half the
/// outline width), inside an arrow head, or inside a filled shape. An outline-only shape is
/// not hit from its empty inside, as in OneNote.
pub fn hit_test(shape: &Shape, point: Vec2, reach: f32) -> bool {
    let reach = if reach.is_finite() {
        reach.max(0.0)
    } else {
        0.0
    };
    let local = to_local(shape, point);
    let slack = shape.width / 2.0 + reach;
    for path in local_paths(shape) {
        if path.head {
            let [a, b, c] = match path.points[..] {
                [a, b, c] => [a, b, c],
                _ => continue,
            };
            if in_triangle(local, a, b, c) || polyline_distance(&path.points, true, local) <= slack
            {
                return true;
            }
        } else if polyline_distance(&path.points, path.closed, local) <= slack {
            return true;
        }
    }
    shape.fill.is_some_and(|fill| fill.0[3] > 0)
        && local_fill_area(shape).is_some_and(|area| point_in_polygon(&area, local))
}

/// A handle on a selected shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// A corner or an edge middle. `sx` and `sy` are -1 for the left and top, 1 for the right
    /// and bottom, and 0 for the middle of an edge (that axis does not change).
    Resize { sx: i8, sy: i8 },
    /// One end of a line: 0 is where it starts, 1 where it ends.
    Endpoint(u8),
    /// The knob above the shape.
    Rotate,
}

/// The eight resize handles of a box, corners first.
const RESIZE_HANDLES: [(i8, i8); 8] = [
    (-1, -1),
    (1, -1),
    (1, 1),
    (-1, 1),
    (0, -1),
    (1, 0),
    (0, 1),
    (-1, 0),
];

/// The handles of `shape` and where they are on the page. `knob` is how far (page units) the
/// rotate handle sits past the shape's top edge, or past the middle of a line.
pub fn handles(shape: &Shape, knob: f32) -> Vec<(Handle, Vec2)> {
    let (hw, hh) = (shape.w / 2.0, shape.h / 2.0);
    let mut out = Vec::new();
    let rotate_at;
    if shape.kind.is_line() {
        out.push((Handle::Endpoint(0), to_page(shape, Vec2::new(-hw, -hh))));
        out.push((Handle::Endpoint(1), to_page(shape, Vec2::new(hw, hh))));
        let length = Vec2::new(shape.w, shape.h).length();
        let dir = if length > f32::EPSILON {
            Vec2::new(shape.w, shape.h) / length
        } else {
            Vec2::new(1.0, 0.0)
        };
        let normal = Vec2::new(dir.y, -dir.x);
        let normal = if normal.y > 0.0 || (normal.y == 0.0 && normal.x < 0.0) {
            -normal
        } else {
            normal
        };
        rotate_at = normal * knob;
    } else {
        for (sx, sy) in RESIZE_HANDLES {
            let local = Vec2::new(f32::from(sx) * hw, f32::from(sy) * hh);
            out.push((Handle::Resize { sx, sy }, to_page(shape, local)));
        }
        rotate_at = Vec2::new(0.0, -hh - knob);
    }
    out.push((Handle::Rotate, to_page(shape, rotate_at)));
    out
}

/// A line as its two end points on the page.
pub fn endpoints(shape: &Shape) -> (Vec2, Vec2) {
    let (hw, hh) = (shape.w / 2.0, shape.h / 2.0);
    (
        to_page(shape, Vec2::new(-hw, -hh)),
        to_page(shape, Vec2::new(hw, hh)),
    )
}

/// A line with end points `a` and `b` on the page, turned 0 degrees. Other kinds keep their
/// box.
fn line_between(shape: &Shape, a: Vec2, b: Vec2) -> Shape {
    Shape {
        x: a.x,
        y: a.y,
        w: b.x - a.x,
        h: b.y - a.y,
        rot: 0.0,
        ..shape.clone()
    }
    .bounded()
}

/// The shape after dragging `handle` to the page point `pointer`. The opposite corner (or edge)
/// stays where it is on the page; the rotation does not change. With `keep_ratio`, a corner
/// handle keeps the shape's proportions. A line's end point follows the pointer, and with
/// `keep_ratio` the line snaps to a multiple of 45 degrees. The rotate handle changes nothing
/// here (see [`rotation_for`]).
pub fn resized(shape: &Shape, handle: Handle, pointer: Vec2, keep_ratio: bool) -> Shape {
    if !pointer.is_finite() {
        return shape.clone();
    }
    match handle {
        Handle::Rotate => shape.clone(),
        Handle::Endpoint(which) => {
            let (a, b) = endpoints(shape);
            let (fixed, moving) = if which == 0 { (b, a) } else { (a, b) };
            let _ = moving;
            let target = if keep_ratio {
                snap_direction(fixed, pointer)
            } else {
                pointer
            };
            if which == 0 {
                line_between(shape, target, fixed)
            } else {
                line_between(shape, fixed, target)
            }
        }
        Handle::Resize { sx, sy } => {
            let q = to_local(shape, pointer);
            let (hw, hh) = (shape.w / 2.0, shape.h / 2.0);
            let axis = |side: i8, half: f32, value: f32| -> (f32, f32) {
                // (new length, new center) along one axis in the box frame.
                if side == 0 {
                    return (half * 2.0, 0.0);
                }
                let anchor = -f32::from(side) * half;
                let delta = value - anchor;
                let sign = if delta < 0.0 { -1.0 } else { 1.0 };
                let length = delta.abs().max(MIN_SHAPE_SIDE);
                (length, anchor + sign * length / 2.0)
            };
            let (mut new_w, mut cx) = axis(sx, hw, q.x);
            let (mut new_h, mut cy) = axis(sy, hh, q.y);
            if keep_ratio && sx != 0 && sy != 0 && shape.w > 0.0 && shape.h > 0.0 {
                let scale = (new_w / shape.w).max(new_h / shape.h);
                let (w2, h2) = (shape.w * scale, shape.h * scale);
                // Grow away from the anchor, toward the side the pointer is on.
                let anchor = Vec2::new(-f32::from(sx) * hw, -f32::from(sy) * hh);
                let sign = |delta: f32| if delta < 0.0 { -1.0 } else { 1.0 };
                cx = anchor.x + sign(q.x - anchor.x) * w2 / 2.0;
                cy = anchor.y + sign(q.y - anchor.y) * h2 / 2.0;
                new_w = w2;
                new_h = h2;
            }
            let center = to_page(shape, Vec2::new(cx, cy));
            Shape {
                x: center.x - new_w / 2.0,
                y: center.y - new_h / 2.0,
                w: new_w,
                h: new_h,
                ..shape.clone()
            }
            .bounded()
        }
    }
}

/// The point at the length of `from` to `to`, but along the nearest multiple of 45 degrees.
pub fn snap_direction(from: Vec2, to: Vec2) -> Vec2 {
    let d = to - from;
    let length = d.length();
    if !length.is_finite() || length <= f32::EPSILON {
        return to;
    }
    let step = std::f32::consts::FRAC_PI_4;
    let angle = (d.y.atan2(d.x) / step).round() * step;
    from + Vec2::new(angle.cos(), angle.sin()) * length
}

/// The second corner of a shape dragged out from `a` to `b` while Shift is held: a line snaps
/// to a multiple of 45 degrees, anything else becomes square (a circle, a square, an
/// equilateral-looking triangle), growing toward `b`.
pub fn constrained_corner(kind: ShapeKind, a: Vec2, b: Vec2) -> Vec2 {
    if kind.is_line() {
        return snap_direction(a, b);
    }
    let d = b - a;
    let side = d.x.abs().max(d.y.abs());
    let sign = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
    Vec2::new(a.x + sign(d.x) * side, a.y + sign(d.y) * side)
}

/// The degrees to turn `shape` so its rotate handle follows the pointer from page point `from`
/// (where the drag began) to `to`, clockwise, from -180 to 180. With `snap`, the shape's
/// resulting angle (a line's direction) lands on a multiple of [`ROTATE_SNAP_DEGREES`].
pub fn rotation_for(shape: &Shape, from: Vec2, to: Vec2, snap: bool) -> f32 {
    let c = shape.center();
    let (a, b) = (from - c, to - c);
    if !from.is_finite()
        || !to.is_finite()
        || a.length() <= f32::EPSILON
        || b.length() <= f32::EPSILON
    {
        return 0.0;
    }
    let mut delta = (b.y.atan2(b.x) - a.y.atan2(a.x)).to_degrees();
    while delta > 180.0 {
        delta -= 360.0;
    }
    while delta <= -180.0 {
        delta += 360.0;
    }
    if snap {
        let current = if shape.kind.is_line() {
            shape.h.atan2(shape.w).to_degrees()
        } else {
            shape.rot
        };
        let target = ((current + delta) / ROTATE_SNAP_DEGREES).round() * ROTATE_SNAP_DEGREES;
        delta = target - current;
    }
    delta
}

/// `shape` turned `degrees` clockwise about its center. A box shape keeps its box and changes
/// `rot`; a line turns its end points (its rotation stays 0).
pub fn rotate_shape(shape: &Shape, degrees: f32) -> Shape {
    if !degrees.is_finite() {
        return shape.clone();
    }
    if shape.kind.is_line() {
        let c = shape.center();
        let (a, b) = endpoints(shape);
        let a = c + rotate(a - c, degrees);
        let b = c + rotate(b - c, degrees);
        return line_between(shape, a, b);
    }
    shape.rotated_by(degrees)
}

/// A shape's id numbering: the highest number after the prefix `sh`, plus one.
fn next_number(shapes: &[Shape]) -> u64 {
    shapes
        .iter()
        .filter_map(|s| s.id.strip_prefix("sh")?.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

/// The shapes of one page, back to front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeLayer {
    shapes: Vec<Shape>,
}

impl ShapeLayer {
    pub fn new() -> Self {
        Self::default()
    }

    /// A layer of `shapes`, each forced into range; extras past the page limit and repeats of
    /// an id are dropped.
    pub fn from_shapes(shapes: impl IntoIterator<Item = Shape>) -> Self {
        let mut layer = Self::new();
        for shape in shapes {
            layer.add(shape);
        }
        layer
    }

    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    /// Where the shape with `id` is in paint order (0 is the back).
    pub fn position(&self, id: &str) -> Option<usize> {
        self.shapes.iter().position(|s| s.id == id)
    }

    /// An id no shape here uses, such as `sh4`.
    pub fn next_id(&self) -> String {
        format!("sh{}", next_number(&self.shapes))
    }

    /// Add a shape on top. False, changing nothing, when the page is full or the id is used.
    pub fn add(&mut self, shape: Shape) -> bool {
        self.insert(self.shapes.len(), shape)
    }

    /// Put a shape at `index` in paint order (past the end means on top). False, changing
    /// nothing, when the page is full or the id is used.
    pub fn insert(&mut self, index: usize, shape: Shape) -> bool {
        let shape = shape.bounded();
        if self.shapes.len() >= MAX_SHAPES || shape.id.is_empty() || self.get(&shape.id).is_some() {
            return false;
        }
        let at = index.min(self.shapes.len());
        self.shapes.insert(at, shape);
        true
    }

    /// Take out the shape with `id` and return it.
    pub fn remove(&mut self, id: &str) -> Option<Shape> {
        let at = self.position(id)?;
        Some(self.shapes.remove(at))
    }

    /// Replace the shape at `index` with `shape` (same id). False when there is none there or
    /// the id differs.
    pub fn replace(&mut self, index: usize, shape: Shape) -> bool {
        let shape = shape.bounded();
        match self.shapes.get_mut(index) {
            Some(slot) if slot.id == shape.id => {
                *slot = shape;
                true
            }
            _ => false,
        }
    }

    /// The topmost shape hit by `point`, within `reach` of its outline.
    pub fn topmost_at(&self, point: Vec2, reach: f32) -> Option<&Shape> {
        self.shapes
            .iter()
            .rev()
            .find(|shape| hit_test(shape, point, reach))
    }

    /// The shapes whose bounds overlap `area`, back to front.
    pub fn shapes_in(&self, area: Aabb) -> impl Iterator<Item = &Shape> {
        self.shapes
            .iter()
            .filter(move |shape| bounds(shape).intersects(area))
    }
}

#[cfg(test)]
#[path = "shape_tests.rs"]
mod tests;
