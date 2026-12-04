//! The print preview (docs/printing.md section 2): the first sheets of a print job as plain
//! drawing operations in points, so a window can draw them with no PDF reader.
//!
//! There is no practical pure-Rust PDF rasterizer (docs/printing.md section 7), so the preview
//! does not read the PDF back. It takes the plan the PDF writer takes (the same layout, the
//! same cut points, the same transform and clip per sheet) and returns the operations instead of
//! writing them, so what it shows is what the PDF holds, drawn with the window's own font.

use notecraft_canvas::paper::{line_positions, RuleKind};

use super::display::{palette, Item, Rect, Rgb, Slot};
use super::model::{PdfError, PdfInput};
use super::paginate::{FOOTER_PT, MARGIN_PT};
use super::write::shows_in;

/// Most sheets a preview holds.
pub const MAX_PREVIEW_SHEETS: usize = 64;
/// Most operations on one sheet; a denser sheet is cut short (the PDF is not).
const MAX_OPS: usize = 20_000;

/// One thing to draw on a sheet, in points from its top left corner, y down.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewOp {
    /// A rectangle with an optional fill and outline.
    Rect {
        rect: [f32; 4],
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f32)>,
    },
    Line {
        from: [f32; 2],
        to: [f32; 2],
        color: Rgb,
        width: f32,
    },
    Disc {
        center: [f32; 2],
        radius: f32,
        color: Rgb,
    },
    Poly {
        points: Vec<[f32; 2]>,
        closed: bool,
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f32)>,
    },
    /// Text with its baseline at `y`. `centered` means `x` is the middle of the text.
    Text {
        x: f32,
        y: f32,
        size: f32,
        color: Rgb,
        bold: bool,
        italic: bool,
        centered: bool,
        text: String,
    },
    /// A picture, drawn as a light box.
    Picture { rect: [f32; 4] },
    /// Ink triangles, three points each.
    Ink {
        triangles: Vec<[[f32; 2]; 3]>,
        color: Rgb,
        opacity: f32,
        highlighter: bool,
    },
}

/// One sheet of paper.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewSheet {
    pub width_pt: f32,
    pub height_pt: f32,
    /// The page color to paint the sheet with, if the job prints it.
    pub paper: Option<Rgb>,
    /// Index into `PdfInput::pages` of the page this sheet shows.
    pub page: usize,
    /// 1-based sheet number and the number of sheets in the whole job.
    pub number: usize,
    pub total: usize,
    /// Everything but the footer is clipped to this rectangle (left, top, right, bottom).
    pub clip: [f32; 4],
    pub ops: Vec<PreviewOp>,
}

/// The first `max` sheets of the job, `max` capped at [`MAX_PREVIEW_SHEETS`].
pub(super) fn build(input: &PdfInput<'_>, max: usize) -> Result<Vec<PreviewSheet>, PdfError> {
    if input.pages.is_empty() {
        return Err(PdfError::NoPages);
    }
    let max = max.min(MAX_PREVIEW_SHEETS);
    let (planned, _tiles, _faces) = super::plan(false, input)?;
    let total: usize = planned.iter().map(|p| p.tiles.len()).sum();
    let mut sheets = Vec::new();
    let mut number = 0usize;
    'pages: for (page, plan) in planned.iter().enumerate() {
        let g = plan.geometry;
        let slots = plan.laid.slots();
        for &(top, bottom) in &plan.tiles {
            if sheets.len() >= max {
                break 'pages;
            }
            number += 1;
            let tx = |x: f32| (x - g.origin_x) * g.k + MARGIN_PT;
            let ty = |y: f32| (y - top) * g.k + MARGIN_PT;
            let pt = |p: (f32, f32)| [tx(p.0), ty(p.1)];
            let area = |r: Rect| [tx(r.x0), ty(r.y0), tx(r.x1), ty(r.y1)];
            let mut ops = Vec::new();
            if input.options.paper_lines {
                paper_ops(
                    &mut ops,
                    &plan.style,
                    (g.origin_x - MARGIN_PT / g.k, top),
                    (g.origin_x + (g.width_pt - MARGIN_PT) / g.k, bottom),
                    &tx,
                    &ty,
                );
            }
            for slot in &slots {
                match slot {
                    Slot::Items(range) => {
                        for item in plan.laid.items.get(range.clone()).unwrap_or_default() {
                            if ops.len() >= MAX_OPS {
                                break;
                            }
                            if !shows_in(item.bounds(), matches!(item, Item::Text(_)), top, bottom)
                            {
                                continue;
                            }
                            match item {
                                Item::Text(run) => ops.push(PreviewOp::Text {
                                    x: tx(run.x),
                                    y: ty(run.baseline),
                                    size: run.size * g.k,
                                    color: run.color,
                                    bold: run.synth_bold,
                                    italic: run.synth_italic,
                                    centered: false,
                                    text: run.text.clone(),
                                }),
                                Item::Fill { rect, color }
                                | Item::RoundFill { rect, color, .. } => {
                                    ops.push(PreviewOp::Rect {
                                        rect: area(*rect),
                                        fill: Some(*color),
                                        stroke: None,
                                    });
                                }
                                Item::Frame {
                                    rect, color, width, ..
                                } => ops.push(PreviewOp::Rect {
                                    rect: area(*rect),
                                    fill: None,
                                    stroke: Some((*color, width * g.k)),
                                }),
                                Item::Line {
                                    from,
                                    to,
                                    color,
                                    width,
                                } => ops.push(PreviewOp::Line {
                                    from: pt(*from),
                                    to: pt(*to),
                                    color: *color,
                                    width: width * g.k,
                                }),
                                Item::Disc {
                                    center,
                                    radius,
                                    color,
                                } => ops.push(PreviewOp::Disc {
                                    center: pt(*center),
                                    radius: radius * g.k,
                                    color: *color,
                                }),
                                Item::Poly {
                                    points,
                                    closed,
                                    fill,
                                    stroke,
                                } => ops.push(PreviewOp::Poly {
                                    points: points.iter().map(|p| pt(*p)).collect(),
                                    closed: *closed,
                                    fill: *fill,
                                    stroke: stroke.map(|(c, w)| (c, w * g.k)),
                                }),
                                Item::Image { rect, .. } => {
                                    ops.push(PreviewOp::Picture { rect: area(*rect) })
                                }
                                Item::Link { .. } => {}
                            }
                        }
                    }
                    Slot::Shape(_) => {}
                    Slot::Ink(i) => {
                        let Some(shape) = plan.laid.ink.get(*i) else {
                            continue;
                        };
                        if ops.len() >= MAX_OPS || !shows_in(shape.bounds, false, top, bottom) {
                            continue;
                        }
                        ops.push(PreviewOp::Ink {
                            triangles: shape
                                .triangles
                                .iter()
                                .map(|[a, b, c]| [pt(*a), pt(*b), pt(*c)])
                                .collect(),
                            color: shape.color,
                            opacity: shape.opacity,
                            highlighter: shape.highlighter,
                        });
                    }
                }
            }
            if input.options.footer {
                ops.push(PreviewOp::Text {
                    x: g.width_pt / 2.0,
                    y: g.height_pt - MARGIN_PT + FOOTER_PT * 0.1,
                    size: 9.0,
                    color: palette::MUTED,
                    bold: false,
                    italic: false,
                    centered: true,
                    text: format!("Page {number} of {total}"),
                });
            }
            let paper = if input.options.page_color {
                plan.style.color.map(|c| [c[0], c[1], c[2]])
            } else {
                None
            };
            sheets.push(PreviewSheet {
                width_pt: g.width_pt,
                height_pt: g.height_pt,
                paper,
                page,
                number,
                total,
                clip: [
                    0.0,
                    MARGIN_PT,
                    g.width_pt,
                    ((bottom - top) * g.k + MARGIN_PT).min(g.height_pt),
                ],
                ops,
            });
        }
    }
    Ok(sheets)
}

/// Rule lines and the margin line behind the content (dotted paper is left out).
fn paper_ops(
    ops: &mut Vec<PreviewOp>,
    style: &crate::view::PageStyle,
    (x0, top): (f32, f32),
    (x1, bottom): (f32, f32),
    tx: &dyn Fn(f32) -> f32,
    ty: &dyn Fn(f32) -> f32,
) {
    let rules = style.rule_lines;
    let color = style
        .rule_color
        .map_or(palette::RULE, |c| [c[0], c[1], c[2]]);
    let spacing = rules.spacing();
    if matches!(rules.kind(), RuleKind::Lines | RuleKind::Grid) {
        for y in line_positions(spacing, top, bottom) {
            ops.push(PreviewOp::Line {
                from: [tx(x0), ty(y)],
                to: [tx(x1), ty(y)],
                color,
                width: 0.5,
            });
        }
        if rules.kind() == RuleKind::Grid {
            for x in line_positions(spacing, x0, x1) {
                ops.push(PreviewOp::Line {
                    from: [tx(x), ty(top)],
                    to: [tx(x), ty(bottom)],
                    color,
                    width: 0.5,
                });
            }
        }
    }
    if let Some(margin) = rules.margin() {
        ops.push(PreviewOp::Line {
            from: [tx(margin), ty(top)],
            to: [tx(margin), ty(bottom)],
            color: palette::MARGIN_LINE,
            width: 0.5,
        });
    }
}
