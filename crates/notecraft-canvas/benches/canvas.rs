//! Canvas hot paths with 500 objects (SCRD section 11: 60 FPS at 500 objects, so about 16 ms
//! a frame for everything). Run with `cargo bench -p notecraft-canvas`.
//!
//! The strokes are generated here and are not shipped: wavy hand-sized lines of 60 points.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion};
use notecraft_canvas::ink::{tessellate, InkLayer, TessParams};
use notecraft_canvas::shape::{fill_area, paths};
use notecraft_core::{
    Aabb, InkColor, InkPoint, InkTexture, InkTool, Shape, ShapeKind, Stroke, Vec2,
};

/// A deterministic generator, so runs compare.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 40) as f32) / 16_777_216.0
    }
}

fn strokes(count: usize, points: usize) -> Vec<Stroke> {
    let mut rng = Lcg(7);
    (0..count)
        .map(|n| {
            let (x0, y0) = (rng.next() * 900.0, rng.next() * 1400.0);
            let pts = (0..points)
                .map(|i| {
                    let t = i as f32 / points as f32;
                    InkPoint::new(
                        x0 + t * 120.0,
                        y0 + (t * 9.0 + n as f32).sin() * 14.0,
                        0.3 + 0.5 * t,
                    )
                })
                .collect();
            Stroke {
                id: format!("s{n}"),
                tool: if n % 10 == 0 {
                    InkTool::Highlighter
                } else {
                    InkTool::Pen
                },
                color: InkColor::BLACK,
                width: 3.0,
                texture: InkTexture::Plain,
                points: pts,
            }
        })
        .collect()
}

fn shapes(count: usize) -> Vec<Shape> {
    let mut rng = Lcg(11);
    let kinds = [
        ShapeKind::Rectangle,
        ShapeKind::Ellipse,
        ShapeKind::Star,
        ShapeKind::Cloud,
        ShapeKind::Arrow,
    ];
    (0..count)
        .map(|n| {
            let a = Vec2::new(rng.next() * 900.0, rng.next() * 1400.0);
            let b = a + Vec2::new(40.0 + rng.next() * 100.0, 30.0 + rng.next() * 80.0);
            let mut shape = Shape::from_corners(
                format!("h{n}"),
                kinds
                    .get(n % kinds.len())
                    .copied()
                    .unwrap_or(ShapeKind::Rectangle),
                a,
                b,
                InkColor::BLACK,
                2.0,
            );
            shape.fill = (n % 3 == 0).then_some(InkColor([200, 220, 255, 255]));
            shape
        })
        .collect()
}

fn params() -> TessParams {
    TessParams {
        cap_segments: 6,
        fringe: true,
        curve: true,
    }
}

fn ink(c: &mut Criterion) {
    let all = strokes(500, 60);
    c.bench_function("tessellate_500_strokes", |b| {
        b.iter(|| {
            for stroke in &all {
                black_box(tessellate(&stroke.points, stroke.width, params()));
            }
        })
    });
    let mixed = strokes(250, 60);
    let shape_list = shapes(250);
    c.bench_function("tessellate_250_strokes_and_250_shapes", |b| {
        b.iter(|| {
            for stroke in &mixed {
                black_box(tessellate(&stroke.points, stroke.width, params()));
            }
            for shape in &shape_list {
                black_box(paths(shape));
                black_box(fill_area(shape));
            }
        })
    });
    c.bench_function("ink_layer_build_500_strokes", |b| {
        b.iter(|| black_box(InkLayer::from_strokes(all.clone())))
    });
    let layer = InkLayer::from_strokes(all.clone());
    let view = Aabb::from_corners(Vec2::new(0.0, 0.0), Vec2::new(1100.0, 700.0));
    c.bench_function("ink_strokes_in_view_500_strokes", |b| {
        b.iter(|| black_box(layer.strokes_in(view).count()))
    });
    c.bench_function("ink_hit_test_500_strokes_x100", |b| {
        b.iter(|| {
            let mut found = 0;
            for i in 0..100 {
                let at = Vec2::new(i as f32 * 9.0, i as f32 * 14.0);
                found += layer.hit_test(at, 6.0).len();
            }
            black_box(found)
        })
    });
}

criterion_group!(benches, ink);
criterion_main!(benches);
