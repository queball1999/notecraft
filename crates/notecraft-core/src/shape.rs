//! Shape types: what a drawn shape is, independent of how it is drawn or stored. The stored
//! form is an entry of the `shapes` list of the canvas block (docs/markdown.md section 3.4).
//! The geometry (outlines, hit testing, handles) is in `notecraft-canvas`.

use crate::geometry::Vec2;
use crate::ink::{InkColor, MAX_STROKE_WIDTH, MIN_STROKE_WIDTH};

/// Most shapes a page keeps.
pub const MAX_SHAPES: usize = 10_000;
/// Farthest a shape may sit from the page origin, in page units, and largest side it may have.
pub const MAX_SHAPE_COORD: f32 = 1_000_000.0;
/// Smallest side of a shape other than a line, in page units.
pub const MIN_SHAPE_SIDE: f32 = 2.0;
/// Longest shape id kept.
pub const MAX_SHAPE_ID: usize = 64;

/// The presets of the Shapes gallery, in gallery order. The ids are the `kind` values stored
/// in the canvas block and taken by `draw.shape` and `shape.insert`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    Line,
    Arrow,
    DoubleArrow,
    #[default]
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Triangle,
    RightTriangle,
    Diamond,
    Pentagon,
    Hexagon,
    Parallelogram,
    Trapezoid,
    Star,
    Cloud,
    /// Two axes with arrow heads, a Cartesian graph's frame.
    Axes,
}

impl ShapeKind {
    /// Every preset, in gallery order.
    pub const ALL: [Self; 16] = [
        Self::Line,
        Self::Arrow,
        Self::DoubleArrow,
        Self::Rectangle,
        Self::RoundedRectangle,
        Self::Ellipse,
        Self::Triangle,
        Self::RightTriangle,
        Self::Diamond,
        Self::Pentagon,
        Self::Hexagon,
        Self::Parallelogram,
        Self::Trapezoid,
        Self::Star,
        Self::Cloud,
        Self::Axes,
    ];

    /// The id stored in the file.
    pub fn id(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Arrow => "arrow",
            Self::DoubleArrow => "double_arrow",
            Self::Rectangle => "rectangle",
            Self::RoundedRectangle => "rounded_rectangle",
            Self::Ellipse => "ellipse",
            Self::Triangle => "triangle",
            Self::RightTriangle => "right_triangle",
            Self::Diamond => "diamond",
            Self::Pentagon => "pentagon",
            Self::Hexagon => "hexagon",
            Self::Parallelogram => "parallelogram",
            Self::Trapezoid => "trapezoid",
            Self::Star => "star",
            Self::Cloud => "cloud",
            Self::Axes => "axes",
        }
    }

    /// The preset with this id (any case). An unknown id gives `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        Self::ALL
            .into_iter()
            .find(|kind| kind.id().eq_ignore_ascii_case(text))
    }

    /// The name shown in the UI.
    pub fn name(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Arrow => "Arrow",
            Self::DoubleArrow => "Double Arrow",
            Self::Rectangle => "Rectangle",
            Self::RoundedRectangle => "Rounded Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Triangle => "Triangle",
            Self::RightTriangle => "Right Triangle",
            Self::Diamond => "Diamond",
            Self::Pentagon => "Pentagon",
            Self::Hexagon => "Hexagon",
            Self::Parallelogram => "Parallelogram",
            Self::Trapezoid => "Trapezoid",
            Self::Star => "Star",
            Self::Cloud => "Cloud",
            Self::Axes => "Axes",
        }
    }

    /// A line, arrow, or double arrow: it runs from the corner (`x`, `y`) to the opposite
    /// corner, so its `w` and `h` may be negative, and it has no fill.
    pub fn is_line(self) -> bool {
        matches!(self, Self::Line | Self::Arrow | Self::DoubleArrow)
    }

    /// Whether the outline encloses an area a fill can color.
    pub fn is_closed(self) -> bool {
        !self.is_line() && self != Self::Axes
    }
}

/// One shape on a page. The box is `x`, `y` (top left, before rotation), `w`, `h`; the shape is
/// turned `rot` degrees clockwise about the center of that box. A line runs from (`x`, `y`) to
/// (`x + w`, `y + h`). `width` is the outline width in page units.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub id: String,
    pub kind: ShapeKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Degrees clockwise, at least 0 and under 360.
    pub rot: f32,
    pub stroke: InkColor,
    pub width: f32,
    /// The fill, or `None` for an outline only. Lines and axes never fill.
    pub fill: Option<InkColor>,
}

impl Shape {
    /// A shape of `kind` with the box from corner `a` to corner `b` (either order, except for a
    /// line, which keeps the direction), no rotation, and no fill.
    pub fn from_corners(
        id: impl Into<String>,
        kind: ShapeKind,
        a: Vec2,
        b: Vec2,
        stroke: InkColor,
        width: f32,
    ) -> Self {
        let (x, y, w, h) = if kind.is_line() {
            (a.x, a.y, b.x - a.x, b.y - a.y)
        } else {
            (
                a.x.min(b.x),
                a.y.min(b.y),
                (b.x - a.x).abs(),
                (b.y - a.y).abs(),
            )
        };
        Self {
            id: id.into(),
            kind,
            x,
            y,
            w,
            h,
            rot: 0.0,
            stroke,
            width,
            fill: None,
        }
        .bounded()
    }

    /// This shape forced into range: numbers finite and within the page bounds, the sides at
    /// least [`MIN_SHAPE_SIDE`] (a line may be any length, even zero), the rotation in 0 to 360,
    /// the width in the stroke range, no fill on a line or the axes, and a closed shape's
    /// sides positive. Use it on anything read from a file or a command.
    pub fn bounded(mut self) -> Self {
        let finite = |v: f32| {
            if v.is_finite() {
                v.clamp(-MAX_SHAPE_COORD, MAX_SHAPE_COORD)
            } else {
                0.0
            }
        };
        self.x = finite(self.x);
        self.y = finite(self.y);
        self.w = finite(self.w);
        self.h = finite(self.h);
        if self.kind.is_line() {
            // Signed sides; a line with no length stays a dot-sized line.
        } else {
            if self.w < 0.0 {
                self.x += self.w;
                self.w = -self.w;
            }
            if self.h < 0.0 {
                self.y += self.h;
                self.h = -self.h;
            }
            self.w = self.w.max(MIN_SHAPE_SIDE);
            self.h = self.h.max(MIN_SHAPE_SIDE);
        }
        self.rot = if self.rot.is_finite() {
            self.rot.rem_euclid(360.0)
        } else {
            0.0
        };
        self.width = if self.width.is_finite() {
            self.width.clamp(MIN_STROKE_WIDTH, MAX_STROKE_WIDTH)
        } else {
            1.0
        };
        if !self.kind.is_closed() {
            self.fill = None;
        }
        self.id = self.id.chars().take(MAX_SHAPE_ID).collect();
        self
    }

    /// The center of the box, which the rotation turns about.
    pub fn center(&self) -> Vec2 {
        Vec2::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The shape turned by `degrees` more, clockwise.
    pub fn rotated_by(&self, degrees: f32) -> Self {
        let mut shape = self.clone();
        if degrees.is_finite() {
            shape.rot = (shape.rot + degrees).rem_euclid(360.0);
        }
        shape
    }

    /// The shape moved by (`dx`, `dy`).
    pub fn moved_by(&self, dx: f32, dy: f32) -> Self {
        let mut shape = self.clone();
        if dx.is_finite() && dy.is_finite() {
            shape.x += dx;
            shape.y += dy;
        }
        shape.bounded()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Shape {
        Shape::from_corners(
            "sh1",
            ShapeKind::Rectangle,
            Vec2::new(10.0, 20.0),
            Vec2::new(110.0, 70.0),
            InkColor::BLACK,
            2.0,
        )
    }

    #[test]
    fn there_are_sixteen_presets_with_unique_ids() {
        assert_eq!(ShapeKind::ALL.len(), 16);
        for kind in ShapeKind::ALL {
            assert_eq!(ShapeKind::parse(kind.id()), Some(kind));
            assert_eq!(
                ShapeKind::ALL
                    .iter()
                    .filter(|k| k.id() == kind.id())
                    .count(),
                1
            );
        }
        assert_eq!(ShapeKind::parse(" ELLIPSE "), Some(ShapeKind::Ellipse));
        assert_eq!(ShapeKind::parse("hexagram"), None);
    }

    #[test]
    fn corners_in_any_order_make_the_same_box() {
        let a = Shape::from_corners(
            "a",
            ShapeKind::Ellipse,
            Vec2::new(110.0, 70.0),
            Vec2::new(10.0, 20.0),
            InkColor::BLACK,
            2.0,
        );
        assert_eq!((a.x, a.y, a.w, a.h), (10.0, 20.0, 100.0, 50.0));
        assert_eq!(a.center(), Vec2::new(60.0, 45.0));
    }

    #[test]
    fn a_line_keeps_its_direction() {
        let line = Shape::from_corners(
            "l",
            ShapeKind::Line,
            Vec2::new(100.0, 100.0),
            Vec2::new(40.0, 130.0),
            InkColor::BLACK,
            2.0,
        );
        assert_eq!(
            (line.x, line.y, line.w, line.h),
            (100.0, 100.0, -60.0, 30.0)
        );
    }

    #[test]
    fn bounding_puts_everything_in_range() {
        let wild = Shape {
            id: "x".repeat(200),
            kind: ShapeKind::Star,
            x: f32::NAN,
            y: 5.0e9,
            w: -30.0,
            h: f32::INFINITY,
            rot: -90.0,
            stroke: InkColor::BLACK,
            width: f32::NAN,
            fill: Some(InkColor::BLACK),
        }
        .bounded();
        assert_eq!(wild.id.len(), MAX_SHAPE_ID);
        assert_eq!(wild.x, -30.0);
        assert_eq!(wild.y, MAX_SHAPE_COORD);
        assert_eq!(wild.w, 30.0);
        assert_eq!(wild.h, MIN_SHAPE_SIDE);
        assert_eq!(wild.rot, 270.0);
        assert_eq!(wild.width, 1.0);
        let line = Shape {
            kind: ShapeKind::Arrow,
            ..wild
        }
        .bounded();
        assert_eq!(line.fill, None);
    }

    #[test]
    fn rotating_and_moving_wrap_and_ignore_bad_numbers() {
        let s = rect().rotated_by(400.0);
        assert_eq!(s.rot, 40.0);
        assert_eq!(rect().rotated_by(f32::NAN).rot, 0.0);
        let m = rect().moved_by(5.0, -5.0);
        assert_eq!((m.x, m.y), (15.0, 15.0));
        assert_eq!(rect().moved_by(f32::NAN, 1.0), rect());
    }
}
