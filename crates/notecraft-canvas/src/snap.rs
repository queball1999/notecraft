//! Snapping while objects are dragged (PR 3.3, CV-09): to the rule lines or grid of the page,
//! and to the edges and centers of nearby objects (alignment guides). Pure math: the front end
//! passes the box being dragged and the boxes of the other objects, and draws the guides.

use notecraft_core::{Aabb, Vec2};

use crate::paper::{RuleKind, RuleLines};

/// How near an edge must come to a line to snap to it, in screen points.
pub const SNAP_REACH_POINTS: f32 = 6.0;
/// Most other boxes looked at; a page with more still snaps to the first ones.
pub const MAX_OTHERS: usize = 2_000;

/// Which axis a guide line or a snap is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// A vertical line at some x (it aligns x positions).
    X,
    /// A horizontal line at some y.
    Y,
}

/// The spacing of the lines objects snap to. A spacing of 0 means no lines on that axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub dx: f32,
    pub dy: f32,
}

impl Grid {
    /// The lines of a page's rule style: ruled paper has horizontal lines only, a grid or dots
    /// have both, and no rule lines have none.
    pub fn of(style: RuleLines) -> Option<Self> {
        let spacing = style.spacing();
        if spacing <= 0.0 {
            return None;
        }
        match style.kind() {
            RuleKind::None => None,
            RuleKind::Lines => Some(Self {
                dx: 0.0,
                dy: spacing,
            }),
            RuleKind::Grid | RuleKind::Dots => Some(Self {
                dx: spacing,
                dy: spacing,
            }),
        }
    }
}

/// An alignment guide to draw: a line at `at` on `axis`, from `from` to `to` along the other
/// axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub axis: Axis,
    pub at: f32,
    pub from: f32,
    pub to: f32,
}

/// The result of snapping a drag.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapped {
    /// The displacement to use instead of the pointer's.
    pub delta: Vec2,
    /// The guides to show, one per aligned line.
    pub guides: Vec<Guide>,
}

/// The three lines of a box on one axis: low edge, center, high edge.
fn lines(b: Aabb, axis: Axis) -> [f32; 3] {
    match axis {
        Axis::X => [b.min.x, (b.min.x + b.max.x) / 2.0, b.max.x],
        Axis::Y => [b.min.y, (b.min.y + b.max.y) / 2.0, b.max.y],
    }
}

/// The nearest grid line to `v`, or `None` when there is no grid on this axis.
fn grid_line(v: f32, spacing: f32) -> Option<f32> {
    (spacing > 0.0 && spacing.is_finite()).then(|| (v / spacing).round() * spacing)
}

/// The correction (to add to the drag) that brings a line of the dragged box onto a target on
/// one axis: the smallest one within `reach`. An object line wins a tie against the grid.
fn best_offset(
    moving: [f32; 3],
    others: &[Aabb],
    axis: Axis,
    grid: f32,
    reach: f32,
) -> Option<f32> {
    let mut best: Option<(f32, bool)> = None;
    let mut consider = |offset: f32, guided: bool| {
        if !offset.is_finite() || offset.abs() > reach {
            return;
        }
        let better = match best {
            None => true,
            Some((b, g)) => {
                offset.abs() < b.abs() - 1e-4
                    || ((offset.abs() - b.abs()).abs() <= 1e-4 && guided && !g)
            }
        };
        if better {
            best = Some((offset, guided));
        }
    };
    for other in others.iter().take(MAX_OTHERS) {
        for target in lines(*other, axis) {
            for mine in moving {
                consider(target - mine, true);
            }
        }
    }
    // The grid takes the outer edges of the box, not its center.
    for mine in [moving[0], moving[2]] {
        if let Some(line) = grid_line(mine, grid) {
            consider(line - mine, false);
        }
    }
    best.map(|(offset, _)| offset)
}

/// Snap the drag of a box. `start` is the box before the drag, `delta` how far the pointer has
/// moved it, `others` the boxes it may align with, `grid` the page lines (or `None`), and
/// `reach` the snap distance in page units (use [`SNAP_REACH_POINTS`] over the zoom).
///
/// Each axis snaps on its own to the nearest target within `reach`. A guide is returned for
/// every object line the snapped box lines up with exactly.
pub fn snap_move(
    start: Aabb,
    delta: Vec2,
    others: &[Aabb],
    grid: Option<Grid>,
    reach: f32,
) -> Snapped {
    let delta = delta.finite_or_zero();
    let reach = if reach.is_finite() {
        reach.max(0.0)
    } else {
        0.0
    };
    let moved = |d: Vec2| Aabb::new(start.min + d, start.max + d);
    let mut now = moved(delta);
    let mut out = delta;
    let (gx, gy) = grid.map_or((0.0, 0.0), |g| (g.dx, g.dy));
    for axis in [Axis::X, Axis::Y] {
        let spacing = if axis == Axis::X { gx } else { gy };
        if let Some(offset) = best_offset(lines(now, axis), others, axis, spacing, reach) {
            match axis {
                Axis::X => out.x += offset,
                Axis::Y => out.y += offset,
            }
            now = moved(out);
        }
    }
    Snapped {
        delta: out,
        guides: guides(now, others),
    }
}

/// The guides for a box in place: every line of an other box that one of its lines matches.
fn guides(now: Aabb, others: &[Aabb]) -> Vec<Guide> {
    const EXACT: f32 = 0.01;
    let mut out: Vec<Guide> = Vec::new();
    for axis in [Axis::X, Axis::Y] {
        for other in others.iter().take(MAX_OTHERS) {
            for target in lines(*other, axis) {
                if !lines(now, axis).iter().any(|m| (m - target).abs() <= EXACT) {
                    continue;
                }
                let (from, to) = match axis {
                    Axis::X => (now.min.y.min(other.min.y), now.max.y.max(other.max.y)),
                    Axis::Y => (now.min.x.min(other.min.x), now.max.x.max(other.max.x)),
                };
                match out
                    .iter_mut()
                    .find(|g| g.axis == axis && (g.at - target).abs() <= EXACT)
                {
                    Some(g) => {
                        g.from = g.from.min(from);
                        g.to = g.to.max(to);
                    }
                    None => out.push(Guide {
                        axis,
                        at: target,
                        from,
                        to,
                    }),
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(x0: f32, y0: f32, x1: f32, y1: f32) -> Aabb {
        Aabb::new(Vec2::new(x0, y0), Vec2::new(x1, y1))
    }

    #[test]
    fn a_grid_per_rule_style() {
        assert_eq!(Grid::of(RuleLines::None), None);
        let ruled = Grid::of(RuleLines::College).expect("ruled");
        assert_eq!(ruled.dx, 0.0);
        assert!((ruled.dy - 27.0).abs() < 1e-3);
        let grid = Grid::of(RuleLines::GridLarge).expect("grid");
        assert_eq!((grid.dx, grid.dy), (48.0, 48.0));
        assert!(Grid::of(RuleLines::Dotted).is_some());
    }

    #[test]
    fn the_box_snaps_to_the_grid_within_reach() {
        let grid = Some(Grid { dx: 24.0, dy: 24.0 });
        let start = b(100.0, 100.0, 150.0, 130.0);
        // The top left corner lands at (122, 98): within 6 of the lines at 120 and 96.
        let s = snap_move(start, Vec2::new(22.0, -2.0), &[], grid, 6.0);
        assert!((s.delta.x - 20.0).abs() < 1e-3, "{:?}", s.delta);
        assert!((s.delta.y - -4.0).abs() < 1e-3, "{:?}", s.delta);
        assert!(s.guides.is_empty(), "the grid draws no guide");
        // Out of reach on x: the left edge at 111 and the right edge at 161 are 9 and 7 from
        // their nearest lines.
        let s = snap_move(start, Vec2::new(11.0, 0.0), &[], grid, 6.0);
        assert!((s.delta.x - 11.0).abs() < 1e-3);
    }

    #[test]
    fn ruled_paper_snaps_only_vertically() {
        let grid = Grid::of(RuleLines::College);
        let start = b(100.0, 100.0, 150.0, 120.0);
        let s = snap_move(start, Vec2::new(3.3, 1.0), &[], grid, 6.0);
        assert!((s.delta.x - 3.3).abs() < 1e-3, "x is free on ruled paper");
        // The top edge is at 101 (7 from the 108 line, 20 from 81) and the bottom edge at
        // 121 (13 from 108, 14 from 135): nothing in reach.
        assert!((s.delta.y - 1.0).abs() < 1e-3);
        let s = snap_move(start, Vec2::new(0.0, 6.0), &[], grid, 6.0);
        // The top edge at 106 is 2 from the 108 line.
        assert!((s.delta.y - 8.0).abs() < 1e-3, "{:?}", s.delta);
    }

    #[test]
    fn edges_and_centers_align_with_other_objects() {
        let other = b(300.0, 0.0, 400.0, 50.0);
        let start = b(0.0, 200.0, 40.0, 240.0);
        // Dragged so the left edge is 3 short of the other's left edge.
        let s = snap_move(start, Vec2::new(297.0, 0.0), &[other], None, 6.0);
        assert!((s.delta.x - 300.0).abs() < 1e-3, "{:?}", s.delta);
        let guide = s
            .guides
            .iter()
            .find(|g| g.axis == Axis::X && (g.at - 300.0).abs() < 1e-3)
            .expect("a vertical guide at the shared left edge");
        assert!(guide.from <= 0.0 && guide.to >= 240.0);
        // Centers: the dragged center x is 20 + d; the other's is 350.
        let s = snap_move(start, Vec2::new(331.0, 0.0), &[other], None, 6.0);
        assert!((s.delta.x - 330.0).abs() < 1e-3, "{:?}", s.delta);
    }

    #[test]
    fn nothing_in_reach_leaves_the_drag_alone() {
        let other = b(300.0, 0.0, 400.0, 50.0);
        let start = b(0.0, 200.0, 40.0, 240.0);
        let s = snap_move(start, Vec2::new(100.0, 100.0), &[other], None, 6.0);
        assert_eq!(s.delta, Vec2::new(100.0, 100.0));
        assert!(s.guides.is_empty());
    }

    #[test]
    fn an_object_line_beats_the_grid_on_a_tie() {
        let grid = Some(Grid { dx: 10.0, dy: 10.0 });
        // The other's left edge is at 103 and the grid line at 100. The box lands exactly on
        // 103, so the object line (offset 0) beats the grid line (offset -3).
        let other = b(103.0, 0.0, 200.0, 20.0);
        let start = b(0.0, 500.0, 30.0, 520.0);
        let s = snap_move(start, Vec2::new(103.0, 0.0), &[other], grid, 6.0);
        assert!((s.delta.x - 103.0).abs() < 1e-3, "{:?}", s.delta);
    }

    #[test]
    fn bad_numbers_are_harmless() {
        let start = b(0.0, 0.0, 10.0, 10.0);
        let s = snap_move(
            start,
            Vec2::new(f32::NAN, f32::INFINITY),
            &[],
            None,
            f32::NAN,
        );
        assert_eq!(s.delta, Vec2::ZERO);
        let junk = b(f32::NAN, f32::NAN, f32::NAN, f32::NAN);
        let s = snap_move(start, Vec2::new(5.0, 5.0), &[junk], None, 6.0);
        assert_eq!(s.delta, Vec2::new(5.0, 5.0));
    }
}
