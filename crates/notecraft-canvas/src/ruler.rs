//! The ruler: a straight edge laid on the page that ink snaps to (docs/architecture.md section
//! 10.7). It is a view aid only: it is never saved, and it is not part of the page.
//!
//! The ruler is a rectangle `length` long and `thickness` wide, turned `angle` degrees
//! clockwise about its center. Its two long sides are the edges a pen follows.

use notecraft_core::{InkPoint, Vec2};

/// Length of a new ruler: 20 cm at 96 per inch.
pub const DEFAULT_LENGTH: f32 = 756.0;
/// Width of the ruler.
pub const THICKNESS: f32 = 72.0;
/// One centimeter, in page units.
pub const CM: f32 = 96.0 / 2.54;
/// Degrees one notch of the mouse wheel turns the ruler.
pub const WHEEL_DEGREES: f32 = 1.0;

/// A ruler on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruler {
    pub center: Vec2,
    /// Degrees clockwise, at least 0 and under 360.
    pub angle: f32,
    pub length: f32,
}

impl Default for Ruler {
    fn default() -> Self {
        Self {
            center: Vec2::new(480.0, 360.0),
            angle: 0.0,
            length: DEFAULT_LENGTH,
        }
    }
}

impl Ruler {
    /// This ruler with every number made finite and in range.
    pub fn bounded(mut self) -> Self {
        let finite = |v: f32| {
            if v.is_finite() {
                v.clamp(-1.0e6, 1.0e6)
            } else {
                0.0
            }
        };
        self.center = Vec2::new(finite(self.center.x), finite(self.center.y));
        self.angle = if self.angle.is_finite() {
            self.angle.rem_euclid(360.0)
        } else {
            0.0
        };
        self.length = if self.length.is_finite() {
            self.length.clamp(CM, 20_000.0)
        } else {
            DEFAULT_LENGTH
        };
        self
    }

    /// The unit vector along the ruler's long sides.
    pub fn direction(&self) -> Vec2 {
        let (s, c) = self.angle.to_radians().sin_cos();
        Vec2::new(c, s)
    }

    /// The unit vector across the ruler, pointing from its first edge to its second.
    pub fn normal(&self) -> Vec2 {
        let d = self.direction();
        Vec2::new(-d.y, d.x)
    }

    /// The two long edges as segments (start, end): the one on the ruler's upper side first
    /// when it is not turned.
    pub fn edges(&self) -> [(Vec2, Vec2); 2] {
        let d = self.direction() * (self.length / 2.0);
        let n = self.normal() * (THICKNESS / 2.0);
        [
            (self.center - d - n, self.center + d - n),
            (self.center - d + n, self.center + d + n),
        ]
    }

    /// The four corners, clockwise from the top left of an unturned ruler.
    pub fn corners(&self) -> [Vec2; 4] {
        let [(a0, a1), (b0, b1)] = self.edges();
        [a0, a1, b1, b0]
    }

    /// Whether `p` is on the ruler's body.
    pub fn contains(&self, p: Vec2) -> bool {
        let rel = p - self.center;
        let along = rel.dot(self.direction());
        let across = rel.dot(self.normal());
        along.abs() <= self.length / 2.0 && across.abs() <= THICKNESS / 2.0
    }

    /// The ruler turned `degrees` more about its center.
    pub fn rotated_by(mut self, degrees: f32) -> Self {
        if degrees.is_finite() {
            self.angle = (self.angle + degrees).rem_euclid(360.0);
        }
        self
    }

    /// The ruler with its center at `center`.
    pub fn moved_to(mut self, center: Vec2) -> Self {
        self.center = center;
        self.bounded()
    }

    /// The edge a pen starting at `start` follows: the one within `reach` of the point, along
    /// the ruler (or just past its ends), and nearer if both are. `None` when the point is
    /// not near an edge.
    pub fn edge_near(&self, start: Vec2, reach: f32) -> Option<(Vec2, Vec2)> {
        let reach = if reach.is_finite() {
            reach.max(0.0)
        } else {
            0.0
        };
        let mut best: Option<(f32, (Vec2, Vec2))> = None;
        for (a, b) in self.edges() {
            let dir = self.direction();
            let along = (start - a).dot(dir);
            if along < -reach || along > self.length + reach {
                continue;
            }
            let distance = (start - a).dot(self.normal()).abs();
            if distance <= reach && best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, (a, b)));
            }
        }
        best.map(|(_, edge)| edge)
    }

    /// `points` laid along the edge the first point is near, as a straight stroke from where
    /// the pen went down to where it came up, kept within the ruler's length. `None` (use
    /// the points as drawn) when the first point is not within `reach` of an edge, or the
    /// stroke has no points.
    pub fn snap_stroke(&self, points: &[InkPoint], reach: f32) -> Option<Vec<InkPoint>> {
        let first = points.first()?;
        let (a, b) = self.edge_near(first.pos(), reach)?;
        let dir = b - a;
        let length = dir.length();
        if length <= f32::EPSILON {
            return None;
        }
        let dir = dir / length;
        let on_edge = |p: &InkPoint| {
            let t = (p.pos() - a).dot(dir).clamp(0.0, length);
            let q = a + dir * t;
            InkPoint::new(q.x, q.y, p.pressure)
        };
        let last = points.last()?;
        if points.len() == 1 {
            return Some(vec![on_edge(first)]);
        }
        Some(vec![on_edge(first), on_edge(last)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Ruler {
        Ruler {
            center: Vec2::new(500.0, 300.0),
            angle: 0.0,
            length: 400.0,
        }
    }

    #[test]
    fn the_edges_lie_half_the_thickness_from_the_center() {
        let [top, bottom] = flat().edges();
        assert_eq!(top.0, Vec2::new(300.0, 300.0 - THICKNESS / 2.0));
        assert_eq!(top.1, Vec2::new(700.0, 300.0 - THICKNESS / 2.0));
        assert_eq!(bottom.0.y, 300.0 + THICKNESS / 2.0);
    }

    #[test]
    fn a_turned_ruler_turns_its_body() {
        let r = Ruler {
            angle: 90.0,
            ..flat()
        };
        // Turned a quarter, the ruler is tall: points above and below the center are on it.
        assert!(r.contains(Vec2::new(500.0, 480.0)));
        assert!(!r.contains(Vec2::new(680.0, 300.0)));
        assert!(!flat().contains(Vec2::new(500.0, 480.0)));
        assert!(flat().contains(Vec2::new(680.0, 310.0)));
    }

    #[test]
    fn a_stroke_that_starts_near_an_edge_becomes_a_straight_line_on_it() {
        let r = flat();
        let y_edge = 300.0 - THICKNESS / 2.0;
        // The pen goes down 6 units outside the top edge and wobbles along.
        let drawn: Vec<InkPoint> = (0..20)
            .map(|i| InkPoint::new(320.0 + i as f32 * 20.0, y_edge - 6.0 + (i % 3) as f32, 0.5))
            .collect();
        let snapped = r.snap_stroke(&drawn, 12.0).expect("snaps");
        assert_eq!(snapped.len(), 2);
        assert!(snapped.iter().all(|p| (p.y - y_edge).abs() < 1.0e-3));
        assert_eq!(snapped[0].x, 320.0);
        assert_eq!(snapped[1].x, 700.0);
    }

    #[test]
    fn a_stroke_far_from_the_edges_is_left_alone() {
        let r = flat();
        let drawn = vec![
            InkPoint::new(400.0, 100.0, 1.0),
            InkPoint::new(450.0, 110.0, 1.0),
        ];
        assert_eq!(r.snap_stroke(&drawn, 12.0), None);
        assert_eq!(r.snap_stroke(&[], 12.0), None);
    }

    #[test]
    fn the_line_stays_within_the_ruler() {
        let r = flat();
        let y_edge = 300.0 + THICKNESS / 2.0;
        let drawn = vec![
            InkPoint::new(310.0, y_edge + 3.0, 1.0),
            InkPoint::new(900.0, y_edge + 3.0, 1.0),
        ];
        let snapped = r.snap_stroke(&drawn, 12.0).expect("snaps");
        assert_eq!(snapped[1].x, 700.0);
    }

    #[test]
    fn a_turned_ruler_gives_a_slanted_line() {
        let r = Ruler {
            angle: 45.0,
            ..flat()
        };
        let [(a, _), _] = r.edges();
        let start = a + r.normal() * -3.0 + r.direction() * 40.0;
        let end = a + r.direction() * 200.0 + r.normal() * -5.0;
        let drawn = vec![
            InkPoint::new(start.x, start.y, 1.0),
            InkPoint::new(end.x, end.y, 1.0),
        ];
        let snapped = r.snap_stroke(&drawn, 12.0).expect("snaps");
        let d = snapped[1].pos() - snapped[0].pos();
        assert!((d.y.atan2(d.x).to_degrees() - 45.0).abs() < 0.01);
    }

    #[test]
    fn a_rotation_wraps_and_ignores_bad_numbers() {
        assert_eq!(flat().rotated_by(-10.0).angle, 350.0);
        assert_eq!(flat().rotated_by(f32::NAN).angle, 0.0);
        let wild = Ruler {
            center: Vec2::new(f32::NAN, 1.0e9),
            angle: f32::INFINITY,
            length: -4.0,
        }
        .bounded();
        assert_eq!(wild.center, Vec2::new(0.0, 1.0e6));
        assert_eq!(wild.angle, 0.0);
        assert_eq!(wild.length, CM);
    }
}
