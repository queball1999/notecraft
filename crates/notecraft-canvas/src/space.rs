//! Insert Space (PR 3.3, CV-10): which objects a dragged line pushes, and how far. Pure math;
//! the engine applies the result as one undo step.

use notecraft_core::Aabb;

use crate::snap::Axis;

/// The farthest one drag may push or pull, in page units.
pub const MAX_SHIFT: f32 = 100_000.0;

/// The outcome of an Insert Space drag over some boxes.
#[derive(Clone, Debug, PartialEq)]
pub struct Shift {
    /// The distance the moved boxes travel along the axis (positive pushes, negative pulls).
    pub amount: f32,
    /// For each input box, whether it moves.
    pub moves: Vec<bool>,
}

/// Plan a drag. `axis` is [`Axis::Y`] for a horizontal line that pushes content down (and
/// pulls it up), and [`Axis::X`] for a vertical line that pushes content right. `at` is the
/// line's position on that axis and `amount` how far the pointer dragged.
///
/// A box moves when it lies wholly beyond the line (its near edge is at or past `at`). A box
/// that the line crosses stays. Pulling never takes a box past the line: it is limited to the
/// gap between the line and the nearest box that moves, so only empty space is removed.
pub fn plan(axis: Axis, at: f32, amount: f32, boxes: &[Aabb]) -> Shift {
    let near = |b: &Aabb| match axis {
        Axis::X => b.min.x,
        Axis::Y => b.min.y,
    };
    let moves: Vec<bool> = boxes
        .iter()
        .map(|b| near(b).is_finite() && at.is_finite() && near(b) >= at)
        .collect();
    let amount = if amount.is_finite() {
        amount.clamp(-MAX_SHIFT, MAX_SHIFT)
    } else {
        0.0
    };
    let gap = boxes
        .iter()
        .zip(&moves)
        .filter(|(_, moved)| **moved)
        .map(|(b, _)| near(b) - at)
        .fold(f32::INFINITY, f32::min);
    let amount = if amount < 0.0 {
        if gap.is_finite() {
            amount.max(-gap)
        } else {
            0.0
        }
    } else {
        amount
    };
    let any = moves.iter().any(|m| *m);
    Shift {
        amount: if any { amount } else { 0.0 },
        moves,
    }
}

#[cfg(test)]
mod tests {
    use notecraft_core::Vec2;

    use super::*;

    fn b(x0: f32, y0: f32, x1: f32, y1: f32) -> Aabb {
        Aabb::new(Vec2::new(x0, y0), Vec2::new(x1, y1))
    }

    #[test]
    fn content_below_the_line_is_pushed_down() {
        let boxes = [
            b(0.0, 0.0, 50.0, 40.0),
            b(0.0, 100.0, 50.0, 140.0),
            b(0.0, 300.0, 50.0, 340.0),
        ];
        let s = plan(Axis::Y, 80.0, 60.0, &boxes);
        assert_eq!(s.moves, [false, true, true]);
        assert_eq!(s.amount, 60.0);
    }

    #[test]
    fn a_box_the_line_crosses_stays() {
        let boxes = [b(0.0, 50.0, 50.0, 150.0), b(0.0, 200.0, 50.0, 220.0)];
        let s = plan(Axis::Y, 100.0, 30.0, &boxes);
        assert_eq!(s.moves, [false, true]);
    }

    #[test]
    fn pulling_up_removes_only_the_empty_gap() {
        let boxes = [b(0.0, 10.0, 50.0, 40.0), b(0.0, 150.0, 50.0, 190.0)];
        // The line is at 60; the next box starts 90 below it, so 90 is the most to remove.
        let s = plan(Axis::Y, 60.0, -500.0, &boxes);
        assert_eq!(s.moves, [false, true]);
        assert_eq!(s.amount, -90.0);
        let s = plan(Axis::Y, 60.0, -30.0, &boxes);
        assert_eq!(s.amount, -30.0);
    }

    #[test]
    fn a_vertical_line_pushes_right() {
        let boxes = [b(0.0, 0.0, 40.0, 40.0), b(200.0, 0.0, 240.0, 40.0)];
        let s = plan(Axis::X, 100.0, 25.0, &boxes);
        assert_eq!(s.moves, [false, true]);
        assert_eq!(s.amount, 25.0);
    }

    #[test]
    fn nothing_to_move_means_no_shift_and_bad_numbers_are_safe() {
        let boxes = [b(0.0, 0.0, 40.0, 40.0)];
        let s = plan(Axis::Y, 500.0, 25.0, &boxes);
        assert_eq!(s.amount, 0.0);
        assert_eq!(s.moves, [false]);
        let s = plan(Axis::Y, f32::NAN, 25.0, &boxes);
        assert_eq!(s.moves, [false]);
        let far = [b(0.0, 5.0, 1.0, 6.0)];
        assert_eq!(plan(Axis::Y, 0.0, 1.0e12, &far).amount, MAX_SHIFT);
        assert_eq!(plan(Axis::Y, 0.0, f32::INFINITY, &far).amount, 0.0);
    }
}
