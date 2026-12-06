//! Shapes of OneNote's Shapes gallery and of ink OneNote turned into a shape (observed,
//! docs/onenote-import.md section 13.5).
//!
//! A shape is an ink container with a kind byte (0x1D4F: 11 for a line or arrow, 12 for a closed
//! shape or the graph axes), a float array of geometry, and the stroke list of its drawn outline.
//! The array is in half inches from the page origin:
//!
//! - kind 11 (0x1DAC): four floats, the start `x0, y0` and the end `x1, y1` of the line. The
//!   container property 0x3630 is 0 for a line and 1 for an arrow; an arrow has a second stroke,
//!   the head, a three point chevron whose middle point is the end of the line.
//! - kind 12 (0x1DAA): six floats `a, b, c, d, e, f` and then pairs of numbers. For a gallery
//!   shape `b` and `c` are zero, `a` and `d` are the width and the height, and `e`, `f` the top
//!   left corner of the box. The pairs are points of the unit square (the box in 0 to 1) that
//!   say which shape it is: eight points starting at the corner (0, 0) are a rectangle, four
//!   starting at (0.5, 0) an oval, six an isosceles triangle, eight starting at (0.5, 0) then
//!   (0.75, 0.25) a diamond, and none the graph axes (an open three point stroke). For ink that
//!   OneNote converted to a shape the matrix is the identity and the four pairs are the corners
//!   of the rectangle in hundredths of a millimeter.
//!
//! The outline strokes use hundredths of a millimeter, like all ink. Color, line weight, and fill
//! were not found in the samples (every shape was drawn with the default pen and has no fill);
//! the pen of the outline stroke carries color and weight, as for ink. Rotation was not sampled.

use super::ink::{Sample, UNITS_PER_HALF_INCH};

/// What a shape is (observed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InkShapeKind {
    Line,
    Arrow,
    Rectangle,
    Oval,
    Triangle,
    Diamond,
    /// The graph shape: a vertical and a horizontal axis.
    Axes,
}

/// A shape: its kind and box in hundredths of a millimeter from the page origin. For a line or
/// an arrow the box is the vector from the start (`x`, `y`) to the end (`x + w`, `y + h`), so
/// `w` and `h` may be negative; for the others it is the box, top left corner first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InkShape {
    pub kind: InkShapeKind,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The container kind byte of a line or arrow (0x1D4F).
pub const KIND_LINE: u8 = 11;
/// The container kind byte of a closed shape or the axes (0x1D4F).
pub const KIND_CLOSED: u8 = 12;
/// Farthest a coordinate may be, in hundredths of a millimeter (about 10 km), so every sum stays
/// in range.
const LIMIT: f32 = 1.0e8;
/// The head of an arrow, observed: a chevron 3.15 mm behind the tip and 1.58 mm to each side.
const HEAD_BACK: f64 = 315.0;
const HEAD_SIDE: f64 = 158.0;
/// Segments of an oval outline (observed: 51 points).
const OVAL_STEPS: usize = 50;

fn floats(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4)
        .filter_map(|c| Some(f32::from_le_bytes(c.try_into().ok()?)))
        .collect()
}

fn units(half_inches: f32) -> Option<i32> {
    let v = half_inches * UNITS_PER_HALF_INCH;
    (v.is_finite() && v.abs() <= LIMIT).then(|| v.round() as i32)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0e-3
}

/// The unit-square points that say which closed shape a matrix belongs to.
fn unit_points(kind: InkShapeKind) -> &'static [(f32, f32)] {
    match kind {
        InkShapeKind::Rectangle => &[
            (0.0, 0.0),
            (0.5, 0.0),
            (1.0, 0.0),
            (1.0, 0.5),
            (1.0, 1.0),
            (0.5, 1.0),
            (0.0, 1.0),
            (0.0, 0.5),
        ],
        InkShapeKind::Oval => &[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)],
        InkShapeKind::Triangle => &[
            (0.5, 0.0),
            (0.75, 0.5),
            (1.0, 1.0),
            (0.5, 1.0),
            (0.0, 1.0),
            (0.25, 0.5),
        ],
        InkShapeKind::Diamond => &[
            (0.5, 0.0),
            (0.75, 0.25),
            (1.0, 0.5),
            (0.75, 0.75),
            (0.5, 1.0),
            (0.25, 0.75),
            (0.0, 0.5),
            (0.25, 0.25),
        ],
        _ => &[],
    }
}

/// The shape of an ink container: `kind` is property 0x1D4F, `geometry` the float array (0x1DAC
/// for kind 11, 0x1DAA for kind 12), and `arrow` property 0x3630. `None` when the kind is not
/// one of the observed ones, the array is short, or the numbers are not usable (a rotated or
/// flipped matrix, an unknown point set); the container is then plain ink.
pub fn decode(kind: u8, geometry: &[u8], arrow: Option<u32>) -> Option<InkShape> {
    let f = floats(geometry);
    match kind {
        KIND_LINE => {
            let [x0, y0, x1, y1] = f.get(..4)?.try_into().ok()?;
            let (x, y) = (units(x0)?, units(y0)?);
            Some(InkShape {
                kind: if arrow.unwrap_or(0) > 0 {
                    InkShapeKind::Arrow
                } else {
                    InkShapeKind::Line
                },
                x,
                y,
                w: units(x1)?.checked_sub(x)?,
                h: units(y1)?.checked_sub(y)?,
            })
        }
        KIND_CLOSED => {
            let [a, b, c, d, e, g] = f.get(..6)?.try_into().ok()?;
            if !near(b, 0.0) || !near(c, 0.0) {
                return None;
            }
            let pairs: Vec<(f32, f32)> = f
                .get(6..)?
                .chunks_exact(2)
                .filter_map(|p| Some((*p.first()?, *p.get(1)?)))
                .collect();
            if near(a, 1.0) && near(d, 1.0) && near(e, 0.0) && near(g, 0.0) {
                return corners(&pairs);
            }
            if a <= 0.0 || d <= 0.0 {
                return None;
            }
            let kind = if pairs.is_empty() {
                InkShapeKind::Axes
            } else {
                [
                    InkShapeKind::Rectangle,
                    InkShapeKind::Oval,
                    InkShapeKind::Triangle,
                    InkShapeKind::Diamond,
                ]
                .into_iter()
                .find(|k| {
                    let want = unit_points(*k);
                    want.len() == pairs.len()
                        && want
                            .iter()
                            .zip(&pairs)
                            .all(|(w, p)| near(w.0, p.0) && near(w.1, p.1))
                })?
            };
            Some(InkShape {
                kind,
                x: units(e)?,
                y: units(g)?,
                w: units(a)?,
                h: units(d)?,
            })
        }
        _ => None,
    }
}

/// Ink OneNote converted to a shape: four corners of an axis aligned rectangle, in hundredths
/// of a millimeter.
fn corners(pairs: &[(f32, f32)]) -> Option<InkShape> {
    if pairs.len() != 4 || pairs.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
        return None;
    }
    let min = |f: fn(&(f32, f32)) -> f32| pairs.iter().map(f).fold(f32::INFINITY, f32::min);
    let max = |f: fn(&(f32, f32)) -> f32| pairs.iter().map(f).fold(f32::NEG_INFINITY, f32::max);
    let (x0, x1) = (min(|p| p.0), max(|p| p.0));
    let (y0, y1) = (min(|p| p.1), max(|p| p.1));
    // Every corner must sit on the box.
    let on_box = pairs
        .iter()
        .all(|p| (near(p.0, x0) || near(p.0, x1)) && (near(p.1, y0) || near(p.1, y1)));
    if !on_box || x1 - x0 < 1.0 || y1 - y0 < 1.0 || x0.abs() > LIMIT || x1.abs() > LIMIT {
        return None;
    }
    if y0.abs() > LIMIT || y1.abs() > LIMIT {
        return None;
    }
    Some(InkShape {
        kind: InkShapeKind::Rectangle,
        x: x0.round() as i32,
        y: y0.round() as i32,
        w: (x1 - x0).round() as i32,
        h: (y1 - y0).round() as i32,
    })
}

/// The container kind byte (0x1D4F) of a shape.
pub fn kind_byte(kind: InkShapeKind) -> u8 {
    match kind {
        InkShapeKind::Line | InkShapeKind::Arrow => KIND_LINE,
        _ => KIND_CLOSED,
    }
}

/// The value of container property 0x1D4E that the samples show for each kind (observed: 3 for
/// the line, the arrow, and the rectangle, 2 for the oval, triangle, and diamond, 4 for the
/// graph). It does not follow the kind byte and its meaning is not known.
pub fn variant(kind: InkShapeKind) -> u32 {
    match kind {
        InkShapeKind::Line | InkShapeKind::Arrow | InkShapeKind::Rectangle => 3,
        InkShapeKind::Oval | InkShapeKind::Triangle | InkShapeKind::Diamond => 2,
        InkShapeKind::Axes => 4,
    }
}

/// The value of container property 0x3630 of a line or arrow: 1 when there is an arrow head.
pub fn arrow_flag(kind: InkShapeKind) -> u32 {
    u32::from(kind == InkShapeKind::Arrow)
}

fn put(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// The geometry array of a shape (property 0x1DAC for a line or arrow, 0x1DAA otherwise).
pub fn encode(shape: &InkShape) -> Vec<u8> {
    let half = |v: i32| v as f32 / UNITS_PER_HALF_INCH;
    let mut out = Vec::new();
    match shape.kind {
        InkShapeKind::Line | InkShapeKind::Arrow => {
            put(&mut out, half(shape.x));
            put(&mut out, half(shape.y));
            put(&mut out, half(shape.x.saturating_add(shape.w)));
            put(&mut out, half(shape.y.saturating_add(shape.h)));
        }
        kind => {
            put(&mut out, half(shape.w));
            put(&mut out, 0.0);
            put(&mut out, 0.0);
            put(&mut out, half(shape.h));
            put(&mut out, half(shape.x));
            put(&mut out, half(shape.y));
            for (u, v) in unit_points(kind) {
                put(&mut out, *u);
                put(&mut out, *v);
            }
        }
    }
    out
}

fn pt(x: i64, y: i64) -> Sample {
    let c = |v: i64| v.clamp(-i64::from(i32::MAX), i64::from(i32::MAX)) as i32;
    Sample {
        x: c(x),
        y: c(y),
        pressure: None,
    }
}

/// The strokes of the drawn outline, as OneNote draws them (observed): a line is two points;
/// an arrow adds the head as a second stroke; a rectangle is closed, clockwise from the top
/// left; a triangle goes from the apex to the bottom right and bottom left and back; a diamond
/// from the top, clockwise; an oval is 51 points from the rightmost point, clockwise; the axes
/// are the open stroke top left, bottom left, bottom right.
pub fn outline(shape: &InkShape) -> Vec<Vec<Sample>> {
    let (x0, y0) = (i64::from(shape.x), i64::from(shape.y));
    let (w, h) = (i64::from(shape.w), i64::from(shape.h));
    let (x1, y1) = (x0 + w, y0 + h);
    let (cx, cy) = (x0 + w / 2, y0 + h / 2);
    match shape.kind {
        InkShapeKind::Line => vec![vec![pt(x0, y0), pt(x1, y1)]],
        InkShapeKind::Arrow => {
            let mut strokes = vec![vec![pt(x0, y0), pt(x1, y1)]];
            let len = ((w * w + h * h) as f64).sqrt();
            if len > 0.0 {
                let (dx, dy) = (w as f64 / len, h as f64 / len);
                let (nx, ny) = (-dy, dx);
                let (bx, by) = (x1 as f64 - dx * HEAD_BACK, y1 as f64 - dy * HEAD_BACK);
                let wing = |s: f64| {
                    pt(
                        (bx + nx * HEAD_SIDE * s).round() as i64,
                        (by + ny * HEAD_SIDE * s).round() as i64,
                    )
                };
                strokes.push(vec![wing(-1.0), pt(x1, y1), wing(1.0)]);
            }
            strokes
        }
        InkShapeKind::Rectangle => vec![vec![
            pt(x0, y0),
            pt(x1, y0),
            pt(x1, y1),
            pt(x0, y1),
            pt(x0, y0),
        ]],
        InkShapeKind::Triangle => vec![vec![pt(cx, y0), pt(x1, y1), pt(x0, y1), pt(cx, y0)]],
        InkShapeKind::Diamond => vec![vec![
            pt(cx, y0),
            pt(x1, cy),
            pt(cx, y1),
            pt(x0, cy),
            pt(cx, y0),
        ]],
        InkShapeKind::Oval => {
            let (rx, ry) = (w as f64 / 2.0, h as f64 / 2.0);
            let (mx, my) = (x0 as f64 + rx, y0 as f64 + ry);
            let points = (0..=OVAL_STEPS)
                .map(|k| {
                    let t = std::f64::consts::TAU * k as f64 / OVAL_STEPS as f64;
                    pt(
                        (mx + rx * t.cos()).round() as i64,
                        (my + ry * t.sin()).round() as i64,
                    )
                })
                .collect();
            vec![points]
        }
        InkShapeKind::Axes => vec![vec![pt(x0, y0), pt(x0, y1), pt(x1, y1)]],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_round_trips_through_its_array() {
        for kind in [
            InkShapeKind::Line,
            InkShapeKind::Arrow,
            InkShapeKind::Rectangle,
            InkShapeKind::Oval,
            InkShapeKind::Triangle,
            InkShapeKind::Diamond,
            InkShapeKind::Axes,
        ] {
            let shape = InkShape {
                kind,
                x: 1270,
                y: 3683,
                w: 8255,
                h: 3810,
            };
            let bytes = encode(&shape);
            let back = decode(kind_byte(kind), &bytes, Some(arrow_flag(kind))).unwrap();
            // Floats keep 24 bits, so a unit may be off by one.
            assert_eq!(back.kind, kind);
            for (a, b) in [
                (back.x, 1270),
                (back.y, 3683),
                (back.w, 8255),
                (back.h, 3810),
            ] {
                assert!((a - b).abs() <= 1, "{kind:?}: {a} vs {b}");
            }
        }
    }

    #[test]
    fn a_rotated_matrix_or_unknown_points_are_not_a_shape() {
        let mut b = Vec::new();
        for v in [2.0f32, 0.5, 0.0, 2.0, 1.0, 1.0] {
            put(&mut b, v);
        }
        assert!(decode(KIND_CLOSED, &b, None).is_none());
        let mut b = Vec::new();
        for v in [2.0f32, 0.0, 0.0, 2.0, 1.0, 1.0, 0.1, 0.2] {
            put(&mut b, v);
        }
        assert!(decode(KIND_CLOSED, &b, None).is_none());
        assert!(decode(7, &[0; 40], None).is_none());
        assert!(decode(KIND_LINE, &[0; 8], None).is_none());
    }

    #[test]
    fn converted_ink_is_a_rectangle_from_its_corners() {
        let mut b = Vec::new();
        for v in [
            1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 3151.0, 8560.0, 3151.0, 12571.0, 9600.0, 12571.0,
            9600.0, 8560.0,
        ] {
            put(&mut b, v);
        }
        let s = decode(KIND_CLOSED, &b, None).unwrap();
        assert_eq!(s.kind, InkShapeKind::Rectangle);
        assert_eq!((s.x, s.y, s.w, s.h), (3151, 8560, 6449, 4011));
    }

    #[test]
    fn outlines_have_the_observed_point_counts() {
        let at = |kind| {
            outline(&InkShape {
                kind,
                x: 0,
                y: 0,
                w: 6350,
                h: 3810,
            })
        };
        assert_eq!(at(InkShapeKind::Line)[0].len(), 2);
        let arrow = at(InkShapeKind::Arrow);
        assert_eq!((arrow.len(), arrow[1].len()), (2, 3));
        // The head's middle point is the end of the line.
        assert_eq!((arrow[1][1].x, arrow[1][1].y), (6350, 3810));
        assert_eq!(at(InkShapeKind::Rectangle)[0].len(), 5);
        assert_eq!(at(InkShapeKind::Triangle)[0].len(), 4);
        assert_eq!(at(InkShapeKind::Diamond)[0].len(), 5);
        assert_eq!(at(InkShapeKind::Oval)[0].len(), 51);
        assert_eq!(at(InkShapeKind::Axes)[0].len(), 3);
    }
}
