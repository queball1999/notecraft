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
}

impl Class {
    const ALL: [Self; 13] = [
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
        let star: Vec<Vec2> = (0..10)
            .map(|i| {
                let r = if i % 2 == 0 { size / 2.0 } else { size * 0.2 };
                let a = (-90.0 + 36.0 * i as f32).to_radians();
                c + v(a.cos(), a.sin()) * r
            })
            .collect();
        out.push((
            "star",
            walk(
                &closed_path(&star, k, false, 0.02),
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
                assert_eq!(
                    found.as_ref().map(|r| r.kind),
                    Some(class.kind()),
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
                        Some(r) if r.kind == class.kind() => cell.right += 1,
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
