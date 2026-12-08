//! Recognizer tests on synthetic strokes: clean and wobbly, turned, different sizes, drawn in
//! either direction from different starting corners, closed with a gap or an overshoot. The
//! accuracy table at the end is printed with `cargo test -p notecraft-canvas accuracy_table --
//! --nocapture` and copied into docs/architecture.md section 10.5.

use notecraft_core::{InkPoint, ShapeKind, Vec2};

use super::*;

/// A small deterministic random source (a linear congruential generator).
struct Rng(u64);

impl Rng {
    /// A number from -1 to 1.
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0
    }
}

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn turned(p: Vec2, degrees: f32) -> Vec2 {
    let (s, c) = degrees.to_radians().sin_cos();
    v(p.x * c - p.y * s, p.x * s + p.y * c)
}

/// Sample a polyline every `spacing` units (varying by 30 percent), adding a smooth wobble of
/// about `wobble` units: the way a hand drifts off the line it means to follow.
fn walk(path: &[Vec2], spacing: f32, wobble: f32, rng: &mut Rng) -> Vec<InkPoint> {
    let mut out = Vec::new();
    let mut drift = Vec2::ZERO;
    let mut emit = |p: Vec2, rng: &mut Rng| {
        drift = drift * 0.85 + v(rng.next(), rng.next()) * (wobble * 0.55);
        let d = if drift.length() > wobble * 1.3 {
            drift * (wobble * 1.3 / drift.length())
        } else {
            drift
        };
        out.push(InkPoint::new(p.x + d.x, p.y + d.y, 0.6));
    };
    if let Some(first) = path.first() {
        emit(*first, rng);
    }
    let mut carry = 0.0_f32;
    for pair in path.windows(2) {
        let [a, b] = pair else { continue };
        let len = a.distance(*b);
        if len <= 1e-4 {
            continue;
        }
        let mut at = spacing * (0.7 + 0.6 * (rng.next() * 0.5 + 0.5)) - carry;
        while at < len {
            emit(*a + (*b - *a) * (at / len), rng);
            at += spacing * (0.7 + 0.6 * (rng.next() * 0.5 + 0.5));
        }
        carry = len - (at - spacing);
        carry = carry.clamp(0.0, spacing);
    }
    if let Some(last) = path.last() {
        emit(*last, rng);
    }
    out
}

/// The path of a closed outline drawn from corner `start`, `ccw` or not, covering
/// `1 + close` times its perimeter (a negative `close` stops short and leaves a gap).
fn closed_path(verts: &[Vec2], start: usize, ccw: bool, close: f32) -> Vec<Vec2> {
    let mut ring: Vec<Vec2> = verts.to_vec();
    if ccw {
        ring.reverse();
    }
    let n = ring.len();
    let perimeter: f32 = (0..n).map(|i| ring[i].distance(ring[(i + 1) % n])).sum();
    let mut budget = perimeter * (1.0 + close);
    let mut path = vec![ring[start % n]];
    let mut i = start % n;
    while budget > 0.0 {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let len = a.distance(b);
        if len >= budget {
            path.push(a + (b - a) * (budget / len));
            break;
        }
        path.push(b);
        budget -= len;
        i = (i + 1) % n;
    }
    path
}

fn ellipse_ring(c: Vec2, a: f32, b: f32, rot: f32) -> Vec<Vec2> {
    (0..72)
        .map(|k| {
            let t = (k as f32 / 72.0) * std::f32::consts::TAU;
            c + turned(v(a * t.cos(), b * t.sin()), rot)
        })
        .collect()
}

fn rect_ring(c: Vec2, w: f32, h: f32, rot: f32) -> Vec<Vec2> {
    [
        v(-w / 2.0, -h / 2.0),
        v(w / 2.0, -h / 2.0),
        v(w / 2.0, h / 2.0),
        v(-w / 2.0, h / 2.0),
    ]
    .iter()
    .map(|p| c + turned(*p, rot))
    .collect()
}

fn ring_of(c: Vec2, local: &[Vec2], rot: f32) -> Vec<Vec2> {
    local.iter().map(|p| c + turned(*p, rot)).collect()
}

/// A shaft from `a` to `b` with a head at `b` (and at `a` for a double arrow), drawn as one
/// stroke: along the shaft, out to a barb, back to the tip, out to the other barb.
fn arrow_path(a: Vec2, b: Vec2, double: bool, flip: bool) -> Vec<Vec2> {
    let s = a.distance(b);
    let dir = (b - a) / s;
    let barb = |tip: Vec2, dir: Vec2, side: f32| tip - turned(dir, side * 28.0) * (0.24 * s);
    let mut path = Vec::new();
    if double {
        path.extend([barb(a, -dir, 1.0), a, barb(a, -dir, -1.0), a]);
    } else {
        path.push(a);
    }
    path.extend([b, barb(b, dir, 1.0), b, barb(b, dir, -1.0)]);
    if flip {
        path.reverse();
    }
    path
}

const TAU_F: f32 = std::f32::consts::TAU;

/// A rounded rectangle with corner radius `radius`, turned `rot` degrees.
fn rounded_ring(c: Vec2, w: f32, h: f32, radius: f32, rot: f32) -> Vec<Vec2> {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let corners = [
        (v(hw - radius, -hh + radius), -90.0_f32),
        (v(hw - radius, hh - radius), 0.0),
        (v(-hw + radius, hh - radius), 90.0),
        (v(-hw + radius, -hh + radius), 180.0),
    ];
    let mut out = Vec::new();
    for (center, start) in corners {
        for i in 0..=8 {
            let a = (start + 90.0 * i as f32 / 8.0).to_radians();
            out.push(c + turned(center + v(a.cos(), a.sin()) * radius, rot));
        }
    }
    out
}

fn size_of(points: &[InkPoint]) -> f32 {
    let (mut lo, mut hi) = (v(f32::MAX, f32::MAX), v(f32::MIN, f32::MIN));
    for p in points {
        lo = v(lo.x.min(p.x), lo.y.min(p.y));
        hi = v(hi.x.max(p.x), hi.y.max(p.y));
    }
    lo.distance(hi)
}

/// What a sample is, for the accuracy table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Line,
    Arrow,
    DoubleArrow,
    Circle,
    Ellipse,
    Square,
    Rectangle,
    TurnedRectangle,
    Triangle,
    RightTriangle,
    Diamond,
    Pentagon,
    Hexagon,
    RoundedRectangle,
    Star,
    StarInOneStroke,
    Cloud,
    Parallelogram,
    Trapezoid,
    ScaleneTriangle,
}

impl Class {
    const ALL: [Self; 20] = [
        Self::Line,
        Self::Arrow,
        Self::DoubleArrow,
        Self::Circle,
        Self::Ellipse,
        Self::Square,
        Self::Rectangle,
        Self::TurnedRectangle,
        Self::Triangle,
        Self::RightTriangle,
        Self::Diamond,
        Self::Pentagon,
        Self::Hexagon,
        Self::RoundedRectangle,
        Self::Star,
        Self::StarInOneStroke,
        Self::Cloud,
        Self::Parallelogram,
        Self::Trapezoid,
        Self::ScaleneTriangle,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Arrow => "arrow",
            Self::DoubleArrow => "double arrow",
            Self::Circle => "circle",
            Self::Ellipse => "ellipse",
            Self::Square => "square",
            Self::Rectangle => "rectangle",
            Self::TurnedRectangle => "turned rectangle",
            Self::Triangle => "triangle",
            Self::RightTriangle => "right triangle",
            Self::Diamond => "diamond",
            Self::Pentagon => "pentagon",
            Self::Hexagon => "hexagon",
            Self::RoundedRectangle => "rounded rectangle",
            Self::Star => "star (outline)",
            Self::StarInOneStroke => "star (five chords)",
            Self::Cloud => "cloud",
            Self::Parallelogram => "parallelogram",
            Self::Trapezoid => "trapezoid",
            Self::ScaleneTriangle => "scalene triangle",
        }
    }

    /// Whether `kind` is a right answer for this class: the preset triangles are the only
    /// way to draw a scalene one, so either counts.
    fn accepts(self, kind: ShapeKind) -> bool {
        match self {
            Self::ScaleneTriangle => matches!(kind, ShapeKind::Triangle | ShapeKind::RightTriangle),
            _ => kind == self.kind(),
        }
    }

    fn kind(self) -> ShapeKind {
        match self {
            Self::Line => ShapeKind::Line,
            Self::Arrow => ShapeKind::Arrow,
            Self::DoubleArrow => ShapeKind::DoubleArrow,
            Self::Circle | Self::Ellipse => ShapeKind::Ellipse,
            Self::Square | Self::Rectangle | Self::TurnedRectangle => ShapeKind::Rectangle,
            Self::Triangle => ShapeKind::Triangle,
            Self::RightTriangle => ShapeKind::RightTriangle,
            Self::Diamond => ShapeKind::Diamond,
            Self::Pentagon => ShapeKind::Pentagon,
            Self::Hexagon => ShapeKind::Hexagon,
            Self::RoundedRectangle => ShapeKind::RoundedRectangle,
            Self::Star | Self::StarInOneStroke => ShapeKind::Star,
            Self::Cloud => ShapeKind::Cloud,
            Self::Parallelogram => ShapeKind::Parallelogram,
            Self::Trapezoid => ShapeKind::Trapezoid,
            Self::ScaleneTriangle => ShapeKind::Triangle,
        }
    }
}

/// One drawn sample of `class`. `size` is about the longest side, `noise` the wobble as a
/// share of that, and `k` picks the variation: rotation, direction, starting corner, and how
/// the outline closes.
fn sample(class: Class, size: f32, noise: f32, k: usize, rng: &mut Rng) -> Vec<InkPoint> {
    let c = v(400.0 + 37.0 * k as f32, 300.0 + 11.0 * k as f32);
    let ccw = k % 2 == 1;
    let start = k % 4;
    let close = [0.0, 0.04, -0.05, 0.02][k % 4];
    let spacing = (size / 40.0).max(2.0);
    let wobble = noise * size;
    let turn = (k as f32) * 47.0 % 360.0;
    let upright_or_turned = |upright: bool| {
        if upright {
            [0.0, 3.0, -4.0, 90.0][k % 4]
        } else {
            turn
        }
    };
    let path = match class {
        Class::Line => {
            let a = turned(v(size, 0.0), turn);
            vec![c - a / 2.0, c + a / 2.0]
        }
        Class::Arrow | Class::DoubleArrow => {
            let a = turned(v(size, 0.0), turn);
            arrow_path(c - a / 2.0, c + a / 2.0, class == Class::DoubleArrow, ccw)
        }
        Class::Circle => closed_path(
            &ellipse_ring(c, size / 2.0, size / 2.0, 0.0),
            start * 18,
            ccw,
            close,
        ),
        Class::Ellipse => {
            let rot = [0.0, 90.0, 25.0, 130.0][k % 4] + [0.0, 3.0, -4.0, 0.0][k % 3];
            closed_path(
                &ellipse_ring(c, size / 2.0, size / 3.4, rot),
                start * 18,
                ccw,
                close,
            )
        }
        Class::Square => closed_path(
            &rect_ring(c, size * 0.8, size * 0.8, upright_or_turned(true)),
            start,
            ccw,
            close,
        ),
        Class::Rectangle => closed_path(
            &rect_ring(c, size * 0.9, size * 0.55, upright_or_turned(true)),
            start,
            ccw,
            close,
        ),
        Class::TurnedRectangle => closed_path(
            &rect_ring(c, size * 0.9, size * 0.55, 12.0 + turn % 70.0),
            start,
            ccw,
            close,
        ),
        Class::Triangle => {
            let local = [
                v(0.0, -size * 0.45),
                v(size * 0.5, size * 0.45),
                v(-size * 0.5, size * 0.45),
            ];
            closed_path(
                &ring_of(c, &local, upright_or_turned(false) % 360.0),
                start % 3,
                ccw,
                close,
            )
        }
        Class::RightTriangle => {
            let local = [
                v(-size * 0.45, -size * 0.4),
                v(size * 0.45, size * 0.4),
                v(-size * 0.45, size * 0.4),
            ];
            closed_path(
                &ring_of(c, &local, upright_or_turned(true)),
                start % 3,
                ccw,
                close,
            )
        }
        Class::Diamond => {
            let local = [
                v(0.0, -size * 0.5),
                v(size * 0.4, 0.0),
                v(0.0, size * 0.5),
                v(-size * 0.4, 0.0),
            ];
            closed_path(
                &ring_of(c, &local, upright_or_turned(true) % 180.0 * 0.0),
                start,
                ccw,
                close,
            )
        }
        Class::Pentagon => {
            let local: Vec<Vec2> = (0..5)
                .map(|i| {
                    let a = (-90.0 + 72.0 * i as f32).to_radians();
                    v(a.cos() * size * 0.5, a.sin() * size * 0.5)
                })
                .collect();
            closed_path(&ring_of(c, &local, 0.0), start % 5, ccw, close)
        }
        Class::Hexagon => {
            let (hw, hh) = (size * 0.5, size * 0.4);
            let local = [
                v(-hw / 2.0, -hh),
                v(hw / 2.0, -hh),
                v(hw, 0.0),
                v(hw / 2.0, hh),
                v(-hw / 2.0, hh),
                v(-hw, 0.0),
            ];
            closed_path(&ring_of(c, &local, 0.0), start % 6, ccw, close)
        }
        Class::RoundedRectangle => {
            let (w, h) = (size * 0.9, size * 0.6);
            let factor = [0.25, 0.25, 0.3, 0.25][k % 4];
            let radius = (h * factor).min(40.0 * [1.0, 1.0, 1.4, 1.0][k % 4]);
            let ring = rounded_ring(c, w, h, radius, upright_or_turned(true));
            closed_path(&ring, start * 9, ccw, close)
        }
        Class::Star => {
            let inner = [0.382, 0.42, 0.45, 0.4][k % 4];
            let local: Vec<Vec2> = (0..10)
                .map(|i| {
                    let r = if i % 2 == 0 { 0.5 } else { 0.5 * inner };
                    let a = (-90.0 + 36.0 * i as f32).to_radians();
                    v(a.cos() * size * r, a.sin() * size * r)
                })
                .collect();
            let rot = [0.0, 20.0, -15.0, 36.0][k % 4] + (k / 4) as f32 * 72.0;
            closed_path(&ring_of(c, &local, rot), start * 2, ccw, close)
        }
        Class::StarInOneStroke => {
            let rot = [0.0, 20.0, -15.0, 36.0][k % 4] + (k / 4) as f32 * 72.0;
            let tips: Vec<Vec2> = (0..5)
                .map(|i| {
                    let a = (-90.0 + 72.0 * i as f32).to_radians();
                    v(a.cos() * size * 0.5, a.sin() * size * 0.5)
                })
                .collect();
            let tips = ring_of(c, &tips, rot);
            let mut order: Vec<Vec2> = [0, 2, 4, 1, 3, 0]
                .iter()
                .map(|i| tips[(i + start) % 5])
                .collect();
            if ccw {
                order.reverse();
            }
            order
        }
        Class::Cloud => {
            let lobes = [3.0_f32, 4.0, 5.0, 4.0][k % 4];
            let depth = [0.2, 0.18, 0.25, 0.22][k % 4];
            let stretch = [1.0, 1.3, 1.0, 1.15][k % 4];
            let rot = [0.0, 25.0, 60.0, 90.0][k % 4];
            let ring: Vec<Vec2> = (0..144)
                .map(|i| {
                    let t = TAU_F * i as f32 / 144.0;
                    let r = 1.0 - depth + depth * (lobes * t).cos().abs();
                    let p = v(size * 0.5 * stretch * r * t.cos(), size * 0.5 * r * t.sin());
                    c + turned(p, rot)
                })
                .collect();
            closed_path(&ring, start * 36, ccw, close)
        }
        Class::Parallelogram => {
            let (hw, hh) = (size * 0.45, size * 0.26);
            let local = [v(-hw / 2.0, -hh), v(hw, -hh), v(hw / 2.0, hh), v(-hw, hh)];
            let rot = upright_or_turned(false);
            closed_path(&ring_of(c, &local, rot), start, ccw, close)
        }
        Class::Trapezoid => {
            let (hw, hh) = (size * 0.48, size * 0.3);
            let local = [v(-hw * 0.6, -hh), v(hw * 0.6, -hh), v(hw, hh), v(-hw, hh)];
            let rot = upright_or_turned(false);
            closed_path(&ring_of(c, &local, rot), start, ccw, close)
        }
        Class::ScaleneTriangle => {
            let off = [0.18, -0.24, 0.3, -0.15][k % 4] * size;
            let local = [
                v(off, -size * 0.4),
                v(size * 0.5, size * 0.4),
                v(-size * 0.5, size * 0.4),
            ];
            let rot = upright_or_turned(false);
            closed_path(&ring_of(c, &local, rot), start % 3, ccw, close)
        }
    };
    walk(&path, spacing, wobble, rng)
}

/// Strokes that are not shapes and must stay ink.
fn negatives(rng: &mut Rng) -> Vec<(&'static str, Vec<InkPoint>)> {
    let c = v(400.0, 300.0);
    let mut out: Vec<(&'static str, Vec<InkPoint>)> = Vec::new();
    for (k, size) in [120.0_f32, 260.0, 480.0].into_iter().enumerate() {
        let wave: Vec<Vec2> = (0..=60)
            .map(|i| {
                let t = i as f32 / 60.0;
                v(
                    c.x - size / 2.0 + size * t,
                    c.y + size * 0.14 * (t * 4.0 * std::f32::consts::PI).sin(),
                )
            })
            .collect();
        out.push(("wave", walk(&wave, size / 40.0, size * 0.006, rng)));
        let s_curve: Vec<Vec2> = (0..=60)
            .map(|i| {
                let t = i as f32 / 60.0;
                v(
                    c.x + size * 0.3 * (t * 2.0 * std::f32::consts::PI).sin(),
                    c.y - size / 2.0 + size * t,
                )
            })
            .collect();
        out.push(("s curve", walk(&s_curve, size / 40.0, size * 0.006, rng)));
        let arc: Vec<Vec2> = (0..=60)
            .map(|i| {
                let a = (40.0 + 230.0 * i as f32 / 60.0).to_radians();
                c + v(a.cos(), a.sin()) * (size / 2.0)
            })
            .collect();
        out.push(("open arc", walk(&arc, size / 40.0, size * 0.006, rng)));
        let spiral: Vec<Vec2> = (0..=120)
            .map(|i| {
                let a = (i as f32 / 120.0) * 3.0 * std::f32::consts::TAU;
                c + v(a.cos(), a.sin()) * (size / 2.0 * (0.2 + 0.8 * i as f32 / 120.0))
            })
            .collect();
        out.push(("spiral", walk(&spiral, size / 60.0, size * 0.004, rng)));
        let zigzag: Vec<Vec2> = (0..=6)
            .map(|i| {
                v(
                    c.x - size / 2.0 + size * i as f32 / 6.0,
                    c.y + if i % 2 == 0 {
                        -size * 0.25
                    } else {
                        size * 0.25
                    },
                )
            })
            .collect();
        out.push(("zigzag", walk(&zigzag, size / 40.0, size * 0.006, rng)));
        let six_point: Vec<Vec2> = (0..12)
            .map(|i| {
                let r = if i % 2 == 0 { size / 2.0 } else { size * 0.27 };
                let a = (-90.0 + 30.0 * i as f32).to_radians();
                c + v(a.cos(), a.sin()) * r
            })
            .collect();
        out.push((
            "six point star",
            walk(
                &closed_path(&six_point, k, false, 0.02),
                size / 40.0,
                size * 0.006,
                rng,
            ),
        ));
        let plus: Vec<Vec2> = [
            (-0.15, -0.5),
            (0.15, -0.5),
            (0.15, -0.15),
            (0.5, -0.15),
            (0.5, 0.15),
            (0.15, 0.15),
            (0.15, 0.5),
            (-0.15, 0.5),
            (-0.15, 0.15),
            (-0.5, 0.15),
            (-0.5, -0.15),
            (-0.15, -0.15),
        ]
        .iter()
        .map(|(x, y)| c + v(*x, *y) * size)
        .collect();
        out.push((
            "plus sign",
            walk(
                &closed_path(&plus, k, false, 0.02),
                size / 40.0,
                size * 0.006,
                rng,
            ),
        ));
        let blob: Vec<Vec2> = (0..96)
            .map(|i| {
                let t = TAU_F * i as f32 / 96.0;
                c + v(t.cos(), t.sin()) * (size * 0.5 * (0.7 + 0.3 * (1.5 * t).cos().abs()))
            })
            .collect();
        out.push((
            "three lobe blob",
            walk(
                &closed_path(&blob, 0, false, 0.02),
                size / 40.0,
                size * 0.006,
                rng,
            ),
        ));
        let d_shape: Vec<Vec2> = {
            let mut ring = vec![c + v(-0.4, -0.5) * size, c + v(0.0, -0.5) * size];
            for i in 0..=16 {
                let a = (-90.0 + 180.0 * i as f32 / 16.0).to_radians();
                ring.push(c + v(a.cos() * 0.5, a.sin() * 0.5) * size);
            }
            ring.push(c + v(-0.4, 0.5) * size);
            ring
        };
        out.push((
            "d shape",
            walk(
                &closed_path(&d_shape, 0, false, 0.02),
                size / 40.0,
                size * 0.006,
                rng,
            ),
        ));
        let dart: Vec<Vec2> = [(-0.5, 0.4), (0.0, -0.5), (0.5, 0.4), (0.0, 0.1)]
            .iter()
            .map(|(x, y)| c + v(*x, *y) * size)
            .collect();
        out.push((
            "dart",
            walk(
                &closed_path(&dart, 0, false, 0.02),
                size / 40.0,
                size * 0.006,
                rng,
            ),
        ));
        let sliver: Vec<Vec2> = [(-0.5, 0.05), (0.5, 0.0), (0.2, -0.12)]
            .iter()
            .map(|(x, y)| c + v(*x, *y) * size)
            .collect();
        out.push((
            "sliver triangle",
            walk(
                &closed_path(&sliver, 0, false, 0.02),
                size / 40.0,
                size * 0.006,
                rng,
            ),
        ));
        let lumpy: Vec<Vec2> = (0..96)
            .map(|i| {
                let t = TAU_F * i as f32 / 96.0;
                let r = 1.0 + 0.2 * (2.0 * t).sin() + 0.12 * (7.0 * t).sin();
                c + v(t.cos(), t.sin()) * (size * 0.5 * r)
            })
            .collect();
        out.push((
            "lumpy circle",
            walk(
                &closed_path(&lumpy, 0, false, 0.02),
                size / 40.0,
                size * 0.006,
                rng,
            ),
        ));
        let heart: Vec<Vec2> = (0..60)
            .map(|i| {
                let t = (i as f32 / 60.0) * std::f32::consts::TAU;
                let x = 16.0 * t.sin().powi(3);
                let y = -(13.0 * t.cos()
                    - 5.0 * (2.0 * t).cos()
                    - 2.0 * (3.0 * t).cos()
                    - (4.0 * t).cos());
                c + v(x, y) * (size / 34.0)
            })
            .collect();
        out.push((
            "heart",
            walk(
                &closed_path(&heart, 0, false, 0.02),
                size / 40.0,
                size * 0.006,
                rng,
            ),
        ));
        let scribble: Vec<Vec2> = (0..40)
            .map(|_| c + v(rng.next(), rng.next()) * (size / 2.0))
            .collect();
        out.push(("scribble", walk(&scribble, size / 30.0, 0.0, rng)));
        let lens: Vec<Vec2> = (0..=40)
            .map(|i| {
                let t = i as f32 / 40.0;
                v(
                    c.x - size / 2.0 + size * t,
                    c.y + size * 0.3 * (t * std::f32::consts::PI).sin(),
                )
            })
            .collect();
        out.push(("bowed line", walk(&lens, size / 40.0, 0.0, rng)));
    }
    out
}

// --- Cases ---------------------------------------------------------------------------------

fn noise_levels() -> [(&'static str, f32); 3] {
    [("clean", 0.0), ("noisy", 0.012), ("rough", 0.025)]
}

#[test]
fn every_class_is_recognized_clean() {
    let mut rng = Rng(7);
    for class in Class::ALL {
        for size in [90.0_f32, 220.0, 520.0] {
            for k in 0..8 {
                let points = sample(class, size, 0.0, k, &mut rng);
                let found = recognize(&points);
                assert!(
                    found.as_ref().is_some_and(|r| class.accepts(r.kind)),
                    "{} size {size} variation {k}: {found:?}",
                    class.name()
                );
            }
        }
    }
}

#[test]
fn negatives_stay_ink() {
    let mut rng = Rng(11);
    for (name, points) in negatives(&mut rng) {
        let found = recognize(&points);
        assert!(found.is_none(), "{name} became {found:?}");
    }
}

/// Counts for one row of the table.
#[derive(Default, Clone, Copy)]
struct Tally {
    total: usize,
    right: usize,
    ink: usize,
}

#[test]
fn accuracy_table() {
    let mut rng = Rng(2026);
    let mut rows: Vec<(Class, [Tally; 3])> = Vec::new();
    for class in Class::ALL {
        let mut cells = [Tally::default(); 3];
        for (n, (_, noise)) in noise_levels().into_iter().enumerate() {
            for size in [90.0_f32, 220.0, 520.0] {
                for k in 0..16 {
                    let points = sample(class, size, noise, k, &mut rng);
                    let cell = &mut cells[n];
                    cell.total += 1;
                    match recognize(&points) {
                        Some(r) if class.accepts(r.kind) => cell.right += 1,
                        Some(_) => {}
                        None => cell.ink += 1,
                    }
                }
            }
        }
        rows.push((class, cells));
    }
    let mut wrong_total = 0usize;
    println!("\nInk to Shape accuracy (converted to the right shape / left as ink / wrong shape)");
    println!("| Drawn | clean | noisy (1.2%) | rough (2.5%) |");
    println!("|---|---|---|---|");
    for (class, cells) in &rows {
        let cell = |t: &Tally| {
            let wrong = t.total - t.right - t.ink;
            wrong_total += wrong;
            format!("{} / {} / {}", t.right, t.ink, wrong)
        };
        let line: Vec<String> = cells.iter().map(cell).collect();
        println!("| {} | {} |", class.name(), line.join(" | "));
    }
    let mut neg = Tally::default();
    for (_, points) in negatives(&mut rng) {
        neg.total += 1;
        if recognize(&points).is_none() {
            neg.ink += 1;
        }
    }
    println!(
        "| not a shape (stays ink) | {} of {} stay ink | | |",
        neg.ink, neg.total
    );
    let total: usize = rows.iter().flat_map(|(_, c)| c).map(|t| t.total).sum();
    let right: usize = rows.iter().flat_map(|(_, c)| c).map(|t| t.right).sum();
    println!(
        "Overall {right} of {total} ({:.1}%); wrong shape {wrong_total}",
        100.0 * right as f32 / total as f32
    );
    // The bars: clean strokes are nearly all recognized, wobbly ones mostly, a wrong shape is
    // rare, and nothing that is not a shape converts.
    for (class, cells) in &rows {
        let clean = &cells[0];
        assert!(
            clean.right * 100 >= clean.total * 95,
            "{} clean",
            class.name()
        );
        let noisy = &cells[1];
        assert!(
            noisy.right * 100 >= noisy.total * 80,
            "{} noisy",
            class.name()
        );
    }
    assert!(
        wrong_total * 100 <= total * 2,
        "too many wrong shapes: {wrong_total} of {total}"
    );
    assert_eq!(neg.ink, neg.total);
}

// --- Detail --------------------------------------------------------------------------------

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn a_clean_line_keeps_its_ends_and_snaps_when_nearly_level() {
    let mut rng = Rng(1);
    let line = walk(&[v(100.0, 100.0), v(400.0, 105.0)], 6.0, 0.0, &mut rng);
    let r = recognize(&line).expect("line");
    assert_eq!(r.kind, ShapeKind::Line);
    assert!(near(r.x, 100.0, 1.0) && near(r.w, 300.0, 1.0));
    // 5 units over 300 is under four degrees: level.
    assert_eq!(r.h, 0.0);
    let slanted = walk(&[v(100.0, 100.0), v(300.0, 250.0)], 6.0, 0.0, &mut rng);
    let r = recognize(&slanted).expect("slanted line");
    assert!(near(r.w, 200.0, 1.0) && near(r.h, 150.0, 1.0));
}

#[test]
fn a_rectangle_keeps_its_turn_and_a_nearly_upright_one_is_made_upright() {
    let mut rng = Rng(3);
    let c = v(300.0, 300.0);
    let path = closed_path(&rect_ring(c, 240.0, 140.0, 30.0), 0, false, 0.02);
    let r = recognize(&walk(&path, 6.0, 0.0, &mut rng)).expect("rectangle");
    assert_eq!(r.kind, ShapeKind::Rectangle);
    assert!(near(r.rot, 30.0, 2.0), "rot {}", r.rot);
    assert!(near(r.w, 240.0, 6.0) && near(r.h, 140.0, 6.0), "{r:?}");
    assert!(near(r.x + r.w / 2.0, 300.0, 3.0) && near(r.y + r.h / 2.0, 300.0, 3.0));
    let path = closed_path(&rect_ring(c, 240.0, 140.0, 3.0), 1, true, 0.0);
    let r = recognize(&walk(&path, 6.0, 0.0, &mut rng)).expect("upright rectangle");
    assert_eq!(r.rot, 0.0);
    // A square comes out square.
    let path = closed_path(&rect_ring(c, 200.0, 190.0, 0.0), 0, false, 0.0);
    let r = recognize(&walk(&path, 6.0, 0.0, &mut rng)).expect("square");
    assert_eq!(r.w, r.h);
}

#[test]
fn an_ellipse_keeps_its_turn_and_a_round_one_is_a_circle() {
    let mut rng = Rng(5);
    let c = v(300.0, 300.0);
    let path = closed_path(&ellipse_ring(c, 150.0, 70.0, 40.0), 0, false, 0.03);
    let r = recognize(&walk(&path, 5.0, 0.0, &mut rng)).expect("ellipse");
    assert_eq!(r.kind, ShapeKind::Ellipse);
    assert!(near(r.rot, 40.0, 3.0), "rot {}", r.rot);
    assert!(near(r.w, 300.0, 8.0) && near(r.h, 140.0, 8.0), "{r:?}");
    let path = closed_path(&ellipse_ring(c, 100.0, 94.0, 0.0), 0, false, 0.0);
    let r = recognize(&walk(&path, 5.0, 0.0, &mut rng)).expect("circle");
    assert_eq!(r.w, r.h);
    assert_eq!(r.rot, 0.0);
}

#[test]
fn arrows_point_from_the_tail_to_the_head_whichever_way_they_were_drawn() {
    let mut rng = Rng(9);
    let (a, b) = (v(100.0, 300.0), v(420.0, 200.0));
    let forward = arrow_path(a, b, false, false);
    let r = recognize(&walk(&forward, 5.0, 0.0, &mut rng)).expect("arrow");
    assert_eq!(r.kind, ShapeKind::Arrow);
    assert!(near(r.x, 100.0, 3.0) && near(r.y, 300.0, 3.0));
    assert!(near(r.x + r.w, 420.0, 3.0) && near(r.y + r.h, 200.0, 3.0));
    // Drawn from the head back to the tail, it still points the same way.
    let backward = arrow_path(a, b, false, true);
    let r = recognize(&walk(&backward, 5.0, 0.0, &mut rng)).expect("reversed arrow");
    assert_eq!(r.kind, ShapeKind::Arrow);
    assert!(near(r.x + r.w, 420.0, 3.0) && near(r.y + r.h, 200.0, 3.0));
    let double = recognize(&walk(&arrow_path(a, b, true, false), 5.0, 0.0, &mut rng));
    assert_eq!(double.map(|r| r.kind), Some(ShapeKind::DoubleArrow));
}

#[test]
fn a_line_with_a_hook_on_one_side_is_not_an_arrow() {
    let mut rng = Rng(13);
    let (a, b) = (v(100.0, 300.0), v(400.0, 300.0));
    let hooked = [a, b, b + v(-50.0, -30.0), b];
    // One barb only: not an arrow, and the stroke is no longer straight enough for a line
    // either, so it stays ink or becomes a line; it must never become an arrow.
    let found = recognize(&walk(&hooked, 5.0, 0.0, &mut rng));
    assert!(found.is_none_or(|r| r.kind == ShapeKind::Line));
}

#[test]
fn a_triangle_and_a_right_triangle_get_the_right_kind_and_turn() {
    let mut rng = Rng(21);
    let c = v(300.0, 300.0);
    let local = [v(0.0, -120.0), v(130.0, 120.0), v(-130.0, 120.0)];
    let r = recognize(&walk(
        &closed_path(&ring_of(c, &local, 0.0), 0, false, 0.02),
        6.0,
        0.0,
        &mut rng,
    ))
    .expect("triangle");
    assert_eq!(r.kind, ShapeKind::Triangle);
    assert!(near(r.w, 260.0, 8.0) && near(r.h, 240.0, 8.0), "{r:?}");
    assert_eq!(r.rot, 0.0);
    let r = recognize(&walk(
        &closed_path(&ring_of(c, &local, 180.0), 1, true, 0.0),
        6.0,
        0.0,
        &mut rng,
    ))
    .expect("upside down triangle");
    assert_eq!(r.kind, ShapeKind::Triangle);
    assert!(near(r.rot, 180.0, 1.0), "rot {}", r.rot);
}

#[test]
fn an_upright_equilateral_triangle_is_stored_upright_whichever_corner_it_started_at() {
    // The outline is the same from each of its three corners, so a recognizer that picks the
    // apex by chance can store it turned by 120 degrees (a tilted selection box). It must come
    // out with a turn of 0, drawn from any corner, in either direction, with a hand's wobble.
    let c = v(300.0, 300.0);
    let local = [v(0.0, -138.6), v(120.0, 69.3), v(-120.0, 69.3)];
    for start in 0..3 {
        for ccw in [false, true] {
            for seed in 1..=4 {
                let mut rng = Rng(seed);
                let r = recognize(&walk(
                    &closed_path(&ring_of(c, &local, 0.0), start, ccw, 0.02),
                    6.0,
                    1.5,
                    &mut rng,
                ))
                .expect("triangle");
                assert_eq!(r.kind, ShapeKind::Triangle, "start {start} ccw {ccw}");
                assert_eq!(r.rot, 0.0, "start {start} ccw {ccw} seed {seed}: {r:?}");
            }
        }
    }
}

#[test]
fn a_turn_a_few_degrees_off_a_quarter_turn_is_made_exact() {
    let near_zero = Recognition {
        kind: ShapeKind::Ellipse,
        x: 0.0,
        y: 0.0,
        w: 10.0,
        h: 10.0,
        rot: 3.5,
        confidence: 1.0,
    };
    assert_eq!(near_zero.clone().squared_up().rot, 0.0);
    let near_right = Recognition {
        rot: 93.0,
        ..near_zero.clone()
    };
    assert_eq!(near_right.squared_up().rot, 90.0);
    let near_full = Recognition {
        rot: 358.0,
        ..near_zero.clone()
    };
    assert_eq!(near_full.squared_up().rot, 0.0);
    let turned = Recognition {
        rot: 30.0,
        ..near_zero
    };
    assert_eq!(turned.squared_up().rot, 30.0);
}

#[test]
fn a_turned_trapezoid_and_parallelogram_keep_their_turn() {
    let mut rng = Rng(61);
    let c = v(300.0, 300.0);
    let trapezoid = [
        v(-72.0, -60.0),
        v(72.0, -60.0),
        v(120.0, 60.0),
        v(-120.0, 60.0),
    ];
    let path = closed_path(&ring_of(c, &trapezoid, 40.0), 0, false, 0.02);
    let r = recognize(&walk(&path, 5.0, 0.0, &mut rng)).expect("trapezoid");
    assert_eq!(r.kind, ShapeKind::Trapezoid);
    assert!(near(r.rot, 40.0, 3.0), "rot {}", r.rot);
    assert!(near(r.w, 240.0, 8.0) && near(r.h, 120.0, 8.0), "{r:?}");
    // Upside down: the short side is at the bottom.
    let path = closed_path(&ring_of(c, &trapezoid, 180.0), 1, true, 0.0);
    let r = recognize(&walk(&path, 5.0, 0.0, &mut rng)).expect("upside down trapezoid");
    assert_eq!(r.kind, ShapeKind::Trapezoid);
    assert!(near(r.rot, 180.0, 1.0), "rot {}", r.rot);
    let parallelogram = [
        v(-60.0, -50.0),
        v(120.0, -50.0),
        v(60.0, 50.0),
        v(-120.0, 50.0),
    ];
    let path = closed_path(&ring_of(c, &parallelogram, 65.0), 2, false, 0.02);
    let r = recognize(&walk(&path, 5.0, 0.0, &mut rng)).expect("parallelogram");
    assert_eq!(r.kind, ShapeKind::Parallelogram);
}

#[test]
fn a_scalene_triangle_becomes_the_nearest_preset_and_a_sliver_stays_ink() {
    let mut rng = Rng(71);
    let c = v(300.0, 300.0);
    let scalene = [v(40.0, -110.0), v(130.0, 110.0), v(-130.0, 110.0)];
    let r = recognize(&walk(
        &closed_path(&ring_of(c, &scalene, 0.0), 0, false, 0.02),
        6.0,
        0.0,
        &mut rng,
    ))
    .expect("scalene triangle");
    // Whichever side the preset takes for its base, it is a triangle on the stroke.
    assert_eq!(r.kind, ShapeKind::Triangle);
    assert!(r.confidence >= THRESHOLD, "{r:?}");
    let sliver = [v(-200.0, 10.0), v(200.0, 0.0), v(80.0, -30.0)];
    let found = recognize(&walk(
        &closed_path(&ring_of(c, &sliver, 0.0), 0, false, 0.02),
        6.0,
        0.0,
        &mut rng,
    ));
    assert!(found.is_none(), "{found:?}");
}

#[test]
fn a_star_comes_out_with_a_tip_up_whichever_way_it_was_drawn() {
    let mut rng = Rng(81);
    let c = v(300.0, 300.0);
    let tips: Vec<Vec2> = (0..5)
        .map(|i| {
            let a = (-90.0 + 72.0 * i as f32).to_radians();
            v(a.cos() * 130.0, a.sin() * 130.0)
        })
        .collect();
    // Five chords in one stroke, turned 20 degrees.
    let ring = ring_of(c, &tips, 20.0);
    let path: Vec<Vec2> = [0, 2, 4, 1, 3, 0].iter().map(|i| ring[*i]).collect();
    let r = recognize(&walk(&path, 5.0, 0.0, &mut rng)).expect("star");
    assert_eq!(r.kind, ShapeKind::Star);
    assert!(near(r.rot, 20.0, 3.0), "rot {}", r.rot);
    assert!(near(r.w, 247.0, 10.0), "{r:?}");
    // The outline of an upright star.
    let outline: Vec<Vec2> = (0..10)
        .map(|i| {
            let radius = if i % 2 == 0 { 130.0 } else { 50.0 };
            let a = (-90.0 + 36.0 * i as f32).to_radians();
            c + v(a.cos() * radius, a.sin() * radius)
        })
        .collect();
    let r = recognize(&walk(
        &closed_path(&outline, 3, true, 0.02),
        5.0,
        0.0,
        &mut rng,
    ))
    .expect("outlined star");
    assert_eq!(r.kind, ShapeKind::Star);
    assert_eq!(r.rot, 0.0);
}

#[test]
fn a_rounded_rectangle_keeps_its_turn_and_a_plain_one_stays_a_rectangle() {
    let mut rng = Rng(91);
    let c = v(300.0, 300.0);
    let path = closed_path(&rounded_ring(c, 240.0, 150.0, 37.0, 25.0), 0, false, 0.02);
    let r = recognize(&walk(&path, 5.0, 0.0, &mut rng)).expect("rounded rectangle");
    assert_eq!(r.kind, ShapeKind::RoundedRectangle);
    assert!(near(r.rot, 25.0, 3.0), "rot {}", r.rot);
    assert!(near(r.w, 240.0, 8.0) && near(r.h, 150.0, 8.0), "{r:?}");
    let sharp = closed_path(&rect_ring(c, 240.0, 150.0, 25.0), 0, false, 0.02);
    let r = recognize(&walk(&sharp, 5.0, 0.0, &mut rng)).expect("rectangle");
    assert_eq!(r.kind, ShapeKind::Rectangle);
}

#[test]
fn a_cloud_needs_round_lobes_and_a_polygon_is_not_one() {
    let mut rng = Rng(101);
    let c = v(300.0, 300.0);
    let lobes = |m: f32, depth: f32| -> Vec<Vec2> {
        (0..144)
            .map(|i| {
                let t = TAU_F * i as f32 / 144.0;
                let r = 1.0 - depth + depth * (m * t).cos().abs();
                c + v(130.0 * r * t.cos(), 130.0 * r * t.sin())
            })
            .collect()
    };
    let r = recognize(&walk(
        &closed_path(&lobes(4.0, 0.2), 0, false, 0.02),
        5.0,
        0.0,
        &mut rng,
    ))
    .expect("cloud");
    assert_eq!(r.kind, ShapeKind::Cloud);
    // Barely scalloped is a circle.
    let r = recognize(&walk(
        &closed_path(&lobes(4.0, 0.02), 0, false, 0.02),
        5.0,
        0.0,
        &mut rng,
    ));
    assert!(r.is_none_or(|r| r.kind == ShapeKind::Ellipse));
}

#[test]
fn small_strokes_stay_ink() {
    let mut rng = Rng(31);
    // A rectangle, a circle, a line, and an arrow under the minimum size.
    let c = v(100.0, 100.0);
    let tiny = [
        closed_path(&rect_ring(c, 30.0, 20.0, 0.0), 0, false, 0.0),
        closed_path(&ellipse_ring(c, 16.0, 16.0, 0.0), 0, false, 0.0),
        vec![v(0.0, 0.0), v(40.0, 0.0)],
        arrow_path(v(0.0, 0.0), v(40.0, 0.0), false, false),
    ];
    for path in tiny {
        let points = walk(&path, 2.0, 0.0, &mut rng);
        assert!(size_of(&points) < MIN_SIZE);
        assert!(recognize(&points).is_none());
    }
    // The same shapes at twice the size are recognized.
    let big = closed_path(&rect_ring(c, 120.0, 80.0, 0.0), 0, false, 0.0);
    assert!(recognize(&walk(&big, 3.0, 0.0, &mut rng)).is_some());
}

#[test]
fn hostile_input_never_panics_and_stays_bounded() {
    assert!(recognize(&[]).is_none());
    assert!(recognize(&[InkPoint::new(1.0, 1.0, 1.0)]).is_none());
    let same = vec![InkPoint::new(5.0, 5.0, 1.0); 500];
    assert!(recognize(&same).is_none());
    let nan = vec![
        InkPoint::new(f32::NAN, 0.0, 1.0),
        InkPoint::new(0.0, f32::INFINITY, 1.0),
        InkPoint::new(f32::MAX, f32::MAX, 1.0),
        InkPoint::new(-f32::MAX, 0.0, 1.0),
        InkPoint::new(10.0, 10.0, 1.0),
    ];
    let _ = recognize(&nan);
    // A stroke of the most points the format allows.
    let mut rng = Rng(77);
    let ring = ellipse_ring(v(500.0, 500.0), 200.0, 150.0, 0.0);
    let mut points = walk(&closed_path(&ring, 0, false, 0.0), 0.06, 0.5, &mut rng);
    points.truncate(notecraft_core::ink::MAX_STROKE_POINTS);
    assert!(points.len() >= 10_000, "{}", points.len());
    assert!(recognize(&points).is_some());
    // Random noise of every size.
    for size in [1.0_f32, 60.0, 600.0, 60_000.0] {
        let junk: Vec<InkPoint> = (0..400)
            .map(|_| InkPoint::new(rng.next() * size, rng.next() * size, 1.0))
            .collect();
        let _ = recognize(&junk);
    }
}

#[test]
fn a_higher_threshold_asks_for_a_cleaner_stroke() {
    let mut rng = Rng(41);
    let path = closed_path(
        &rect_ring(v(300.0, 300.0), 240.0, 140.0, 0.0),
        0,
        false,
        0.0,
    );
    let rough = walk(&path, 6.0, 240.0 * 0.02, &mut rng);
    let loose = recognize_with(&rough, 0.3).expect("loose");
    assert!(loose.confidence < 0.99);
    assert!(recognize_with(&rough, 1.0).is_none());
    let clean = walk(&path, 6.0, 0.0, &mut rng);
    assert!(recognize(&clean).expect("clean").confidence > 0.9);
}

#[test]
fn the_shape_made_from_a_recognition_has_the_given_color_and_width() {
    let mut rng = Rng(51);
    let path = closed_path(
        &rect_ring(v(300.0, 300.0), 240.0, 140.0, 0.0),
        0,
        false,
        0.0,
    );
    let r = recognize(&walk(&path, 6.0, 0.0, &mut rng)).expect("rectangle");
    let red = notecraft_core::InkColor([0xE8, 0x11, 0x23, 0xFF]);
    let shape = r.to_shape("sh7", red, 2.5);
    assert_eq!(
        (shape.id.as_str(), shape.stroke, shape.width),
        ("sh7", red, 2.5)
    );
    assert_eq!(shape.fill, None);
}
