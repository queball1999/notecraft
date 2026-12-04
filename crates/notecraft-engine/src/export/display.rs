//! The display list: what a laid-out page draws, in page units (1/96 inch, y down). Layout
//! fills it, pagination cuts it into tiles, and the writer turns each tile into a PDF page.

use std::sync::Arc;

/// An RGB color.
pub type Rgb = [u8; 3];

/// The colors of a printed page. Printing always uses light paper.
pub mod palette {
    use super::Rgb;

    pub const TEXT: Rgb = [0x1F, 0x1F, 0x1F];
    pub const MUTED: Rgb = [0x6B, 0x6B, 0x6B];
    pub const BORDER: Rgb = [0xBF, 0xBF, 0xBF];
    pub const ACCENT: Rgb = [0x1B, 0x5F, 0xAA];
    pub const PAPER: Rgb = [0xFF, 0xFF, 0xFF];
    pub const RULE: Rgb = [0xC8, 0xD4, 0xE3];
    pub const MARGIN_LINE: Rgb = [0xE0, 0x9A, 0x9A];
}

/// `a` with `t` (0 to 1) of `b` mixed in.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| {
        (f32::from(x) * (1.0 - t) + f32::from(y) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// `0xRRGGBB` as a color.
pub fn rgb(value: u32) -> Rgb {
    [
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
    ]
}

/// A rectangle in page units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub fn from_size(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(x, y, x + w, y + h)
    }

    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    pub fn union(self, other: Self) -> Self {
        Self::new(
            self.x0.min(other.x0),
            self.y0.min(other.y0),
            self.x1.max(other.x1),
            self.y1.max(other.y1),
        )
    }
}

/// One glyph of a text run.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub id: u32,
    /// Advance in em.
    pub advance: f32,
    /// The bytes of the run's text this glyph stands for.
    pub range: std::ops::Range<usize>,
}

/// A run of text in one face and style, on one baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    /// Left end of the first glyph.
    pub x: f32,
    pub baseline: f32,
    pub size: f32,
    pub face: usize,
    pub color: Rgb,
    pub synth_bold: bool,
    pub synth_italic: bool,
    pub text: String,
    pub glyphs: Vec<PlacedGlyph>,
    /// The line box the run sits in, for the bounds and the cut search.
    pub top: f32,
    pub bottom: f32,
}

impl TextRun {
    pub fn width(&self) -> f32 {
        self.glyphs.iter().map(|g| g.advance).sum::<f32>() * self.size
    }
}

/// Where a link goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// A web address or mail address.
    Uri(String),
    /// A page of the same export, by id; the link jumps to its first PDF page.
    Page(String),
}

/// A picture ready to draw.
#[derive(Clone, Debug)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    /// `width * height` pixels, four bytes each, not premultiplied.
    pub rgba: Arc<Vec<u8>>,
    /// The picture file itself (PNG, JPEG, or WebP) when the writer may embed it as is, at its
    /// full resolution; `rgba` is then only the fallback.
    pub original: Option<Arc<Vec<u8>>>,
}

/// A drawing item.
#[derive(Clone, Debug)]
pub enum Item {
    Text(TextRun),
    Fill {
        rect: Rect,
        color: Rgb,
    },
    /// A rectangle outline, drawn inside `rect`.
    Frame {
        rect: Rect,
        color: Rgb,
        width: f32,
        radius: f32,
    },
    /// A rounded filled rectangle.
    RoundFill {
        rect: Rect,
        color: Rgb,
        radius: f32,
    },
    Line {
        from: (f32, f32),
        to: (f32, f32),
        color: Rgb,
        width: f32,
    },
    Disc {
        center: (f32, f32),
        radius: f32,
        color: Rgb,
    },
    /// A polygon or polyline.
    Poly {
        points: Vec<(f32, f32)>,
        closed: bool,
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f32)>,
    },
    Image {
        rect: Rect,
        bitmap: Bitmap,
    },
    Link {
        rect: Rect,
        target: LinkTarget,
    },
}

impl Item {
    /// The box the item covers, for the bounds and for choosing the tiles it appears in.
    pub fn bounds(&self) -> Rect {
        match self {
            Self::Text(run) => Rect::new(run.x, run.top, run.x + run.width(), run.bottom),
            Self::Fill { rect, .. }
            | Self::Frame { rect, .. }
            | Self::RoundFill { rect, .. }
            | Self::Image { rect, .. }
            | Self::Link { rect, .. } => *rect,
            Self::Line {
                from, to, width, ..
            } => {
                let h = width / 2.0;
                Rect::new(
                    from.0.min(to.0) - h,
                    from.1.min(to.1) - h,
                    from.0.max(to.0) + h,
                    from.1.max(to.1) + h,
                )
            }
            Self::Disc { center, radius, .. } => Rect::new(
                center.0 - radius,
                center.1 - radius,
                center.0 + radius,
                center.1 + radius,
            ),
            Self::Poly { points, .. } => {
                let mut it = points.iter();
                let Some(first) = it.next() else {
                    return Rect::new(0.0, 0.0, 0.0, 0.0);
                };
                it.fold(Rect::new(first.0, first.1, first.0, first.1), |r, p| {
                    r.union(Rect::new(p.0, p.1, p.0, p.1))
                })
            }
        }
    }
}

/// One ink stroke ready to draw: a filled shape.
#[derive(Clone, Debug)]
pub struct InkShape {
    /// Where the stroke is in `PdfPage::strokes`.
    pub src: usize,
    /// Triangles, three points each, all wound the same way.
    pub triangles: Vec<[(f32, f32); 3]>,
    pub color: Rgb,
    /// 0 to 1.
    pub opacity: f32,
    /// Drawn with the multiply blend mode.
    pub highlighter: bool,
    pub bounds: Rect,
    /// A textured pen: the stroke's texture rendered to pixels over `bounds`. The writer clips
    /// it to the stroke shape; `color` is the fallback.
    pub texture: Option<InkFill>,
}

/// The pixels of a textured stroke.
#[derive(Clone, Debug)]
pub struct InkFill {
    pub bitmap: Bitmap,
    /// Where the bitmap sits, in page units.
    pub rect: Rect,
}

/// A file attachment drawn on the page, which the PDF may also carry inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRef {
    /// The link as written on the page.
    pub link: String,
    /// The name shown beside the icon.
    pub name: String,
    pub rect: Rect,
}

/// One part of a drawn shape: a polygon or polyline, with the shape's turn already applied.
#[derive(Clone, Debug)]
pub struct ShapePart {
    pub points: Vec<(f32, f32)>,
    pub closed: bool,
    /// The fill color and its opacity (0 to 1).
    pub fill: Option<(Rgb, f32)>,
    /// The outline color, width, and opacity (0 to 1).
    pub stroke: Option<(Rgb, f32, f32)>,
}

/// One shape of the page ready to draw: the fill first, then the outline parts and arrow heads.
#[derive(Clone, Debug)]
pub struct ShapeDraw {
    /// Where the shape is in `PdfPage::shapes`.
    pub src: usize,
    pub parts: Vec<ShapePart>,
    pub bounds: Rect,
}

/// A page laid out in page units.
#[derive(Clone, Debug, Default)]
pub struct Laid {
    pub items: Vec<Item>,
    /// Shapes in paint order: over the text, under the ink.
    pub shapes: Vec<ShapeDraw>,
    pub ink: Vec<InkShape>,
    /// File attachments, in page order.
    pub files: Vec<FileRef>,
    /// The vertical extent of every line of text, for finding places to cut.
    pub text_bands: Vec<(f32, f32)>,
    /// Who the items belong to, as a change log: from item index `n` on, items belong to the
    /// owner (a container or placed object id) until the next entry. Items before the first
    /// entry, and entries with `None`, belong to the page text that flows.
    pub owners: Vec<(usize, Option<String>)>,
    /// The paint order across kinds, or `None` for the default (docs/markdown.md section 3.4).
    pub layers: Option<Vec<super::order::Layer>>,
}

/// One thing to draw, in paint order: a run of items, a shape, or a stroke.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Items(std::ops::Range<usize>),
    /// An index into `Laid::shapes`.
    Shape(usize),
    /// An index into `Laid::ink`.
    Ink(usize),
}

impl Laid {
    /// The runs of items and who owns each, in item order (see [`Laid::owners`]).
    fn segments(&self) -> Vec<(std::ops::Range<usize>, Option<&str>)> {
        let mut edges: Vec<(usize, Option<&str>)> = Vec::new();
        if self.owners.first().is_none_or(|(at, _)| *at > 0) {
            edges.push((0, None));
        }
        edges.extend(self.owners.iter().map(|(at, o)| (*at, o.as_deref())));
        let mut out = Vec::new();
        for (k, (start, owner)) in edges.iter().enumerate() {
            let end = edges
                .get(k + 1)
                .map_or(self.items.len(), |(next, _)| *next)
                .min(self.items.len());
            if *start < end {
                out.push((*start..end, *owner));
            }
        }
        out
    }

    /// What to draw, in paint order. With the default order that is every item (placed
    /// pictures and files in layout order), then the shapes, then the ink (highlighters
    /// first). With an order from the page's `z`, the text that flows comes first, then each
    /// layer in turn; within a run of ink the highlighters are drawn before the pens.
    pub fn slots(&self) -> Vec<Slot> {
        use super::order::Layer;
        let is_highlighter = |i: usize| self.ink.get(i).is_some_and(|s| s.highlighter);
        let Some(layers) = &self.layers else {
            let mut out = vec![Slot::Items(0..self.items.len())];
            out.extend((0..self.shapes.len()).map(Slot::Shape));
            out.extend(
                (0..self.ink.len())
                    .filter(|i| is_highlighter(*i))
                    .map(Slot::Ink),
            );
            out.extend(
                (0..self.ink.len())
                    .filter(|i| !is_highlighter(*i))
                    .map(Slot::Ink),
            );
            return out;
        };
        // Where each source index landed (some shapes and strokes draw nothing and are skipped).
        let shape_at: std::collections::HashMap<usize, usize> = self
            .shapes
            .iter()
            .enumerate()
            .map(|(i, s)| (s.src, i))
            .collect();
        let ink_at: std::collections::HashMap<usize, usize> = self
            .ink
            .iter()
            .enumerate()
            .map(|(i, s)| (s.src, i))
            .collect();
        let ink_of = |srcs: &[usize]| -> Vec<usize> {
            let at: Vec<usize> = srcs
                .iter()
                .filter_map(|src| ink_at.get(src).copied())
                .collect();
            let lamps = at.iter().copied().filter(|i| is_highlighter(*i));
            let pens = at.iter().copied().filter(|i| !is_highlighter(*i));
            lamps.chain(pens).collect()
        };
        let listed: std::collections::HashSet<&str> = layers
            .iter()
            .filter_map(|l| match l {
                Layer::Layout(ids) => Some(ids.iter().map(String::as_str)),
                _ => None,
            })
            .flatten()
            .collect();
        // One pass over the segments: those of an owner in the order go to that owner, the
        // rest (the text that flows) are drawn first, merged where they touch.
        let mut by_owner: std::collections::HashMap<&str, Vec<std::ops::Range<usize>>> =
            std::collections::HashMap::new();
        let mut flow: Vec<std::ops::Range<usize>> = Vec::new();
        for (range, owner) in self.segments() {
            match owner.filter(|o| listed.contains(o)) {
                Some(owner) => by_owner.entry(owner).or_default().push(range),
                None => match flow.last_mut() {
                    Some(last) if last.end == range.start => last.end = range.end,
                    _ => flow.push(range),
                },
            }
        }
        let mut out: Vec<Slot> = flow.into_iter().map(Slot::Items).collect();
        for layer in layers {
            match layer {
                Layer::Layout(ids) => {
                    for id in ids {
                        if let Some(runs) = by_owner.get(id.as_str()) {
                            out.extend(runs.iter().cloned().map(Slot::Items));
                        }
                    }
                }
                Layer::Shapes(srcs) => {
                    out.extend(
                        srcs.iter()
                            .filter_map(|src| shape_at.get(src).copied())
                            .map(Slot::Shape),
                    );
                }
                Layer::Ink(srcs) => out.extend(ink_of(srcs).into_iter().map(Slot::Ink)),
            }
        }
        out
    }

    /// The box around everything, or `None` for an empty page.
    pub fn bounds(&self) -> Option<Rect> {
        let items = self.items.iter().map(Item::bounds);
        let ink = self.ink.iter().map(|s| s.bounds);
        let shapes = self.shapes.iter().map(|s| s.bounds);
        items.chain(shapes).chain(ink).reduce(Rect::union)
    }
}
