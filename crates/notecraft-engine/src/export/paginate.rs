//! Cutting a page into paper-sized tiles (docs/printing.md section 3).
//!
//! 1. The bounds are the box around everything the page draws.
//! 2. Fit to width shrinks the page so its width fits the printable width (it never enlarges);
//!    actual size is 96 page units to the inch.
//! 3. Tiles are cut top to bottom. A cut never goes through a line of text: it moves up to the
//!    nearest gap between lines, first within 15 percent of the tile height and then within
//!    the lower 60 percent, with a short move down (into the paper margin) tried between the
//!    two. Only when text fills the whole range with no gap (lines of side-by-side
//!    containers overlap everywhere) is the cut made through text. Ink and images may be cut.

use notecraft_canvas::paper::PaperSize;

use super::display::{Laid, Rect};
use super::model::{Fit, Orientation, PdfOptions};

/// Points per page unit at 100 percent (96 units to the inch, 72 points to the inch).
pub const POINTS_PER_UNIT: f32 = 0.75;
/// Paper margin, in points: half an inch.
pub const MARGIN_PT: f32 = 36.0;
/// Room under the content for "Page n of m", in points.
pub const FOOTER_PT: f32 = 20.0;
/// Most PDF pages one page is cut into.
pub const MAX_TILES: usize = 1_000;
/// How far up a cut may move first, as a share of the tile height.
const NEAR: f32 = 0.15;
/// How far up a cut may move at most, as a share of the tile height.
const FAR: f32 = 0.6;
/// How far down a cut may move into the bottom margin, in page units (18 points at most).
const OVERSHOOT: f32 = 24.0;
/// Two edges closer than this are the same edge.
const EPS: f32 = 0.01;

/// How a page sits on the paper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// Paper size in points.
    pub width_pt: f32,
    pub height_pt: f32,
    /// Points per page unit.
    pub k: f32,
    /// The page unit at the left edge of the content area.
    pub origin_x: f32,
}

impl Geometry {
    /// Height of the content area in page units.
    pub fn tile_height(&self) -> f32 {
        ((self.height_pt - 2.0 * MARGIN_PT - FOOTER_PT) / self.k).max(1.0)
    }
}

/// The paper in points, portrait or landscape.
pub fn paper_points(size: PaperSize, orientation: Orientation) -> (f32, f32) {
    let units = size
        .size()
        .unwrap_or(PaperSize::Letter.size().unwrap_or_default());
    let (w, h) = (units.x * POINTS_PER_UNIT, units.y * POINTS_PER_UNIT);
    match orientation {
        Orientation::Portrait => (w, h),
        Orientation::Landscape => (h, w),
    }
}

/// The geometry for content in `bounds` on `paper`.
pub fn geometry(bounds: Rect, paper: PaperSize, options: &PdfOptions) -> Geometry {
    let (width_pt, height_pt) = paper_points(paper, options.orientation);
    let printable_w = (width_pt - 2.0 * MARGIN_PT).max(1.0);
    let content_w = bounds.width().max(1.0);
    let scale = match options.fit {
        Fit::Width => (printable_w / (content_w * POINTS_PER_UNIT)).min(1.0),
        Fit::Actual => 1.0,
        Fit::Percent(p) if p.is_finite() => (p / 100.0).clamp(0.1, 4.0),
        Fit::Percent(_) => 1.0,
    };
    Geometry {
        width_pt,
        height_pt,
        k: scale * POINTS_PER_UNIT,
        origin_x: bounds.x0,
    }
}

/// The box around everything on the page. An empty page gets a small box at the origin.
pub fn bounds(laid: &Laid) -> Rect {
    laid.bounds()
        .filter(|b| b.x0.is_finite() && b.y0.is_finite() && b.x1.is_finite() && b.y1.is_finite())
        .unwrap_or_else(|| Rect::new(0.0, 0.0, 1.0, 1.0))
}

/// Cut `top..bottom` into tiles of at most `tile_h`, never through a band of `bands`
/// (the vertical extents of lines of text) when a gap can be found.
pub fn cut(top: f32, bottom: f32, tile_h: f32, bands: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut tiles = Vec::new();
    let mut start = top;
    while bottom - start > tile_h + EPS && tiles.len() + 1 < MAX_TILES {
        let target = start + tile_h;
        let at = best_cut(start, target, tile_h, bands);
        tiles.push((start, at));
        start = at;
    }
    tiles.push((start, bottom.max(start)));
    tiles
}

/// Whether a cut at `y` goes through a line of text.
fn splits_text(y: f32, bands: &[(f32, f32)]) -> bool {
    bands.iter().any(|(t, b)| y > t + EPS && y < b - EPS)
}

fn best_cut(start: f32, target: f32, tile_h: f32, bands: &[(f32, f32)]) -> f32 {
    if !splits_text(target, bands) {
        return target;
    }
    // The edges of lines above the target are the places a cut can go.
    let mut candidates: Vec<f32> = bands
        .iter()
        .flat_map(|(t, b)| [*t, *b])
        .filter(|y| *y < target && *y > start + EPS)
        .collect();
    candidates.sort_by(|a, b| b.total_cmp(a));
    let near = target - tile_h * NEAR;
    if let Some(y) = candidates
        .iter()
        .find(|y| **y >= near && !splits_text(**y, bands))
    {
        return *y;
    }
    // Just below the target there may be a gap that still fits in the margin.
    let below = bands
        .iter()
        .flat_map(|(t, b)| [*t, *b])
        .filter(|y| *y > target && *y <= target + OVERSHOOT && !splits_text(*y, bands))
        .fold(None, |best: Option<f32>, y| {
            Some(best.map_or(y, |b| b.min(y)))
        });
    if let Some(y) = below {
        return y;
    }
    let far = target - tile_h * FAR;
    if let Some(y) = candidates
        .iter()
        .find(|y| **y >= far && !splits_text(**y, bands))
    {
        return *y;
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(spacing: f32, count: usize, height: f32) -> Vec<(f32, f32)> {
        (0..count)
            .map(|i| (i as f32 * spacing, i as f32 * spacing + height))
            .collect()
    }

    #[test]
    fn a_page_that_fits_is_one_tile() {
        assert_eq!(cut(0.0, 500.0, 900.0, &[]), vec![(0.0, 500.0)]);
    }

    #[test]
    fn a_cut_moves_up_to_the_gap_between_lines() {
        // Lines 20 high every 24; the target at 100 is inside the line 96..116.
        let bands = lines(24.0, 60, 20.0);
        let tiles = cut(0.0, 400.0, 100.0, &bands);
        assert!(tiles.len() >= 4);
        let (first_top, first_bottom) = tiles[0];
        assert_eq!(first_top, 0.0);
        assert!((85.0..=100.0).contains(&first_bottom), "{first_bottom}");
        for (_, at) in &tiles[..tiles.len() - 1] {
            assert!(!splits_text(*at, &bands), "cut at {at} splits a line");
        }
    }

    #[test]
    fn tiles_cover_the_page_without_gaps() {
        let bands = lines(24.0, 60, 20.0);
        let tiles = cut(10.0, 1400.0, 300.0, &bands);
        assert_eq!(tiles.first().map(|t| t.0), Some(10.0));
        assert_eq!(tiles.last().map(|t| t.1), Some(1400.0));
        for pair in tiles.windows(2) {
            assert_eq!(pair[0].1, pair[1].0);
        }
    }

    #[test]
    fn text_with_no_gap_is_cut_at_the_target() {
        // One band covers everything.
        let tiles = cut(0.0, 500.0, 100.0, &[(0.0, 500.0)]);
        assert_eq!(tiles[0], (0.0, 100.0));
    }

    #[test]
    fn fit_to_width_shrinks_but_never_enlarges() {
        let options = PdfOptions::default();
        let wide = geometry(
            Rect::new(0.0, 0.0, 1440.0, 100.0),
            PaperSize::Letter,
            &options,
        );
        assert!(wide.k < POINTS_PER_UNIT);
        let narrow = geometry(
            Rect::new(0.0, 0.0, 200.0, 100.0),
            PaperSize::Letter,
            &options,
        );
        assert_eq!(narrow.k, POINTS_PER_UNIT);
        let landscape = PdfOptions {
            orientation: Orientation::Landscape,
            ..PdfOptions::default()
        };
        let g = geometry(
            Rect::new(0.0, 0.0, 200.0, 100.0),
            PaperSize::Letter,
            &landscape,
        );
        assert_eq!((g.width_pt, g.height_pt), (792.0, 612.0));
    }
}
