//! Probes for the criterion benches (`benches/canvas_frame.rs`): the per-frame work of the
//! canvas, run without a window. Not used by the app; hidden from the docs.
//!
//! A probe owns an egui context. Each call runs one frame in it (so egui's galley cache
//! behaves as it does in the app), does the work, tessellates the shapes the way the renderer
//! would, and returns a number the bench keeps so the work is not removed.

use notecraft_canvas::ink::InkLayer;
use notecraft_core::{Aabb, InkPoint, Vec2};
use notecraft_model::Container;

use super::flow::{self, Input};
use super::ink::InkUi;
use super::pictures::{PictureSource, Shown};
use super::PageToScreen;
use crate::themes::{Preset, ThemeTokens};

/// No pictures: every picture is a placeholder.
struct NoPictures;

impl PictureSource for NoPictures {
    fn picture(&mut self, _link: &str) -> Shown {
        Shown::Failed("pictures are off".to_owned())
    }
}

fn screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))
}

fn frame_input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(screen()),
        ..egui::RawInput::default()
    }
}

/// Run one frame and tessellate its shapes; returns the vertex count.
fn run_frame(ctx: &egui::Context, body: impl FnMut(&mut egui::Ui)) -> usize {
    run_frame_with(ctx, true, body)
}

/// Run one frame; with `tessellate` the shapes become vertices too (what the renderer needs),
/// otherwise the shape count comes back.
fn run_frame_with(
    ctx: &egui::Context,
    tessellate: bool,
    mut body: impl FnMut(&mut egui::Ui),
) -> usize {
    let mut output = ctx.run_ui(frame_input(), |ui| body(ui));
    output.textures_delta.clear();
    if !tessellate {
        return output.shapes.len();
    }
    let ppp = ctx.pixels_per_point();
    let primitives = ctx.tessellate(output.shapes, ppp);
    primitives
        .iter()
        .map(|p| match &p.primitive {
            egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
            egui::epaint::Primitive::Callback(_) => 0,
        })
        .sum()
}

/// Flow layout and painting of a page of text with placed containers.
pub struct FlowProbe {
    ctx: egui::Context,
    tokens: ThemeTokens,
    text: String,
    doc: notecraft_markdown::Document,
    runs: Vec<notecraft_markdown::ContainerRun>,
    geometry: Vec<Container>,
}

impl FlowProbe {
    /// A page of `containers` containers, one paragraph each; `placed` of them sit at their
    /// own position (a grid), the rest stack in the flow.
    pub fn new(containers: usize, placed: usize) -> Self {
        let mut text = String::new();
        for n in 0..containers {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&format!(
                "Note {n}: the quick brown fox jumps over the lazy dog, with **bold**, \
                 *italic*, and a [link](https://example.com) in the line."
            ));
        }
        let doc = notecraft_markdown::parse(&text);
        let runs = notecraft_markdown::split_containers(&text, &doc);
        let geometry = runs
            .iter()
            .enumerate()
            .map(|(i, run)| {
                if i < placed {
                    let (col, row) = ((i % 4) as f32, (i / 4) as f32);
                    Container::at(
                        &run.id,
                        Vec2::new(40.0 + col * 300.0, 140.0 + row * 90.0),
                        280.0,
                    )
                } else {
                    Container::flow(&run.id)
                }
            })
            .collect();
        Self {
            ctx: egui::Context::default(),
            tokens: ThemeTokens::for_variant(Preset::M365, false),
            text,
            doc,
            runs,
            geometry,
        }
    }

    /// Containers on the page.
    pub fn containers(&self) -> usize {
        self.runs.len()
    }

    /// Parse the page text and split it into containers (what a text edit costs once).
    pub fn parse(&self) -> usize {
        let doc = notecraft_markdown::parse(&self.text);
        notecraft_markdown::split_containers(&self.text, &doc).len()
    }

    /// One frame: lay the page out. Returns the number of laid out items.
    pub fn layout(&mut self) -> usize {
        let (text, doc, runs, geometry, tokens) = (
            &self.text,
            &self.doc,
            &self.runs,
            &self.geometry,
            &self.tokens,
        );
        let mut items = 0;
        run_frame(&self.ctx, |ui| {
            let input = Input {
                text,
                doc,
                runs,
                geometry,
                cursor: None,
                preedit: "",
                objects: &[],
                links: None,
                tags: None,
            };
            let flow = flow::layout(ui.painter(), &input, 1.0, tokens, &mut NoPictures);
            items = flow.items_len();
        });
        items
    }

    /// One frame: lay the page out and paint it, then tessellate. Returns the vertex count.
    pub fn layout_and_paint(&mut self) -> usize {
        let (text, doc, runs, geometry, tokens) = (
            &self.text,
            &self.doc,
            &self.runs,
            &self.geometry,
            &self.tokens,
        );
        run_frame(&self.ctx, |ui| {
            let input = Input {
                text,
                doc,
                runs,
                geometry,
                cursor: None,
                preedit: "",
                objects: &[],
                links: None,
                tags: None,
            };
            let flow = flow::layout(ui.painter(), &input, 1.0, tokens, &mut NoPictures);
            let map = PageToScreen {
                origin: egui::Pos2::ZERO,
                zoom: 1.0,
            };
            flow::paint(ui.painter(), map, &flow, tokens);
        })
    }
}

/// Painting of the ink layer, as the canvas does each frame.
pub struct InkProbe {
    ctx: egui::Context,
    ink: InkUi,
    layer: InkLayer,
}

impl InkProbe {
    pub fn new(layer: InkLayer) -> Self {
        Self {
            ctx: egui::Context::default(),
            ink: InkUi::default(),
            layer,
        }
    }

    /// One frame: the highlighter pass, then the pen pass, then tessellate. The page is
    /// 1100 by 700 units at 100% zoom, so most of a 500 stroke page is on screen.
    pub fn frame(&mut self) -> usize {
        self.frame_with(true)
    }

    /// [`Self::frame`] without the tessellation (the egui side of the cost is left out).
    pub fn frame_shapes_only(&mut self) -> usize {
        self.frame_with(false)
    }

    fn frame_with(&mut self, tessellate: bool) -> usize {
        let (ink, layer) = (&mut self.ink, &self.layer);
        run_frame_with(&self.ctx, tessellate, |ui| {
            let map = PageToScreen {
                origin: egui::Pos2::ZERO,
                zoom: 1.0,
            };
            let visible = Aabb::from_corners(Vec2::new(0.0, 0.0), Vec2::new(1280.0, 800.0));
            let painter = ui.painter();
            let none: Option<(&[InkPoint], notecraft_engine::PenStyle)> = None;
            ink.paint_highlights(
                painter,
                map,
                visible,
                Some("page"),
                Some(layer),
                none,
                egui::Color32::WHITE,
            );
            ink.paint_pens(painter, map, visible, Some("page"), Some(layer), none);
        })
    }
}
