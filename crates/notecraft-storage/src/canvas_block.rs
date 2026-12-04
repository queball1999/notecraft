//! The `notecraft-canvas` block of a `.notecraft` page (docs/markdown.md sections 3.4 and 9).
//!
//! The block is the last fenced code block with the info string `notecraft-canvas`. This module
//! finds it, reads its ink strokes, container positions, placed pictures and files, and shapes,
//! and writes them back with a minimal diff: only the values of the `"ink"`, `"containers"`,
//! `"images"`, `"files"`, `"shapes"`, and `"z"` keys change (and only when they changed), so every
//! other key (keys this version does not know) and all spacing stay byte for byte. A
//! block is created only when there is something to store.
//!
//! Reading is lenient and bounded. Unknown fields are skipped, a stroke or point that is not
//! usable is dropped, bad numbers fall back (pressure to 1, width to 1, color to the default
//! pen color), coordinates are clamped to +-1,000,000, a stroke over 20,000 points is simplified,
//! and a page keeps at most 100,000 strokes. Anything worse gives a [`CanvasProblem`], never a
//! panic. The block is never rewritten when it is not understood, so nothing is lost.

use notecraft_i18n::{t as tr, t_args as tr_args};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::Range;

use notecraft_core::ink::{MAX_STROKE_POINTS, MAX_STROKE_WIDTH, MIN_STROKE_WIDTH};
use notecraft_core::shape::{MAX_SHAPES, MAX_SHAPE_COORD, MAX_SHAPE_ID};
use notecraft_core::{simplify, InkColor, InkPoint, InkTexture, InkTool, Shape, ShapeKind, Stroke};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

/// The info string of the canvas block.
pub const CANVAS_INFO: &str = "notecraft-canvas";
/// The `format` number this version reads and writes.
pub const FORMAT_VERSION: i64 = 1;
/// Largest canvas block read (48 MiB).
pub const MAX_CANVAS_BYTES: usize = 48 * 1024 * 1024;
/// Most strokes a page keeps (100,000).
pub const MAX_STROKES: usize = 100_000;
/// Coordinates read from a file are clamped to this distance from the origin.
pub const MAX_COORD: f32 = 1_000_000.0;
/// Longest stroke id kept.
const MAX_ID_CHARS: usize = 64;
/// Most container positions a page keeps (matches the marker reader's cap).
pub const MAX_CONTAINERS: usize = 10_000;
/// Longest container id kept.
const MAX_CONTAINER_ID: usize = 64;
/// Most placed pictures, and most placed files, a page keeps.
pub const MAX_OBJECTS: usize = 10_000;
/// Longest object id kept.
const MAX_OBJECT_ID: usize = 64;
/// Longest object link kept, in characters.
pub const MAX_OBJECT_SRC: usize = 2048;
/// Largest `nth` kept.
const MAX_OBJECT_NTH: usize = 100_000;
/// Most ids the `z` list keeps (strokes, shapes, placed pictures, files, and containers).
pub const MAX_Z: usize = 200_000;
/// Longest id kept in the `z` list.
const MAX_Z_ID: usize = 64;
/// Ids written on one line of a long `z` list.
const Z_PER_LINE: usize = 12;

/// A container's place on the page as the canvas block stores it (docs/markdown.md section
/// 3.4). Plain numbers in page units: the model types sit above this crate.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasContainer {
    pub id: String,
    pub x: f32,
    pub y: f32,
    /// Width; `None` when the file gave none (the default width applies).
    pub w: Option<f32>,
}

/// A picture or file attachment placed on the page as the canvas block stores it
/// (docs/markdown.md section 3.4). Plain numbers in page units, like [`CanvasContainer`].
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasObject {
    pub id: String,
    /// A file attachment (the `files` list) rather than a picture (the `images` list).
    pub file: bool,
    /// The link as written in the page text.
    pub src: String,
    /// Which occurrence of `src` in the page text, counting from 0.
    pub nth: usize,
    pub x: f32,
    pub y: f32,
}

/// Where the canvas block sits in a page's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasBlock {
    /// From the opening fence to the end of the closing fence (before its line ending). An
    /// unclosed block runs to the end of the text.
    pub block: Range<usize>,
    /// The JSON between the fences.
    pub json: Range<usize>,
    /// The closing fence was present.
    pub closed: bool,
}

/// Why a canvas block was not (fully) used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasProblem {
    /// The block is not valid JSON (or not an object), for example a truncated file.
    Unparseable,
    /// The block is over 48 MiB.
    TooLarge,
    /// The block's `format` is newer than this version understands.
    NewerFormat(i64),
    /// The page holds more strokes than the limit; the first 100,000 were read. The number is
    /// how many strokes the file holds.
    TooManyStrokes(usize),
}

impl CanvasProblem {
    /// A plain-text line for the user.
    pub fn message(self) -> String {
        match self {
            Self::Unparseable => tr("notice-canvas-unparseable"),
            Self::TooLarge => tr("notice-canvas-too-large"),
            Self::NewerFormat(n) => tr_args("notice-canvas-newer-format", &[("format", n.into())]),
            Self::TooManyStrokes(n) => tr_args(
                "notice-canvas-too-many-strokes",
                &[("count", n.into()), ("max", MAX_STROKES.into())],
            ),
        }
    }

    /// The page must not be saved over.
    pub fn blocks_saving(self) -> bool {
        true
    }
}

/// What reading a page's canvas block gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasRead {
    pub block: Option<CanvasBlock>,
    /// The strokes read, in paint order, each forced into range.
    pub strokes: Vec<Stroke>,
    /// The container positions read, in file order. An entry without a usable `x` and `y` is
    /// left out (that container stays in the flow layout); a later entry with the same id wins.
    pub containers: Vec<CanvasContainer>,
    /// The placed pictures, then the placed files, in file order. An entry without a `src` or a
    /// usable `x` and `y` is left out; ids are made unique.
    pub objects: Vec<CanvasObject>,
    /// The shapes read, in paint order, each forced into range. An entry without a known
    /// `kind` or a usable box is left out; ids are made unique.
    pub shapes: Vec<Shape>,
    /// The `z` list: ids of strokes, shapes, placed pictures and files, and containers, back
    /// to front. Entries that are not text are dropped, ids are cut to 64 characters, and at
    /// most [`MAX_Z`] are kept. It is not checked against the objects (a reader that knows the
    /// objects does that).
    pub z: Vec<String>,
    pub problem: Option<CanvasProblem>,
    /// Strokes dropped because they had no usable points.
    pub skipped: usize,
    /// Strokes simplified because they had too many points.
    pub simplified: usize,
}

/// Why [`write_ink`] refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteInkError {
    /// The existing block is not understood; it is left alone.
    Blocked(CanvasProblem),
}

impl fmt::Display for WriteInkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(problem) => f.write_str(&problem.message()),
        }
    }
}

impl std::error::Error for WriteInkError {}

/// The fence a line opens or closes: its character and length.
fn fence_of(line: &str) -> Option<(u8, usize)> {
    let indent = line.bytes().take_while(|b| *b == b' ').count();
    if indent > 3 {
        return None;
    }
    let rest = line.get(indent..)?;
    let ch = *rest.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let run = rest.bytes().take_while(|b| *b == ch).count();
    if run < 3 || (ch == b'`' && rest.get(run..)?.contains('`')) {
        return None;
    }
    Some((ch, run))
}

fn closes(open: (u8, usize), line: &str) -> bool {
    match fence_of(line) {
        Some((ch, len)) => ch == open.0 && len >= open.1 && line.trim().bytes().all(|b| b == ch),
        None => false,
    }
}

/// Find the canvas block: the last top-level fenced block whose info string is
/// `notecraft-canvas`. Fences nested in another code block do not count.
pub fn find_canvas_block(text: &str) -> Option<CanvasBlock> {
    struct Open {
        fence: (u8, usize),
        start: usize,
        json_start: usize,
        canvas: bool,
    }
    let mut found = None;
    let mut open: Option<Open> = None;
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches(['\n', '\r']);
        match &open {
            Some(o) => {
                if closes(o.fence, line) {
                    if o.canvas {
                        found = Some(CanvasBlock {
                            block: o.start..start + line.len(),
                            json: o.json_start..start,
                            closed: true,
                        });
                    }
                    open = None;
                }
            }
            None => {
                if let Some(fence) = fence_of(line) {
                    let info = line
                        .trim_start_matches(' ')
                        .trim_start_matches(fence.0 as char)
                        .trim();
                    open = Some(Open {
                        fence,
                        start,
                        json_start: offset,
                        canvas: info.split_whitespace().next() == Some(CANVAS_INFO),
                    });
                }
            }
        }
    }
    if let Some(o) = open {
        if o.canvas {
            found = Some(CanvasBlock {
                block: o.start..text.len(),
                json: o.json_start.min(text.len())..text.len(),
                closed: false,
            });
        }
    }
    found
}

// ---------------------------------------------------------------------------------------
// Lenient streaming deserialization (no intermediate JSON tree, so memory stays near the
// size of the strokes themselves).

/// Implement the `visit_*` methods that make a visitor accept any scalar as `$value`.
macro_rules! accept_scalars {
    ($value:expr) => {
        fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok($value)
        }
    };
}

/// Skip the rest of a sequence.
fn drain_seq<'de, A: SeqAccess<'de>>(mut seq: A) -> Result<(), A::Error> {
    while seq.next_element::<IgnoredAny>()?.is_some() {}
    Ok(())
}

/// Skip the rest of a map.
fn drain_map<'de, A: MapAccess<'de>>(mut map: A) -> Result<(), A::Error> {
    while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
    Ok(())
}

/// Any JSON value reduced to what the reader can use.
enum Scalar {
    Str(String),
    Num(f64),
    Other,
}

impl Scalar {
    fn num(&self) -> Option<f64> {
        match self {
            Self::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
}

struct ScalarVisitor;

impl<'de> Visitor<'de> for ScalarVisitor {
    type Value = Scalar;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any value")
    }
    fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Scalar, E> {
        Ok(Scalar::Other)
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<Scalar, E> {
        Ok(Scalar::Other)
    }
    fn visit_none<E: serde::de::Error>(self) -> Result<Scalar, E> {
        Ok(Scalar::Other)
    }
    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Scalar, E> {
        Ok(Scalar::Str(v.chars().take(MAX_OBJECT_SRC).collect()))
    }
    fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Scalar, E> {
        Ok(Scalar::Num(v as f64))
    }
    fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Scalar, E> {
        Ok(Scalar::Num(v as f64))
    }
    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Scalar, E> {
        Ok(Scalar::Num(v))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Scalar, A::Error> {
        drain_seq(seq).map(|()| Scalar::Other)
    }
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Scalar, A::Error> {
        drain_map(map).map(|()| Scalar::Other)
    }
}

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ScalarVisitor)
    }
}

/// One point: `[x, y, pressure]`; `None` when x or y is not a number.
struct RawPoint(Option<InkPoint>);

struct PointVisitor;

impl<'de> Visitor<'de> for PointVisitor {
    type Value = RawPoint;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a point")
    }
    accept_scalars!(RawPoint(None));
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<RawPoint, A::Error> {
        drain_map(map).map(|()| RawPoint(None))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<RawPoint, A::Error> {
        let mut v: [Option<f64>; 3] = [None; 3];
        let mut i = 0usize;
        while let Some(s) = seq.next_element::<Scalar>()? {
            if let Some(slot) = v.get_mut(i) {
                *slot = s.num();
            }
            i += 1;
        }
        let coord = |n: f64| (n as f32).clamp(-MAX_COORD, MAX_COORD);
        let [x, y, p] = v;
        Ok(RawPoint(match (x, y) {
            (Some(x), Some(y)) => Some(InkPoint::new(
                coord(x),
                coord(y),
                p.map_or(1.0, |p| (p as f32).clamp(0.0, 1.0)),
            )),
            _ => None,
        }))
    }
}

impl<'de> Deserialize<'de> for RawPoint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(PointVisitor)
    }
}

/// A list of points; anything that is not a list is empty.
#[derive(Default)]
struct Points(Vec<InkPoint>);

struct PointsVisitor;

impl<'de> Visitor<'de> for PointsVisitor {
    type Value = Points;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of points")
    }
    accept_scalars!(Points::default());
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Points, A::Error> {
        drain_map(map).map(|()| Points::default())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Points, A::Error> {
        let mut points = Vec::new();
        while let Some(RawPoint(p)) = seq.next_element::<RawPoint>()? {
            points.extend(p);
        }
        Ok(Points(points))
    }
}

impl<'de> Deserialize<'de> for Points {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(PointsVisitor)
    }
}

#[derive(Default)]
struct RawStroke {
    id: Option<Scalar>,
    tool: Option<Scalar>,
    color: Option<Scalar>,
    texture: Option<Scalar>,
    width: Option<Scalar>,
    points: Points,
}

struct StrokeVisitor;

impl<'de> Visitor<'de> for StrokeVisitor {
    type Value = RawStroke;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a stroke")
    }
    accept_scalars!(RawStroke::default());
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<RawStroke, A::Error> {
        drain_seq(seq).map(|()| RawStroke::default())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawStroke, A::Error> {
        let mut s = RawStroke::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "id" => s.id = Some(map.next_value()?),
                "tool" => s.tool = Some(map.next_value()?),
                "color" => s.color = Some(map.next_value()?),
                "texture" => s.texture = Some(map.next_value()?),
                "width" => s.width = Some(map.next_value()?),
                "points" => s.points = map.next_value()?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(s)
    }
}

impl<'de> Deserialize<'de> for RawStroke {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrokeVisitor)
    }
}

/// The strokes list: the first [`MAX_STROKES`] elements are kept, the rest only counted.
#[derive(Default)]
struct StrokeList {
    strokes: Vec<RawStroke>,
    total: usize,
}

struct StrokeListVisitor;

impl<'de> Visitor<'de> for StrokeListVisitor {
    type Value = StrokeList;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of strokes")
    }
    accept_scalars!(StrokeList::default());
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<StrokeList, A::Error> {
        drain_map(map).map(|()| StrokeList::default())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<StrokeList, A::Error> {
        let mut list = StrokeList::default();
        loop {
            if list.strokes.len() >= MAX_STROKES {
                if seq.next_element::<IgnoredAny>()?.is_none() {
                    break;
                }
            } else {
                match seq.next_element::<RawStroke>()? {
                    Some(s) => list.strokes.push(s),
                    None => break,
                }
            }
            list.total += 1;
        }
        Ok(list)
    }
}

impl<'de> Deserialize<'de> for StrokeList {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrokeListVisitor)
    }
}

/// One entry of the `containers` object: `{ "x": .., "y": .., "w": .. }`.
#[derive(Default)]
struct RawContainer {
    x: Option<Scalar>,
    y: Option<Scalar>,
    w: Option<Scalar>,
}

struct ContainerVisitor;

impl<'de> Visitor<'de> for ContainerVisitor {
    type Value = RawContainer;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a container")
    }
    accept_scalars!(RawContainer::default());
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<RawContainer, A::Error> {
        drain_seq(seq).map(|()| RawContainer::default())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawContainer, A::Error> {
        let mut c = RawContainer::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "x" => c.x = Some(map.next_value()?),
                "y" => c.y = Some(map.next_value()?),
                "w" => c.w = Some(map.next_value()?),
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(c)
    }
}

impl<'de> Deserialize<'de> for RawContainer {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ContainerVisitor)
    }
}

/// The `containers` object: the first [`MAX_CONTAINERS`] entries are kept, the rest skipped.
#[derive(Default)]
struct ContainerMapRead(Vec<(String, RawContainer)>);

struct ContainerMapVisitor;

impl<'de> Visitor<'de> for ContainerMapVisitor {
    type Value = ContainerMapRead;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a map of containers")
    }
    accept_scalars!(ContainerMapRead::default());
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<ContainerMapRead, A::Error> {
        drain_seq(seq).map(|()| ContainerMapRead::default())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ContainerMapRead, A::Error> {
        let mut out = Vec::new();
        loop {
            if out.len() >= MAX_CONTAINERS {
                if map.next_entry::<IgnoredAny, IgnoredAny>()?.is_none() {
                    break;
                }
            } else {
                match map.next_entry::<String, RawContainer>()? {
                    Some(entry) => out.push(entry),
                    None => break,
                }
            }
        }
        Ok(ContainerMapRead(out))
    }
}

impl<'de> Deserialize<'de> for ContainerMapRead {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ContainerMapVisitor)
    }
}

/// One entry of the `images` or `files` list.
#[derive(Default)]
struct RawObject {
    id: Option<Scalar>,
    src: Option<Scalar>,
    nth: Option<Scalar>,
    x: Option<Scalar>,
    y: Option<Scalar>,
}

struct ObjectVisitor;

impl<'de> Visitor<'de> for ObjectVisitor {
    type Value = RawObject;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a picture or file")
    }
    accept_scalars!(RawObject::default());
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<RawObject, A::Error> {
        drain_seq(seq).map(|()| RawObject::default())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawObject, A::Error> {
        let mut o = RawObject::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "id" => o.id = Some(map.next_value()?),
                "src" => o.src = Some(map.next_value()?),
                "nth" => o.nth = Some(map.next_value()?),
                "x" => o.x = Some(map.next_value()?),
                "y" => o.y = Some(map.next_value()?),
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(o)
    }
}

impl<'de> Deserialize<'de> for RawObject {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ObjectVisitor)
    }
}

/// The `images` or `files` list: the first [`MAX_OBJECTS`] entries are kept, the rest skipped.
#[derive(Default)]
struct ObjectListRead(Vec<RawObject>);

struct ObjectListVisitor;

impl<'de> Visitor<'de> for ObjectListVisitor {
    type Value = ObjectListRead;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of pictures or files")
    }
    accept_scalars!(ObjectListRead::default());
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<ObjectListRead, A::Error> {
        drain_map(map).map(|()| ObjectListRead::default())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<ObjectListRead, A::Error> {
        let mut out = Vec::new();
        loop {
            if out.len() >= MAX_OBJECTS {
                if seq.next_element::<IgnoredAny>()?.is_none() {
                    break;
                }
            } else {
                match seq.next_element::<RawObject>()? {
                    Some(o) => out.push(o),
                    None => break,
                }
            }
        }
        Ok(ObjectListRead(out))
    }
}

impl<'de> Deserialize<'de> for ObjectListRead {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ObjectListVisitor)
    }
}

/// A point as two numbers: `[x, y]`.
#[derive(Default)]
struct RawPair(Option<(f64, f64)>);

struct PairVisitor;

impl<'de> Visitor<'de> for PairVisitor {
    type Value = RawPair;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a point")
    }
    accept_scalars!(RawPair::default());
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<RawPair, A::Error> {
        drain_map(map).map(|()| RawPair::default())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<RawPair, A::Error> {
        let x = seq.next_element::<Scalar>()?;
        let y = seq.next_element::<Scalar>()?;
        drain_seq(seq)?;
        let both = x
            .as_ref()
            .and_then(Scalar::num)
            .zip(y.as_ref().and_then(Scalar::num));
        Ok(RawPair(both))
    }
}

impl<'de> Deserialize<'de> for RawPair {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(PairVisitor)
    }
}

/// One entry of the `shapes` list.
#[derive(Default)]
struct RawShape {
    id: Option<Scalar>,
    kind: Option<Scalar>,
    x: Option<Scalar>,
    y: Option<Scalar>,
    w: Option<Scalar>,
    h: Option<Scalar>,
    rot: Option<Scalar>,
    stroke: Option<Scalar>,
    width: Option<Scalar>,
    fill: Option<Scalar>,
    /// Older and foreign writers describe a line by its end points.
    from: RawPair,
    to: RawPair,
}

struct ShapeVisitor;

impl<'de> Visitor<'de> for ShapeVisitor {
    type Value = RawShape;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a shape")
    }
    accept_scalars!(RawShape::default());
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<RawShape, A::Error> {
        drain_seq(seq).map(|()| RawShape::default())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawShape, A::Error> {
        let mut o = RawShape::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "id" => o.id = Some(map.next_value()?),
                "kind" => o.kind = Some(map.next_value()?),
                "x" => o.x = Some(map.next_value()?),
                "y" => o.y = Some(map.next_value()?),
                "w" => o.w = Some(map.next_value()?),
                "h" => o.h = Some(map.next_value()?),
                "rot" => o.rot = Some(map.next_value()?),
                "stroke" => o.stroke = Some(map.next_value()?),
                "width" => o.width = Some(map.next_value()?),
                "fill" => o.fill = Some(map.next_value()?),
                "from" => o.from = map.next_value()?,
                "to" => o.to = map.next_value()?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(o)
    }
}

impl<'de> Deserialize<'de> for RawShape {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ShapeVisitor)
    }
}

/// The `shapes` list: the first [`MAX_SHAPES`] entries are kept, the rest skipped.
#[derive(Default)]
struct ShapeListRead(Vec<RawShape>);

struct ShapeListVisitor;

impl<'de> Visitor<'de> for ShapeListVisitor {
    type Value = ShapeListRead;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of shapes")
    }
    accept_scalars!(ShapeListRead::default());
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<ShapeListRead, A::Error> {
        drain_map(map).map(|()| ShapeListRead::default())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<ShapeListRead, A::Error> {
        let mut out = Vec::new();
        loop {
            if out.len() >= MAX_SHAPES {
                if seq.next_element::<IgnoredAny>()?.is_none() {
                    break;
                }
            } else {
                match seq.next_element::<RawShape>()? {
                    Some(o) => out.push(o),
                    None => break,
                }
            }
        }
        Ok(ShapeListRead(out))
    }
}

impl<'de> Deserialize<'de> for ShapeListRead {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ShapeListVisitor)
    }
}

/// The `z` list: text entries only, ids cut, at most [`MAX_Z`] kept.
#[derive(Default)]
struct ZListRead(Vec<String>);

struct ZListVisitor;

impl<'de> Visitor<'de> for ZListVisitor {
    type Value = ZListRead;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of ids")
    }
    accept_scalars!(ZListRead::default());
    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<ZListRead, A::Error> {
        drain_map(map).map(|()| ZListRead::default())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<ZListRead, A::Error> {
        let mut out = Vec::new();
        while let Some(item) = seq.next_element::<Scalar>()? {
            if out.len() >= MAX_Z {
                continue;
            }
            if let Scalar::Str(id) = item {
                let id: String = id.chars().take(MAX_Z_ID).collect();
                if !id.trim().is_empty() {
                    out.push(id);
                }
            }
        }
        Ok(ZListRead(out))
    }
}

impl<'de> Deserialize<'de> for ZListRead {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ZListVisitor)
    }
}

#[derive(Default)]
struct RawCanvas {
    format: Option<Scalar>,
    ink: Option<StrokeList>,
    containers: Option<ContainerMapRead>,
    images: Option<ObjectListRead>,
    files: Option<ObjectListRead>,
    shapes: Option<ShapeListRead>,
    z: Option<ZListRead>,
}

struct CanvasVisitor;

impl<'de> Visitor<'de> for CanvasVisitor {
    type Value = RawCanvas;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a canvas object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawCanvas, A::Error> {
        let mut c = RawCanvas::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "format" => c.format = Some(map.next_value()?),
                "ink" => c.ink = Some(map.next_value()?),
                "containers" => c.containers = Some(map.next_value()?),
                "images" => c.images = Some(map.next_value()?),
                "files" => c.files = Some(map.next_value()?),
                "shapes" => c.shapes = Some(map.next_value()?),
                "z" => c.z = Some(map.next_value()?),
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(c)
    }
}

impl<'de> Deserialize<'de> for RawCanvas {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(CanvasVisitor)
    }
}

/// Turn a raw stroke into a usable one, or `None` when it has no points.
fn finish_stroke(
    raw: RawStroke,
    index: usize,
    seen: &mut HashSet<String>,
    simplified: &mut usize,
) -> Option<Stroke> {
    if raw.points.0.is_empty() {
        return None;
    }
    let mut id = match &raw.id {
        Some(Scalar::Str(s)) if !s.trim().is_empty() => s.chars().take(MAX_ID_CHARS).collect(),
        Some(Scalar::Num(n)) if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 => {
            format!("{}", *n as i64)
        }
        _ => format!("s{}", index + 1),
    };
    let mut n = index + 1;
    while !seen.insert(id.clone()) {
        n += 1;
        id = format!("s{n}");
    }
    let tool = match &raw.tool {
        Some(Scalar::Str(s)) if s.eq_ignore_ascii_case("highlighter") => InkTool::Highlighter,
        _ => InkTool::Pen,
    };
    let color = match &raw.color {
        Some(Scalar::Str(s)) => InkColor::parse(s).unwrap_or_default(),
        _ => InkColor::default(),
    };
    // An unknown texture, or any value that is not text, is a plain color stroke.
    let texture = match &raw.texture {
        Some(Scalar::Str(s)) => InkTexture::parse(s).unwrap_or_default(),
        _ => InkTexture::Plain,
    };
    let width = raw.width.as_ref().and_then(Scalar::num).map_or(1.0, |w| {
        (w as f32).clamp(MIN_STROKE_WIDTH, MAX_STROKE_WIDTH)
    });
    let mut points = raw.points.0;
    if points.len() > MAX_STROKE_POINTS {
        points = simplify(&points, MAX_STROKE_POINTS);
        *simplified += 1;
    }
    Some(
        Stroke {
            id,
            tool,
            color,
            width,
            texture,
            points,
        }
        .bounded(),
    )
}

/// Turn the raw `containers` entries into usable ones: ids cut to 64 characters, an entry
/// without a finite `x` and `y` dropped, coordinates clamped, a later duplicate id wins.
fn finish_containers(raw: Vec<(String, RawContainer)>) -> Vec<CanvasContainer> {
    let mut out: Vec<CanvasContainer> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (id, c) in raw {
        let id: String = id.chars().take(MAX_CONTAINER_ID).collect();
        if id.trim().is_empty() {
            continue;
        }
        let (Some(x), Some(y)) = (
            c.x.as_ref().and_then(Scalar::num),
            c.y.as_ref().and_then(Scalar::num),
        ) else {
            continue;
        };
        let coord = |n: f64| (n as f32).clamp(-MAX_COORD, MAX_COORD);
        let entry = CanvasContainer {
            id: id.clone(),
            x: coord(x),
            y: coord(y),
            w: c.w.as_ref().and_then(Scalar::num).map(|w| w as f32),
        };
        match at.get(&id).and_then(|i| out.get_mut(*i)) {
            Some(slot) => *slot = entry,
            None => {
                at.insert(id, out.len());
                out.push(entry);
            }
        }
    }
    out
}

/// Turn raw `images` or `files` entries into usable ones: an entry without a `src` or a finite
/// `x` and `y` is dropped, coordinates are clamped, ids are cut and made unique, and a repeat
/// of the same link and `nth` is dropped. `seen` holds the ids used so far.
fn finish_objects(
    raw: Vec<RawObject>,
    file: bool,
    seen: &mut HashSet<String>,
) -> Vec<CanvasObject> {
    let prefix = if file { 'f' } else { 'i' };
    let mut out: Vec<CanvasObject> = Vec::new();
    let mut places: HashSet<(String, usize)> = HashSet::new();
    for (index, o) in raw.into_iter().enumerate() {
        let src = match &o.src {
            Some(Scalar::Str(s)) if !s.trim().is_empty() => s.clone(),
            _ => continue,
        };
        let (Some(x), Some(y)) = (
            o.x.as_ref().and_then(Scalar::num),
            o.y.as_ref().and_then(Scalar::num),
        ) else {
            continue;
        };
        let nth = o
            .nth
            .as_ref()
            .and_then(Scalar::num)
            .filter(|n| *n >= 0.0 && n.fract() == 0.0)
            .map_or(0, |n| (n as usize).min(MAX_OBJECT_NTH));
        if !places.insert((src.clone(), nth)) {
            continue;
        }
        let mut id: String = match &o.id {
            Some(Scalar::Str(s)) if !s.trim().is_empty() => s.chars().take(MAX_OBJECT_ID).collect(),
            _ => format!("{prefix}{}", index + 1),
        };
        let mut n = index + 1;
        while !seen.insert(id.clone()) {
            n += 1;
            id = format!("{prefix}{n}");
        }
        let coord = |n: f64| (n as f32).clamp(-MAX_COORD, MAX_COORD);
        out.push(CanvasObject {
            id,
            file,
            src,
            nth,
            x: coord(x),
            y: coord(y),
        });
    }
    out
}

/// Turn raw `shapes` entries into usable ones: an entry with no known `kind` or no usable box
/// is dropped, numbers are clamped, a color that does not parse falls back (stroke to the
/// default pen color, fill to none), ids are cut and made unique.
fn finish_shapes(raw: Vec<RawShape>) -> Vec<Shape> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (index, o) in raw.into_iter().enumerate() {
        let Some(kind) = (match &o.kind {
            Some(Scalar::Str(s)) => ShapeKind::parse(s),
            _ => None,
        }) else {
            continue;
        };
        let num = |v: &Option<Scalar>| v.as_ref().and_then(Scalar::num);
        let (x, y, w, h) = match (num(&o.x), num(&o.y), num(&o.w), num(&o.h)) {
            (Some(x), Some(y), Some(w), Some(h)) => (x, y, w, h),
            // A line may come as its two end points.
            _ => match (o.from.0, o.to.0) {
                (Some((x0, y0)), Some((x1, y1))) if kind.is_line() => (x0, y0, x1 - x0, y1 - y0),
                _ => continue,
            },
        };
        let mut id: String = match &o.id {
            Some(Scalar::Str(s)) if !s.trim().is_empty() => s.chars().take(MAX_SHAPE_ID).collect(),
            _ => format!("sh{}", index + 1),
        };
        let mut n = index + 1;
        while !seen.insert(id.clone()) {
            n += 1;
            id = format!("sh{n}");
        }
        let stroke = match &o.stroke {
            Some(Scalar::Str(s)) => InkColor::parse(s).unwrap_or_default(),
            _ => InkColor::default(),
        };
        let fill = match &o.fill {
            Some(Scalar::Str(s)) => InkColor::parse(s),
            _ => None,
        };
        let width = num(&o.width).map_or(1.0, |v| v as f32);
        let rot = num(&o.rot).map_or(0.0, |v| v as f32);
        out.push(
            Shape {
                id,
                kind,
                x: x as f32,
                y: y as f32,
                w: w as f32,
                h: h as f32,
                rot,
                stroke,
                width,
                fill,
            }
            .bounded(),
        );
    }
    out
}

/// Deepest JSON nesting read. serde_json may be built without its own depth limit (another
/// crate can turn it off through feature unification), so the reader checks first.
const MAX_JSON_DEPTH: usize = 32;

/// True if `json` nests arrays or objects deeper than [`MAX_JSON_DEPTH`] (strings skipped).
fn too_deep(json: &str) -> bool {
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    for b in json.bytes() {
        if in_str {
            match (esc, b) {
                (true, _) => esc = false,
                (false, b'\\') => esc = true,
                (false, b'"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_JSON_DEPTH {
                    return true;
                }
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

/// Read the canvas block of `text`. Never fails; see [`CanvasProblem`].
pub fn read_canvas(text: &str) -> CanvasRead {
    let mut read = CanvasRead {
        block: find_canvas_block(text),
        ..CanvasRead::default()
    };
    let Some(block) = &read.block else {
        return read;
    };
    let json = text.get(block.json.clone()).unwrap_or("");
    if json.len() > MAX_CANVAS_BYTES {
        read.problem = Some(CanvasProblem::TooLarge);
        return read;
    }
    if too_deep(json) {
        read.problem = Some(CanvasProblem::Unparseable);
        return read;
    }
    let Ok(raw) = serde_json::from_str::<RawCanvas>(json) else {
        read.problem = Some(CanvasProblem::Unparseable);
        return read;
    };
    if let Some(Scalar::Num(n)) = raw.format {
        if n.is_finite() && n > FORMAT_VERSION as f64 {
            read.problem = Some(CanvasProblem::NewerFormat(n as i64));
            return read;
        }
    }
    if let Some(map) = raw.containers {
        read.containers = finish_containers(map.0);
    }
    let mut seen_ids = HashSet::new();
    if let Some(list) = raw.images {
        read.objects
            .extend(finish_objects(list.0, false, &mut seen_ids));
    }
    if let Some(list) = raw.files {
        read.objects
            .extend(finish_objects(list.0, true, &mut seen_ids));
    }
    if let Some(list) = raw.shapes {
        read.shapes = finish_shapes(list.0);
    }
    if let Some(list) = raw.z {
        read.z = list.0;
    }
    let Some(list) = raw.ink else {
        return read;
    };
    let mut seen = HashSet::new();
    for (i, stroke) in list.strokes.into_iter().enumerate() {
        match finish_stroke(stroke, i, &mut seen, &mut read.simplified) {
            Some(s) => read.strokes.push(s),
            None => read.skipped += 1,
        }
    }
    if list.total > MAX_STROKES {
        read.problem = Some(CanvasProblem::TooManyStrokes(list.total));
    }
    read
}

// ---------------------------------------------------------------------------------------
// Writing.

fn round2(v: f32) -> f32 {
    let r = (v * 100.0).round() / 100.0;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// A stroke as the file stores it: bounded, with every number rounded to 2 decimal places.
pub fn normalized(stroke: &Stroke) -> Stroke {
    let mut s = stroke.clone().bounded();
    s.width = round2(s.width).max(MIN_STROKE_WIDTH);
    s.points = s.points.iter().map(|p| p.rounded()).collect();
    s
}

fn num(v: f32) -> String {
    let r = round2(v);
    if r == 0.0 {
        "0".to_owned()
    } else {
        format!("{r}")
    }
}

fn json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
}

/// The `[ ... ]` text of the ink list, one stroke per line, with `indent` spaces before each
/// stroke and `indent - 2` before the closing bracket.
fn ink_array(strokes: &[Stroke], eol: &str, indent: usize) -> String {
    if strokes.is_empty() {
        return "[]".to_owned();
    }
    let pad = " ".repeat(indent);
    let mut out = String::from("[");
    out.push_str(eol);
    for (i, stroke) in strokes.iter().enumerate() {
        let s = normalized(stroke);
        out.push_str(&pad);
        out.push_str("{ \"id\": ");
        out.push_str(&json_string(&s.id));
        out.push_str(", \"tool\": ");
        out.push_str(match s.tool {
            InkTool::Pen => "\"pen\"",
            InkTool::Highlighter => "\"highlighter\"",
        });
        out.push_str(", \"color\": \"");
        out.push_str(&s.color.to_hex());
        out.push_str("\", \"width\": ");
        out.push_str(&num(s.width));
        if s.texture != InkTexture::Plain {
            out.push_str(", \"texture\": \"");
            out.push_str(s.texture.id());
            out.push('"');
        }
        out.push_str(", \"points\": [");
        for (j, p) in s.points.iter().enumerate() {
            if j > 0 {
                out.push_str(", ");
            }
            out.push('[');
            out.push_str(&num(p.x));
            out.push_str(", ");
            out.push_str(&num(p.y));
            out.push_str(", ");
            out.push_str(&num(p.pressure));
            out.push(']');
        }
        out.push_str("] }");
        if i + 1 < strokes.len() {
            out.push(',');
        }
        out.push_str(eol);
    }
    out.push_str(&" ".repeat(indent.saturating_sub(2)));
    out.push(']');
    out
}

/// The dominant line ending of `text`: CRLF only when more lines end in CRLF than bare LF.
fn eol_of(text: &str) -> &'static str {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count().saturating_sub(crlf);
    if crlf > lf {
        "\r\n"
    } else {
        "\n"
    }
}

/// The top-level members of a JSON object that is already known to be valid.
struct ObjectScan {
    open: usize,
    close: usize,
    /// Raw key text (without quotes) and the byte range of the value.
    members: Vec<(Range<usize>, Range<usize>)>,
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

/// The index just past the string that starts at `i` (a `"`).
fn skip_string(b: &[u8], mut i: usize) -> Option<usize> {
    i += 1;
    loop {
        match *b.get(i)? {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
}

/// The index just past the value that starts at `i`.
fn skip_value(b: &[u8], i: usize) -> Option<usize> {
    match *b.get(i)? {
        b'"' => skip_string(b, i),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut j = i;
            loop {
                match *b.get(j)? {
                    b'"' => {
                        j = skip_string(b, j)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
        }
        _ => {
            let mut j = i;
            while let Some(c) = b.get(j) {
                if matches!(c, b',' | b'}' | b']') || c.is_ascii_whitespace() {
                    break;
                }
                j += 1;
            }
            Some(j)
        }
    }
}

fn scan_object(json: &str) -> Option<ObjectScan> {
    let b = json.as_bytes();
    let open = skip_ws(b, 0);
    if *b.get(open)? != b'{' {
        return None;
    }
    let mut members = Vec::new();
    let mut i = skip_ws(b, open + 1);
    loop {
        match *b.get(i)? {
            b'}' => {
                return Some(ObjectScan {
                    open,
                    close: i,
                    members,
                })
            }
            b'"' => {
                let end = skip_string(b, i)?;
                let key = i + 1..end - 1;
                i = skip_ws(b, end);
                if *b.get(i)? != b':' {
                    return None;
                }
                i = skip_ws(b, i + 1);
                let value_end = skip_value(b, i)?;
                members.push((key, i..value_end));
                i = skip_ws(b, value_end);
                if *b.get(i)? == b',' {
                    i = skip_ws(b, i + 1);
                }
            }
            _ => return None,
        }
    }
}

/// `strokes` normalized, empty strokes dropped.
fn usable(strokes: &[Stroke]) -> Vec<Stroke> {
    strokes
        .iter()
        .map(normalized)
        .filter(|s| !s.points.is_empty())
        .collect()
}

/// A container position as the file stores it: ids cut to 64 characters, every number
/// rounded to 2 decimal places and kept in range, the width always present.
pub fn normalized_container(c: &CanvasContainer, default_width: f32) -> CanvasContainer {
    let coord = |v: f32| round2(if v.is_finite() { v } else { 0.0 }).clamp(-MAX_COORD, MAX_COORD);
    CanvasContainer {
        id: c.id.chars().take(MAX_CONTAINER_ID).collect(),
        x: coord(c.x),
        y: coord(c.y),
        w: Some(coord(c.w.unwrap_or(default_width))),
    }
}

/// Container positions as they would be written: normalized, unusable ids dropped, sorted by
/// id, at most [`MAX_CONTAINERS`]. Entries from the file without a width get `default_width`.
fn usable_containers(containers: &[CanvasContainer], default_width: f32) -> Vec<CanvasContainer> {
    let mut out: Vec<CanvasContainer> = containers
        .iter()
        .filter(|c| !c.id.trim().is_empty())
        .map(|c| normalized_container(c, default_width))
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|later, earlier| later.id == earlier.id);
    out.truncate(MAX_CONTAINERS);
    out
}

/// A placed object as the file stores it: id and link cut, `nth` and numbers in range, every
/// number rounded to 2 decimal places.
pub fn normalized_object(o: &CanvasObject) -> CanvasObject {
    let coord = |v: f32| round2(if v.is_finite() { v } else { 0.0 }).clamp(-MAX_COORD, MAX_COORD);
    CanvasObject {
        id: o.id.chars().take(MAX_OBJECT_ID).collect(),
        file: o.file,
        src: o.src.chars().take(MAX_OBJECT_SRC).collect(),
        nth: o.nth.min(MAX_OBJECT_NTH),
        x: coord(o.x),
        y: coord(o.y),
    }
}

/// The placed objects of one kind as they would be written: normalized, entries with no link
/// or id dropped, a repeat of an id or of a (link, `nth`) dropped, file order kept, at most
/// [`MAX_OBJECTS`].
fn usable_objects(objects: &[CanvasObject], file: bool) -> Vec<CanvasObject> {
    let mut ids = HashSet::new();
    let mut places = HashSet::new();
    let mut out = Vec::new();
    for o in objects.iter().filter(|o| o.file == file) {
        let o = normalized_object(o);
        if o.src.trim().is_empty() || o.id.trim().is_empty() {
            continue;
        }
        if !ids.insert(o.id.clone()) || !places.insert((o.src.clone(), o.nth)) {
            continue;
        }
        out.push(o);
        if out.len() >= MAX_OBJECTS {
            break;
        }
    }
    out
}

/// The `[ ... ]` text of an images or files list, one entry per line.
fn objects_array(objects: &[CanvasObject], eol: &str, indent: usize) -> String {
    if objects.is_empty() {
        return "[]".to_owned();
    }
    let pad = " ".repeat(indent);
    let mut out = String::from("[");
    out.push_str(eol);
    for (i, o) in objects.iter().enumerate() {
        out.push_str(&pad);
        out.push_str("{ \"id\": ");
        out.push_str(&json_string(&o.id));
        out.push_str(", \"src\": ");
        out.push_str(&json_string(&o.src));
        if o.nth > 0 {
            out.push_str(&format!(", \"nth\": {}", o.nth));
        }
        out.push_str(", \"x\": ");
        out.push_str(&num(o.x));
        out.push_str(", \"y\": ");
        out.push_str(&num(o.y));
        out.push_str(" }");
        if i + 1 < objects.len() {
            out.push(',');
        }
        out.push_str(eol);
    }
    out.push_str(&" ".repeat(indent.saturating_sub(2)));
    out.push(']');
    out
}

/// A shape as the file stores it: forced into range, every number rounded to 2 decimal places.
pub fn normalized_shape(shape: &Shape) -> Shape {
    let coord = |v: f32| {
        round2(if v.is_finite() { v } else { 0.0 }).clamp(-MAX_SHAPE_COORD, MAX_SHAPE_COORD)
    };
    let mut s = shape.clone().bounded();
    s.x = coord(s.x);
    s.y = coord(s.y);
    s.w = coord(s.w);
    s.h = coord(s.h);
    s.rot = round2(s.rot).rem_euclid(360.0);
    s.width = round2(s.width).max(notecraft_core::ink::MIN_STROKE_WIDTH);
    s.bounded()
}

/// The shapes as they would be written: normalized, an empty or repeated id dropped, paint order
/// kept, at most [`MAX_SHAPES`].
fn usable_shapes(shapes: &[Shape]) -> Vec<Shape> {
    let mut ids = HashSet::new();
    let mut out = Vec::new();
    for shape in shapes {
        let shape = normalized_shape(shape);
        if shape.id.trim().is_empty() || !ids.insert(shape.id.clone()) {
            continue;
        }
        out.push(shape);
        if out.len() >= MAX_SHAPES {
            break;
        }
    }
    out
}

/// The `[ ... ]` text of the shapes list, one shape per line.
fn shapes_array(shapes: &[Shape], eol: &str, indent: usize) -> String {
    if shapes.is_empty() {
        return "[]".to_owned();
    }
    let pad = " ".repeat(indent);
    let mut out = String::from("[");
    out.push_str(eol);
    for (i, s) in shapes.iter().enumerate() {
        out.push_str(&pad);
        out.push_str("{ \"id\": ");
        out.push_str(&json_string(&s.id));
        out.push_str(", \"kind\": \"");
        out.push_str(s.kind.id());
        out.push_str("\", \"x\": ");
        out.push_str(&num(s.x));
        out.push_str(", \"y\": ");
        out.push_str(&num(s.y));
        out.push_str(", \"w\": ");
        out.push_str(&num(s.w));
        out.push_str(", \"h\": ");
        out.push_str(&num(s.h));
        if s.rot != 0.0 {
            out.push_str(", \"rot\": ");
            out.push_str(&num(s.rot));
        }
        out.push_str(", \"stroke\": \"");
        out.push_str(&s.stroke.to_hex());
        out.push_str("\", \"width\": ");
        out.push_str(&num(s.width));
        if let Some(fill) = s.fill {
            out.push_str(", \"fill\": \"");
            out.push_str(&fill.to_hex());
            out.push('"');
        }
        out.push_str(" }");
        if i + 1 < shapes.len() {
            out.push(',');
        }
        out.push_str(eol);
    }
    out.push_str(&" ".repeat(indent.saturating_sub(2)));
    out.push(']');
    out
}

/// `z` as the file stores it: ids cut and the list bounded, blank entries dropped.
fn usable_z(z: &[String]) -> Vec<String> {
    z.iter()
        .map(|id| id.chars().take(MAX_Z_ID).collect::<String>())
        .filter(|id| !id.trim().is_empty())
        .take(MAX_Z)
        .collect()
}

/// The `[ ... ]` text of the `z` list: on one line up to a dozen ids, else a dozen to a line,
/// with `indent` spaces before each line and `indent - 2` before the closing bracket.
fn z_array(z: &[String], eol: &str, indent: usize) -> String {
    if z.is_empty() {
        return "[]".to_owned();
    }
    let quoted: Vec<String> = z.iter().map(|id| json_string(id)).collect();
    if quoted.len() <= Z_PER_LINE {
        return format!("[{}]", quoted.join(", "));
    }
    let pad = " ".repeat(indent);
    let mut out = String::from("[");
    out.push_str(eol);
    let lines: Vec<String> = quoted
        .chunks(Z_PER_LINE)
        .map(|chunk| format!("{pad}{}", chunk.join(", ")))
        .collect();
    out.push_str(&lines.join(&format!(",{eol}")));
    out.push_str(eol);
    out.push_str(&" ".repeat(indent.saturating_sub(2)));
    out.push(']');
    out
}

/// The width a container gets when the file stores none (matches the model's default).
const DEFAULT_CONTAINER_WIDTH: f32 = 720.0;

/// The `{ ... }` text of the containers object, one container per line, with `indent` spaces
/// before each entry and `indent - 2` before the closing brace.
fn containers_object(containers: &[CanvasContainer], eol: &str, indent: usize) -> String {
    if containers.is_empty() {
        return "{}".to_owned();
    }
    let pad = " ".repeat(indent);
    let mut out = String::from("{");
    out.push_str(eol);
    for (i, c) in containers.iter().enumerate() {
        out.push_str(&pad);
        out.push_str(&json_string(&c.id));
        out.push_str(": { \"x\": ");
        out.push_str(&num(c.x));
        out.push_str(", \"y\": ");
        out.push_str(&num(c.y));
        out.push_str(", \"w\": ");
        out.push_str(&num(c.w.unwrap_or(DEFAULT_CONTAINER_WIDTH)));
        out.push_str(" }");
        if i + 1 < containers.len() {
            out.push(',');
        }
        out.push_str(eol);
    }
    out.push_str(&" ".repeat(indent.saturating_sub(2)));
    out.push('}');
    out
}

/// The page `text` with its canvas block holding `strokes`, changing only the `"ink"` value.
/// Container positions already in the block are left as they are. See [`write_canvas`].
pub fn write_ink(text: &str, strokes: &[Stroke]) -> Result<String, WriteInkError> {
    let current = read_canvas(text);
    let (containers, objects) = (current.containers.clone(), current.objects.clone());
    let shapes = current.shapes.clone();
    let z = current.z.clone();
    write_canvas_from(text, strokes, &containers, &objects, &shapes, &z, current)
}

/// The page `text` with its canvas block holding `strokes` and `containers`, changing only
/// the `"ink"` and `"containers"` values.
///
/// - If the block already holds exactly these (after rounding), the text comes back
///   unchanged, byte for byte.
/// - If there is no block and nothing to store, the text comes back unchanged.
/// - If there is no block, one is appended at the end.
/// - A key is added to an existing block only when its value changed.
/// - Other keys inside a changed `"containers"` value (which this version does not know) are
///   not kept; every key outside `"ink"` and `"containers"` is.
/// - If the block is not understood (see [`CanvasProblem`]) the write is refused.
pub fn write_canvas(
    text: &str,
    strokes: &[Stroke],
    containers: &[CanvasContainer],
) -> Result<String, WriteInkError> {
    let current = read_canvas(text);
    let (objects, shapes) = (current.objects.clone(), current.shapes.clone());
    let z = current.z.clone();
    write_canvas_from(text, strokes, containers, &objects, &shapes, &z, current)
}

/// [`write_canvas`] that also writes the placed pictures and files (`objects`, both kinds),
/// changing only the `"images"` and `"files"` values besides the other two.
pub fn write_canvas_all(
    text: &str,
    strokes: &[Stroke],
    containers: &[CanvasContainer],
    objects: &[CanvasObject],
) -> Result<String, WriteInkError> {
    let current = read_canvas(text);
    let shapes = current.shapes.clone();
    let z = current.z.clone();
    write_canvas_from(text, strokes, containers, objects, &shapes, &z, current)
}

/// [`write_canvas_all`] that also writes the `shapes` list, changing only the `"shapes"`
/// value besides the other four. The text comes back unchanged, byte for byte, when the block
/// already holds exactly these (after rounding).
pub fn write_canvas_full(
    text: &str,
    strokes: &[Stroke],
    containers: &[CanvasContainer],
    objects: &[CanvasObject],
    shapes: &[Shape],
) -> Result<String, WriteInkError> {
    let current = read_canvas(text);
    let z = current.z.clone();
    write_canvas_from(text, strokes, containers, objects, shapes, &z, current)
}

/// [`write_canvas_full`] that also writes the `z` list (the paint order across kinds, docs/
/// markdown.md section 3.4), changing only the `"z"` value besides the other five. An empty
/// `z` is written as `[]` when the block held one, and not at all when it did not.
pub fn write_canvas_ordered(
    text: &str,
    strokes: &[Stroke],
    containers: &[CanvasContainer],
    objects: &[CanvasObject],
    shapes: &[Shape],
    z: &[String],
) -> Result<String, WriteInkError> {
    let current = read_canvas(text);
    write_canvas_from(text, strokes, containers, objects, shapes, z, current)
}

fn write_canvas_from(
    text: &str,
    strokes: &[Stroke],
    containers: &[CanvasContainer],
    objects: &[CanvasObject],
    shapes: &[Shape],
    z: &[String],
    current: CanvasRead,
) -> Result<String, WriteInkError> {
    if let Some(problem) = current.problem {
        return Err(WriteInkError::Blocked(problem));
    }
    let new = usable(strokes);
    let old: Vec<Stroke> = current.strokes.iter().map(normalized).collect();
    let new_containers = usable_containers(containers, DEFAULT_CONTAINER_WIDTH);
    let old_containers = usable_containers(&current.containers, DEFAULT_CONTAINER_WIDTH);
    let new_images = usable_objects(objects, false);
    let new_files = usable_objects(objects, true);
    let old_images = usable_objects(&current.objects, false);
    let old_files = usable_objects(&current.objects, true);
    let ink_changed = new != old;
    let containers_changed = new_containers != old_containers;
    let images_changed = new_images != old_images;
    let files_changed = new_files != old_files;
    let new_shapes = usable_shapes(shapes);
    let shapes_changed = new_shapes != usable_shapes(&current.shapes);
    let new_z = usable_z(z);
    let z_changed = new_z != usable_z(&current.z);
    let nothing = new.is_empty()
        && new_containers.is_empty()
        && new_images.is_empty()
        && new_files.is_empty()
        && new_shapes.is_empty()
        && new_z.is_empty();
    if !ink_changed
        && !containers_changed
        && !images_changed
        && !files_changed
        && !shapes_changed
        && !z_changed
        && (current.block.is_some() || nothing)
    {
        return Ok(text.to_owned());
    }
    let eol = eol_of(text);
    let Some(block) = current.block else {
        let placed = Placed {
            images: &new_images,
            files: &new_files,
        };
        let out = append_block(
            text,
            &new,
            &new_containers,
            placed,
            &new_shapes,
            &new_z,
            eol,
        );
        // The page may end inside an unclosed code fence, which would swallow the new block.
        // Check that the block really is found; if not, refuse rather than lose the ink.
        return match find_canvas_block(&out) {
            Some(found) if found.closed && found.block.start >= text.len() => Ok(out),
            _ => Err(WriteInkError::Blocked(CanvasProblem::Unparseable)),
        };
    };
    let json = text.get(block.json.clone()).unwrap_or("");
    let base = block.json.start;
    let Some(scan) = scan_object(json) else {
        return Err(WriteInkError::Blocked(CanvasProblem::Unparseable));
    };
    let member = |name: &str| {
        scan.members
            .iter()
            .rev()
            .find(|(key, _)| json.get(key.clone()) == Some(name))
    };
    // (range in the text, replacement) for values that exist; (key, value text) for new keys.
    let mut replaced: Vec<(Range<usize>, String)> = Vec::new();
    let mut added: Vec<(&str, String)> = Vec::new();
    if ink_changed {
        let array = ink_array(&new, eol, 4);
        match member("ink") {
            Some((_, value)) => replaced.push((base + value.start..base + value.end, array)),
            None => added.push(("ink", array)),
        }
    }
    if containers_changed {
        let object = containers_object(&new_containers, eol, 4);
        match member("containers") {
            Some((_, value)) => replaced.push((base + value.start..base + value.end, object)),
            None => added.push(("containers", object)),
        }
    }
    for (name, changed, list) in [
        ("images", images_changed, &new_images),
        ("files", files_changed, &new_files),
    ] {
        if !changed {
            continue;
        }
        let array = objects_array(list, eol, 4);
        match member(name) {
            Some((_, value)) => replaced.push((base + value.start..base + value.end, array)),
            None => added.push((name, array)),
        }
    }
    if shapes_changed {
        let array = shapes_array(&new_shapes, eol, 4);
        match member("shapes") {
            Some((_, value)) => replaced.push((base + value.start..base + value.end, array)),
            None => added.push(("shapes", array)),
        }
    }
    if z_changed {
        let array = z_array(&new_z, eol, 4);
        match member("z") {
            Some((_, value)) => replaced.push((base + value.start..base + value.end, array)),
            None => added.push(("z", array)),
        }
    }
    if !added.is_empty() {
        let list: Vec<String> = added
            .iter()
            .map(|(key, value)| format!("  \"{key}\": {value}"))
            .collect();
        if let Some((_, last)) = scan.members.last() {
            let at = base + last.end;
            replaced.push((at..at, format!(",{eol}{}", list.join(&format!(",{eol}")))));
        } else {
            replaced.push((
                base + scan.open..base + scan.close + 1,
                format!("{{{eol}{}{eol}}}", list.join(&format!(",{eol}"))),
            ));
        }
    }
    replaced.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(text.len() + 256);
    let mut at = 0usize;
    for (range, replacement) in &replaced {
        out.push_str(text.get(at..range.start).unwrap_or(""));
        out.push_str(replacement);
        at = range.end;
    }
    out.push_str(text.get(at..).unwrap_or(""));
    Ok(out)
}

/// The placed pictures and files a fresh block holds.
#[derive(Clone, Copy)]
struct Placed<'a> {
    images: &'a [CanvasObject],
    files: &'a [CanvasObject],
}

/// A whole fresh block (fences included, no trailing line ending).
fn fresh_block(
    strokes: &[Stroke],
    containers: &[CanvasContainer],
    placed: Placed<'_>,
    shapes: &[Shape],
    z: &[String],
    eol: &str,
) -> String {
    let mut out = String::new();
    out.push_str("```");
    out.push_str(CANVAS_INFO);
    out.push_str(eol);
    out.push('{');
    out.push_str(eol);
    out.push_str(&format!("  \"format\": {FORMAT_VERSION},{eol}"));
    out.push_str(&format!("  \"units\": \"px96\",{eol}"));
    if !containers.is_empty() {
        out.push_str("  \"containers\": ");
        out.push_str(&containers_object(containers, eol, 4));
        out.push(',');
        out.push_str(eol);
    }
    for (name, list) in [("images", placed.images), ("files", placed.files)] {
        if !list.is_empty() {
            out.push_str(&format!("  \"{name}\": "));
            out.push_str(&objects_array(list, eol, 4));
            out.push(',');
            out.push_str(eol);
        }
    }
    if !shapes.is_empty() {
        out.push_str("  \"shapes\": ");
        out.push_str(&shapes_array(shapes, eol, 4));
        out.push(',');
        out.push_str(eol);
    }
    out.push_str("  \"ink\": ");
    out.push_str(&ink_array(strokes, eol, 4));
    if !z.is_empty() {
        out.push(',');
        out.push_str(eol);
        out.push_str("  \"z\": ");
        out.push_str(&z_array(z, eol, 4));
    }
    out.push_str(eol);
    out.push('}');
    out.push_str(eol);
    out.push_str("```");
    out
}

fn append_block(
    text: &str,
    strokes: &[Stroke],
    containers: &[CanvasContainer],
    placed: Placed<'_>,
    shapes: &[Shape],
    z: &[String],
    eol: &str,
) -> String {
    let mut out = text.to_owned();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(eol);
    }
    out.push_str(&fresh_block(strokes, containers, placed, shapes, z, eol));
    out.push_str(eol);
    out
}

/// Whether [`repair_canvas`] can help: the block exists and does not parse (or is over the
/// size limit). A block that is merely newer or has too many strokes is not repairable,
/// because a fresh block would drop data the file still holds.
pub fn can_repair(problem: CanvasProblem) -> bool {
    matches!(
        problem,
        CanvasProblem::Unparseable | CanvasProblem::TooLarge
    )
}

/// `text` with a block that did not parse replaced by a fresh one that holds whatever was read
/// from it (the strokes and container positions that survived; nothing at all when the whole
/// block was unreadable). `None` when the page has no block or its block is fine. The caller
/// keeps a copy of the old file first (`keep_unreadable_copy`).
pub fn repair_canvas(text: &str) -> Option<String> {
    let read = read_canvas(text);
    if !read.problem.is_some_and(can_repair) {
        return None;
    }
    let block = read.block?;
    let eol = eol_of(text);
    let strokes = usable(&read.strokes);
    let containers = usable_containers(&read.containers, DEFAULT_CONTAINER_WIDTH);
    let images = usable_objects(&read.objects, false);
    let files = usable_objects(&read.objects, true);
    let placed = Placed {
        images: &images,
        files: &files,
    };
    let shapes = usable_shapes(&read.shapes);
    let z = usable_z(&read.z);
    let fresh = fresh_block(&strokes, &containers, placed, &shapes, &z, eol);
    let head = text.get(..block.block.start)?;
    let tail = text.get(block.block.end..)?;
    let out = format!("{head}{fresh}{tail}");
    // The head may end inside an open fence, which would swallow the new block.
    match read_canvas(&out) {
        r if r.problem.is_none() && r.block.is_some() => Some(out),
        _ => None,
    }
}

/// `text` without its canvas block (and the blank line before it), for converting a page back
/// to plain markdown. Text with no block comes back unchanged.
pub fn strip_canvas_block(text: &str) -> String {
    let Some(block) = find_canvas_block(text) else {
        return text.to_owned();
    };
    let head = text.get(..block.block.start).unwrap_or("");
    let mut tail = text.get(block.block.end..).unwrap_or("");
    tail = tail
        .strip_prefix("\r\n")
        .or_else(|| tail.strip_prefix('\n'))
        .unwrap_or(tail);
    let mut out = format!("{head}{tail}");
    if tail.is_empty() {
        // A blank line that only separated the block from the text goes with it.
        for blank in ["\r\n\r\n", "\n\n"] {
            if out.ends_with(blank) {
                out.truncate(out.len() - blank.len() / 2);
                break;
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "canvas_block_tests.rs"]
mod tests;
