//! Per-frame canvas cost with 500 objects (SCRD section 11: 60 FPS at 100% zoom, so a frame has
//! about 16.7 ms for everything). Headless: there is no GPU, so this measures the CPU side only
//! (layout, painting into egui shapes, tessellation into vertices), which is a floor for the
//! frame time. Run with `cargo bench -p notecraft-ui-egui`.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion};
use notecraft_canvas::ink::InkLayer;
use notecraft_core::{InkColor, InkPoint, InkTexture, InkTool, Stroke};
use notecraft_ui_egui::canvas::perf::{FlowProbe, InkProbe};

fn strokes(count: usize) -> Vec<Stroke> {
    let mut seed: u64 = 7;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 40) as f32) / 16_777_216.0
    };
    (0..count)
        .map(|n| {
            let (x0, y0) = (next() * 1100.0, next() * 700.0);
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
                points: (0..60)
                    .map(|i| {
                        let t = i as f32 / 60.0;
                        InkPoint::new(x0 + t * 120.0, y0 + (t * 9.0 + n as f32).sin() * 14.0, 0.5)
                    })
                    .collect(),
            }
        })
        .collect()
}

fn frames(c: &mut Criterion) {
    let mut ink = InkProbe::new(InkLayer::from_strokes(strokes(500)));
    eprintln!("ink frame: {} vertices after tessellation", ink.frame());
    c.bench_function("frame_ink_500_strokes_warm", |b| {
        b.iter(|| black_box(ink.frame()))
    });

    c.bench_function("frame_ink_500_strokes_no_tessellation", |b| {
        b.iter(|| black_box(ink.frame_shapes_only()))
    });

    // The first frame of a page: every stroke is tessellated and every galley laid out.
    c.bench_function("frame_ink_500_strokes_cold", |b| {
        b.iter_batched(
            || InkProbe::new(InkLayer::from_strokes(strokes(500))),
            |mut probe| black_box(probe.frame()),
            criterion::BatchSize::SmallInput,
        )
    });
    c.bench_function("frame_flow_500_containers_cold", |b| {
        b.iter_batched(
            || FlowProbe::new(500, 0),
            |mut probe| black_box(probe.layout_and_paint()),
            criterion::BatchSize::SmallInput,
        )
    });

    for (name, containers, placed) in [
        ("frame_flow_500_containers_in_flow", 500, 0),
        ("frame_flow_500_containers_placed", 500, 500),
    ] {
        let mut flow = FlowProbe::new(containers, placed);
        flow.layout_and_paint();
        c.bench_function(name, |b| b.iter(|| black_box(flow.layout_and_paint())));
    }
    let mut flow = FlowProbe::new(500, 0);
    c.bench_function("flow_layout_only_500_containers_in_flow", |b| {
        b.iter(|| black_box(flow.layout()))
    });
    c.bench_function("markdown_parse_500_containers", |b| {
        b.iter(|| black_box(flow.parse()))
    });
}

criterion_group!(benches, frames);
criterion_main!(benches);
