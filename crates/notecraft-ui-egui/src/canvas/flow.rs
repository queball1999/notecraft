//! Flow layout for a markdown page (read-only): blocks stack top to bottom in one column, like
//! a document (docs/markdown.md section 3.5). `layout` turns a parsed page into drawing items in
//! page units; `paint` draws them. Colors come from theme tokens only.
//!
//! The seam for page text is one function: `layout(painter, &Document, zoom, tokens)`.

use std::ops::Range;
use std::sync::Arc;

use egui::epaint::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, Galley, Painter, Pos2, Rect, Stroke};
use notecraft_canvas::text;
use notecraft_core::Vec2;
use notecraft_engine::selection::ObjectRef;
use notecraft_engine::TextCursor;
use notecraft_markdown::objects::{is_file_link, is_file_paragraph};
use notecraft_markdown::{
    markup, Align, Block, BlockKind, Cell, ContainerRun, Document, LinkIndex, ListKind, Math,
    Resolved, Run, Script, Span, Table,
};
use notecraft_model::{Container, ObjectKind, PlacedObject};

use super::pictures::{PictureSource, Shown};

mod math;
#[cfg(test)]
mod math_tests;
use super::rawtext::Raw;
use super::tag_view::{self, Mark, TagInput};
use super::PageToScreen;
use crate::themes::{bold_family, mix, ThemeTokens};

/// Left edge of the text column, in page units (matches the title area).
pub const LEFT: f32 = 48.0;
/// Top of the text, in page units: below the title, its line, and the date.
pub const TOP: f32 = 124.0;
/// Width of the text column, in page units (7.5 inches).
pub const COLUMN_WIDTH: f32 = 720.0;
/// Body text size in page units (11 pt).
pub const BODY_SIZE: f32 = 11.0 * 96.0 / 72.0;
/// Space kept below the last block, in page units.
const BOTTOM_MARGIN: f32 = 96.0;
/// Indent of nested lists and quotes, in page units.
const INDENT: f32 = 24.0;
/// Most drawing items made for one page; the rest of a huge page is left out.
const MAX_ITEMS: usize = 40_000;
/// Most table columns laid out.
const MAX_COLUMNS: usize = 64;
/// Space between note tag icons, in page units.
const TAG_GAP: f32 = 3.0;

/// A drawing item. Positions are in page units, except galleys, which are laid out at
/// the zoom they were made for.
enum Item {
    Text {
        pos: Pos2,
        galley: Arc<Galley>,
        /// The bold parts again, offset by a hair. Only used for bold text that has no bold
        /// face to draw with (no OS bold face was found, or monospace code).
        bold: Option<Arc<Galley>>,
    },
    Fill {
        rect: Rect,
        color: Color32,
    },
    Line {
        from: Pos2,
        to: Pos2,
        color: Color32,
    },
    Dot {
        center: Pos2,
        radius: f32,
    },
    Check {
        rect: Rect,
        checked: bool,
    },
    /// A note tag icon at the start of a paragraph.
    Tag {
        rect: Rect,
        mark: Mark,
    },
    /// A picture, or the placeholder that stands in for one that cannot be shown.
    Picture {
        rect: Rect,
        shown: Shown,
        /// Alt text (and the reason, for a placeholder).
        label: Arc<Galley>,
    },
    /// A typeset formula, drawn from its texture.
    Math {
        rect: Rect,
        texture: egui::TextureId,
    },
    /// A file attachment: an icon with the file name.
    File {
        rect: Rect,
        name: Arc<Galley>,
        ext: String,
    },
}

/// The skip ranges of a piece that spell checking leaves out entirely.
// One range is intended: the field is a list of ranges, and this piece has a single whole-text one.
#[allow(clippy::single_range_in_vec_init)]
fn whole_piece() -> Vec<Range<usize>> {
    vec![0..usize::MAX]
}

/// One laid-out piece of page text that find on page searches: a paragraph, heading, table
/// cell, or code block. `notecraft_engine::find::page_units` lists the same pieces in the same
/// order.
pub(super) struct Unit {
    /// Top left corner in page units.
    pub pos: Pos2,
    pub galley: Arc<Galley>,
    /// The page links in the piece of text.
    pub links: Vec<LinkSpan>,
    /// Character ranges of the text that spell checking leaves alone: code, links, page links,
    /// equations, and pictures. `0..usize::MAX` leaves the whole piece alone (a code block).
    pub spell_skip: Vec<Range<usize>>,
}

/// What a page link on the canvas points at (docs/markdown.md section 5.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LinkStatus {
    /// Exactly one page.
    Found,
    /// More than one page; the labels are the candidates, closest first.
    Ambiguous(Vec<String>),
    /// No page. Clicking creates it.
    Missing,
    /// A `notecraft://` link (docs/markdown.md section 5.5); the target is the URL itself.
    Url,
}

/// The pages page links resolve against, and the page the links are on.
#[derive(Clone, Copy)]
pub(super) struct LinkContext<'a> {
    pub index: &'a LinkIndex,
    /// Path of the page shown, from the notebook folder.
    pub from: &'a str,
}

impl LinkContext<'_> {
    pub(super) fn status(&self, target: &str) -> LinkStatus {
        match self.index.resolve(target, self.from) {
            Resolved::Page(_) => LinkStatus::Found,
            Resolved::Ambiguous { candidates, .. } => {
                LinkStatus::Ambiguous(candidates.iter().map(|p| p.stem().to_owned()).collect())
            }
            Resolved::Unresolved => LinkStatus::Missing,
        }
    }
}

/// A page link in a laid-out piece of text: where it is and what it points at.
#[derive(Clone, Debug)]
pub(super) struct LinkSpan {
    /// The link target as written.
    pub target: String,
    pub status: LinkStatus,
    /// The rectangles the link covers, one per row of text, in page units.
    pub rects: Vec<Rect>,
}

/// A link run in a galley: its characters (a range of `char` positions) and what it is.
struct LinkMark {
    target: String,
    status: LinkStatus,
    from: usize,
    to: usize,
}

/// A link run found while building a layout job: the job section that holds it.
type SectionMark = (usize, String, LinkStatus);

/// A file attachment on the page, for clicks and drags.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FileHit {
    /// In page units.
    pub rect: Rect,
    /// The link as written in the page.
    pub link: String,
    /// Which file attachment with this link, counting from 0 in the order they are laid out.
    pub nth: usize,
    /// It has a place of its own (or is being dragged), not a spot in its container.
    pub placed: bool,
    pub name: String,
}

/// A picture on the page, for clicks and its resize handles.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PictureHit {
    /// In page units.
    pub rect: Rect,
    /// The link as written in the page.
    pub link: String,
    /// Which picture with this link, counting from 0 in the order they are laid out.
    pub nth: usize,
    /// The widest it may be shown: the column it sits in.
    pub max_width: f32,
    /// It is drawn (not a placeholder), so it can be selected and resized.
    pub ready: bool,
    /// It has a place of its own (or is being dragged), not a spot in its container.
    pub placed: bool,
    pub alt: String,
}

/// Widest a picture or file with a place of its own may be shown, in page units.
const PLACED_MAX_WIDTH: f32 = 4096.0;

/// Gap between containers stacked in the flow, in page units.
const CONTAINER_GAP: f32 = BODY_SIZE * 0.8;
/// Most bytes of a raw region laid out; a bigger selection is not shown as raw text.
const MAX_RAW_BYTES: usize = 256 * 1024;

/// Everything the layout needs to know about the page.
pub(super) struct Input<'a> {
    pub text: &'a str,
    pub doc: &'a Document,
    pub runs: &'a [ContainerRun],
    /// Geometry of each run, in the same order as `runs`.
    pub geometry: &'a [Container],
    /// The caret and selection while the page is being edited.
    pub cursor: Option<TextCursor>,
    /// The IME composition shown at the caret.
    pub preedit: &'a str,
    /// Pictures and files with a place of their own (docs/markdown.md section 3.4).
    pub objects: &'a [PlacedObject],
    /// The pages page links resolve against; `None` draws every link as found.
    pub links: Option<LinkContext<'a>>,
    /// The note tag gallery and the tagged paragraphs of the page (PR 2.5).
    pub tags: Option<TagInput<'a>>,
}

/// Where one container landed, in page units.
pub(super) struct ContainerBox {
    /// Index of the run in `Input::runs`.
    pub run: usize,
    pub rect: Rect,
}

/// Where one top-level block landed, in page units.
pub(super) struct BlockBox {
    pub run: usize,
    pub span: Span,
    pub rect: Rect,
}

/// A laid-out page.
pub(super) struct Flow {
    items: Vec<Item>,
    pub files: Vec<FileHit>,
    pub picture_hits: Vec<PictureHit>,
    /// Bottom of the content, in page units.
    pub height: f32,
    /// Right edge of the content, in page units.
    pub width: f32,
    zoom: f32,
    pub containers: Vec<ContainerBox>,
    pub blocks: Vec<BlockBox>,
    pub raws: Vec<Raw>,
    /// The caret, in page units, when it is in one of the raw regions.
    pub caret: Option<Rect>,
    /// The text pieces find on page searches, in page order.
    pub units: Vec<Unit>,
    /// Who the drawing items belong to, as a change log: from item index `n` on, items belong
    /// to the owner (a container or placed picture or file with a place of its own) until the
    /// next entry. Items before the first entry belong to the text that flows. Painting by
    /// the page's paint order draws them owner by owner (docs/markdown.md section 3.4).
    owners: Vec<(usize, Option<ObjectRef>)>,
}

struct Layout<'a> {
    painter: &'a Painter,
    tokens: &'a ThemeTokens,
    /// Whether the bold font family is loaded; bold text uses it instead of overstriking.
    bold_face: bool,
    zoom: f32,
    items: Vec<Item>,
    files: Vec<FileHit>,
    picture_hits: Vec<PictureHit>,
    /// How many pictures with each link were laid out so far.
    picture_counts: std::collections::HashMap<String, usize>,
    /// The same for file attachments.
    file_counts: std::collections::HashMap<String, usize>,
    /// Pictures and files with a place of their own.
    placed: &'a [PlacedObject],
    /// Right and bottom edge of the objects with a place of their own, in page units.
    placed_right: f32,
    placed_bottom: f32,
    pictures: &'a mut dyn PictureSource,
    blocks_out: Vec<BlockBox>,
    raws: Vec<Raw>,
    caret: Option<Rect>,
    units: Vec<Unit>,
    /// An alignment comment was just read; it applies to the next paragraph or heading.
    pending_align: Option<egui::Align>,
    /// Alignment of the paragraph being laid out.
    align: egui::Align,
    /// Inline formulas ready to draw, by source and text size.
    inline_math: math::InlineMap,
    /// The pages page links resolve against.
    links: Option<LinkContext<'a>>,
    /// The note tag gallery and tagged paragraphs.
    tags: Option<TagInput<'a>>,
    /// How many lists the block being laid out is inside.
    list_depth: usize,
    /// Who the items being pushed belong to (see [`Flow::owners`]).
    owner: Option<ObjectRef>,
    owner_log: Vec<(usize, Option<ObjectRef>)>,
}

/// Whether the caret or selection touches the content of `run`.
fn caret_in(cursor: TextCursor, run: &ContainerRun) -> bool {
    let range = cursor.range();
    range.start <= run.content.end && range.end >= run.content.start
}

/// Lay out the page's containers at `zoom` (1.0 is 100%). Containers without a position stack
/// top to bottom (docs/markdown.md section 3.5); the others sit where they were put. The part
/// of a container holding the caret or selection shows as raw markdown. Pictures come from
/// `pictures`.
pub(super) fn layout(
    painter: &Painter,
    input: &Input<'_>,
    zoom: f32,
    tokens: &ThemeTokens,
    pictures: &mut dyn PictureSource,
) -> Flow {
    let mut ctx = Layout {
        painter,
        tokens,
        bold_face: painter.fonts(|fonts| fonts.families().contains(&bold_family())),
        files: Vec::new(),
        picture_hits: Vec::new(),
        picture_counts: std::collections::HashMap::new(),
        file_counts: std::collections::HashMap::new(),
        placed: input.objects,
        placed_right: 0.0,
        placed_bottom: 0.0,
        pictures,
        zoom: if zoom.is_finite() && zoom > 0.0 {
            zoom
        } else {
            1.0
        },
        items: Vec::new(),
        blocks_out: Vec::new(),
        raws: Vec::new(),
        caret: None,
        units: Vec::new(),
        pending_align: None,
        align: egui::Align::Min,
        inline_math: math::InlineMap::new(),
        links: input.links,
        tags: input.tags,
        list_depth: 0,
        owner: None,
        owner_log: Vec::new(),
    };
    let mut y_flow = TOP;
    let mut bottom = TOP;
    let mut right = LEFT * 2.0 + COLUMN_WIDTH;
    let mut containers = Vec::new();
    for (index, run) in input.runs.iter().enumerate() {
        if ctx.full() {
            break;
        }
        // An empty page has a blank implicit container in the model. It is drawn, and takes
        // room, only while the caret is in it; otherwise the canvas under the title is empty.
        if run.is_blank_implicit(input.text) && !input.cursor.is_some_and(|c| caret_in(c, run)) {
            continue;
        }
        let geometry = input
            .geometry
            .get(index)
            .cloned()
            .unwrap_or_else(|| Container::flow(&run.id));
        let (x, top) = match geometry.pos {
            Some(pos) => (pos.x, pos.y),
            None => (LEFT, y_flow),
        };
        let width = geometry.width;
        let mut y = top;
        ctx.set_owner(geometry.pos.map(|_| ObjectRef::Container(run.id.clone())));
        ctx.run(input, index, run, x, width, &mut y);
        ctx.set_owner(None);
        let height = (y - top).max(BODY_SIZE * 1.4);
        containers.push(ContainerBox {
            run: index,
            rect: Rect::from_min_size(Pos2::new(x, top), egui::vec2(width, height)),
        });
        if geometry.pos.is_none() {
            y_flow = top + height + CONTAINER_GAP;
        }
        bottom = bottom.max(top + height);
        right = right.max(x + width + LEFT);
    }
    bottom = bottom.max(ctx.placed_bottom);
    right = right.max(ctx.placed_right + LEFT);
    Flow {
        height: bottom + BOTTOM_MARGIN,
        width: right,
        zoom: ctx.zoom,
        items: ctx.items,
        files: ctx.files,
        picture_hits: ctx.picture_hits,
        containers,
        blocks: ctx.blocks_out,
        raws: ctx.raws,
        caret: ctx.caret,
        units: ctx.units,
        owners: ctx.owner_log,
    }
}

/// Lay out raw markdown `slice`. `look` is the size in page units, whether it is monospace, and
/// the width; `composition` is where an IME composition sits (a byte offset in `slice`) and its
/// text. Returns the galley and the composition as (character index, characters).
fn raw_galley(
    painter: &Painter,
    tokens: &ThemeTokens,
    zoom: f32,
    slice: &str,
    look: (f32, bool, f32),
    composition: (Option<usize>, &str),
) -> (Arc<Galley>, Option<(usize, usize)>) {
    let (size, mono, width) = look;
    let (at, preedit_text) = composition;
    let family = if mono {
        FontFamily::Monospace
    } else {
        FontFamily::Proportional
    };
    let format = |underline: bool| TextFormat {
        font_id: FontId::new(size * zoom, family.clone()),
        color: tokens.text,
        underline: if underline {
            Stroke::new(1.0, tokens.text)
        } else {
            Stroke::NONE
        },
        ..TextFormat::default()
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = (width * zoom).max(1.0);
    let mut preedit = None;
    match at {
        Some(at) if !preedit_text.is_empty() && slice.is_char_boundary(at) => {
            let (before, after) = slice.split_at(at);
            job.append(before, 0.0, format(false));
            job.append(preedit_text, 0.0, format(true));
            job.append(after, 0.0, format(false));
            preedit = Some((before.chars().count(), preedit_text.chars().count()));
        }
        _ => job.append(slice, 0.0, format(false)),
    }
    (painter.layout_job(job), preedit)
}

/// The text size (page units) and font for a raw region that holds `block`.
fn raw_look(block: Option<&Block>) -> (f32, bool) {
    match block.map(|b| &b.kind) {
        Some(BlockKind::Heading { level, .. }) => (BODY_SIZE * heading_scale(*level), false),
        Some(BlockKind::Code { .. }) => (BODY_SIZE * 0.92, true),
        _ => (BODY_SIZE, false),
    }
}

/// The raw layout `block` would have if the caret were in it, placed at `pos`, for turning a
/// click on its styled form into a place in its source text.
pub(super) fn probe(
    painter: &Painter,
    tokens: &ThemeTokens,
    zoom: f32,
    text: &str,
    block: &Block,
    pos: Pos2,
    width: f32,
) -> Raw {
    let slice = block.source(text);
    let (size, mono) = raw_look(Some(block));
    let (galley, _) = raw_galley(
        painter,
        tokens,
        zoom,
        slice,
        (size, mono, width),
        (None, ""),
    );
    Raw {
        run: 0,
        span: block.span.start..block.span.end,
        pos,
        galley,
        zoom,
        text: slice.to_owned(),
        preedit: None,
    }
}

/// Fixed size of a file attachment object, in page units.
const FILE_HEIGHT: f32 = 44.0;
/// Height of a placeholder for a picture that cannot be shown.
const PLACEHOLDER_HEIGHT: f32 = 72.0;

fn extension_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.chars().take(4).collect::<String>().to_uppercase())
        .unwrap_or_default()
}

/// The file name inside a link, decoded.
fn link_file_name(link: &str) -> String {
    let decoded = percent_decode(link);
    decoded
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Percent-decode a link (a `%` without two hex digits stays).
fn percent_decode(link: &str) -> String {
    let bytes = link.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = |at: usize| bytes.get(at).and_then(|c| char::from(*c).to_digit(16));
        if b == b'%' {
            if let (Some(h), Some(l)) = (hex(i + 1), hex(i + 2)) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn heading_scale(level: u8) -> f32 {
    match level {
        1 => 2.0,
        2 => 1.6,
        3 => 1.3,
        4 => 1.15,
        5 => 1.05,
        _ => 1.0,
    }
}

impl Layout<'_> {
    /// From the next item on, items belong to `owner` (`None`: the text that flows).
    fn set_owner(&mut self, owner: Option<ObjectRef>) {
        if self.owner != owner {
            self.owner_log.push((self.items.len(), owner.clone()));
            self.owner = owner;
        }
    }

    fn full(&self) -> bool {
        self.items.len() >= MAX_ITEMS
    }

    /// The bytes of `run` shown as raw markdown: the lines of the caret or selection, grown to
    /// whole blocks. `None` when the caret is elsewhere.
    fn region(
        &self,
        input: &Input<'_>,
        run: &ContainerRun,
        blocks: &[Block],
    ) -> Option<Range<usize>> {
        let cursor = input.cursor?;
        let range = cursor.range();
        let content = run.content;
        if range.end < content.start || range.start > content.end {
            return None;
        }
        let (lo, hi) = (range.start.max(content.start), range.end.min(content.end));
        if !cursor.is_caret() && hi <= lo {
            // A selection that only touches the edge of this container.
            return None;
        }
        let spans: Vec<Range<usize>> = blocks.iter().map(|b| b.span.start..b.span.end).collect();
        let region = text::active_region(input.text, &spans, lo, hi, content.start..content.end);
        (region.end.saturating_sub(region.start) <= MAX_RAW_BYTES).then_some(region)
    }

    /// Lay out the content of one container.
    fn run(
        &mut self,
        input: &Input<'_>,
        index: usize,
        run: &ContainerRun,
        x: f32,
        width: f32,
        y: &mut f32,
    ) {
        let blocks = input.doc.blocks.get(run.blocks.clone()).unwrap_or(&[]);
        let region = self.region(input, run, blocks);
        let inside = |block: &Block, r: &Range<usize>| {
            r.end > r.start && block.span.start >= r.start && block.span.end <= r.end
        };
        let mut pending = region.clone();
        for block in blocks {
            if self.full() {
                return;
            }
            if let Some(r) = pending.clone() {
                if block.span.start >= r.end && !inside(block, &r) {
                    self.raw(input, index, r, blocks, x, width, y);
                    pending = None;
                }
            }
            if region.as_ref().is_some_and(|r| inside(block, r)) {
                continue;
            }
            let top = *y;
            self.block(block, x, width, y);
            self.blocks_out.push(BlockBox {
                run: index,
                span: block.span,
                rect: Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + width, (*y).max(top))),
            });
        }
        if let Some(r) = pending {
            self.raw(input, index, r, blocks, x, width, y);
        }
    }

    /// Lay out `region` of the page text as raw markdown, with the selection behind it and
    /// the IME composition at the caret.
    #[allow(clippy::too_many_arguments)]
    fn raw(
        &mut self,
        input: &Input<'_>,
        run: usize,
        region: Range<usize>,
        blocks: &[Block],
        x: f32,
        width: f32,
        y: &mut f32,
    ) {
        let slice = input.text.get(region.clone()).unwrap_or("");
        let first = blocks.iter().find(|b| {
            region.end > region.start && b.span.start >= region.start && b.span.end <= region.end
        });
        let (size, mono) = raw_look(first);
        let head = input
            .cursor
            .map(|c| c.head)
            .filter(|h| *h >= region.start && *h <= region.end);
        let local_head = head.map(|h| h - region.start);
        let (galley, preedit) = raw_galley(
            self.painter,
            self.tokens,
            self.zoom,
            slice,
            (size, mono, width),
            (local_head, input.preedit),
        );
        let height = (galley.size().y / self.zoom).max(size * 1.25);
        let raw = Raw {
            run,
            span: region.clone(),
            pos: Pos2::new(x, *y),
            galley: galley.clone(),
            zoom: self.zoom,
            text: slice.to_owned(),
            preedit,
        };
        if let Some(cursor) = input.cursor.filter(|c| !c.is_caret()) {
            let range = cursor.range();
            let color = mix(self.tokens.accent, self.tokens.canvas_bg, 0.55);
            for rect in raw.selection_rects(range.start, range.end) {
                self.items.push(Item::Fill { rect, color });
            }
        }
        if let Some(head) = head {
            self.caret = Some(raw.caret_rect(head));
        }
        self.items.push(Item::Text {
            pos: Pos2::new(x, *y),
            galley,
            bold: None,
        });
        self.raws.push(raw);
        // While the caret is in a formula, a typeset preview of it sits below the source.
        let preview = input
            .cursor
            .filter(|c| c.is_caret() && c.head >= region.start && c.head <= region.end)
            .map_or(0.0, |c| {
                self.live_preview(input.text, c.head, (x, width), (*y, *y + height))
            });
        *y += height + preview + BODY_SIZE * 0.6;
    }

    fn blocks(&mut self, blocks: &[Block], x: f32, width: f32, y: &mut f32) {
        for block in blocks {
            if self.full() {
                return;
            }
            self.block(block, x, width, y);
        }
    }

    fn block(&mut self, block: &Block, x: f32, width: f32, y: &mut f32) {
        let tokens = self.tokens;
        let pending = self.pending_align.take();
        if let BlockKind::Html { literal } = &block.kind {
            if let Some(align) = markup::parse_align_comment(literal) {
                // A paragraph alignment comment draws nothing; it aligns the block below it.
                self.pending_align = Some(egui_align(align));
                return;
            }
        }
        match &block.kind {
            BlockKind::Heading { level, runs } => {
                let size = BODY_SIZE * heading_scale(*level);
                *y += size * 0.35;
                self.align = pending.unwrap_or(egui::Align::Min);
                let h = self.tagged_text(block.span, runs, size, true, x, *y, width);
                self.align = egui::Align::Min;
                *y += h + size * 0.3;
            }
            BlockKind::Paragraph { runs } if self.is_file_paragraph(runs) => {
                if let Some(run) = runs.first() {
                    self.file(run, x, width, y);
                }
            }
            BlockKind::Paragraph { runs } if runs.iter().any(|r| r.image) => {
                let mut pending: Vec<Run> = Vec::new();
                for run in runs {
                    if !run.image {
                        pending.push(run.clone());
                        continue;
                    }
                    self.paragraph_text(&mut pending, x, width, y);
                    self.picture(run, x, width, y);
                }
                self.paragraph_text(&mut pending, x, width, y);
            }
            BlockKind::Paragraph { runs } if runs.iter().any(|r| r.math == Math::Display) => {
                let mut pending: Vec<Run> = Vec::new();
                for run in runs {
                    if run.math != Math::Display {
                        pending.push(run.clone());
                        continue;
                    }
                    self.paragraph_text(&mut pending, x, width, y);
                    self.display_math(run, x, width, y);
                }
                self.paragraph_text(&mut pending, x, width, y);
            }
            BlockKind::Paragraph { runs } => {
                self.align = pending.unwrap_or(egui::Align::Min);
                let h = self.tagged_text(block.span, runs, BODY_SIZE, false, x, *y, width);
                self.align = egui::Align::Min;
                *y += h + BODY_SIZE * 0.6;
            }
            BlockKind::List { kind, items, tight } => {
                self.list(*kind, items, *tight, x, width, y);
                *y += BODY_SIZE * 0.4;
            }
            BlockKind::Table(table) => {
                self.table(table, x, width, y);
                *y += BODY_SIZE * 0.6;
            }
            BlockKind::Code { literal, .. } | BlockKind::Html { literal } => {
                let is_html = matches!(block.kind, BlockKind::Html { .. });
                let color = if is_html {
                    tokens.text_muted
                } else {
                    tokens.text
                };
                self.code(literal.trim_end_matches('\n'), color, x, width, y);
                *y += BODY_SIZE * 0.6;
            }
            BlockKind::Quote { blocks } => {
                let top = *y;
                self.blocks(blocks, x + INDENT * 0.75, width - INDENT * 0.75, y);
                let bar = Rect::from_min_max(
                    Pos2::new(x + 2.0, top),
                    Pos2::new(x + 5.0, (*y - BODY_SIZE * 0.6).max(top)),
                );
                self.items.push(Item::Fill {
                    rect: bar,
                    color: tokens.border,
                });
            }
            BlockKind::Rule => {
                let at = *y + BODY_SIZE * 0.5;
                self.items.push(Item::Line {
                    from: Pos2::new(x, at),
                    to: Pos2::new(x + width, at),
                    color: tokens.border,
                });
                *y += BODY_SIZE * 1.4;
            }
        }
    }

    /// Lay out a paragraph or heading and its note tags: the tag icons hang in the margin
    /// before the text (inside a list, and when there is no margin, they come first on the
    /// line and the text moves over). Returns the height in page units.
    #[allow(clippy::too_many_arguments)]
    fn tagged_text(
        &mut self,
        holder: Span,
        runs: &[Run],
        size: f32,
        bold: bool,
        x: f32,
        y: f32,
        width: f32,
    ) -> f32 {
        let (shown, marks) = tag_view::apply(self.tags, holder, runs);
        let color = self.tokens.text;
        if marks.is_empty() {
            return self.text(&shown, size, bold, color, x, y, width);
        }
        let icon = BODY_SIZE * 1.05;
        let step = icon + TAG_GAP;
        let needed = marks.len() as f32 * step;
        let hang = self.list_depth == 0 && x - needed >= 2.0;
        let (icons_x, text_x, text_w) = if hang {
            (x - needed, x, width)
        } else {
            (x, x + needed, (width - needed).max(40.0))
        };
        let line = size * 1.3;
        let top = y + ((line - icon) / 2.0).max(0.0);
        for (i, mark) in marks.iter().enumerate() {
            let min = Pos2::new(icons_x + i as f32 * step, top);
            self.items.push(Item::Tag {
                rect: Rect::from_min_size(min, egui::vec2(icon, icon)),
                mark: *mark,
            });
        }
        self.text(&shown, size, bold, color, text_x, y, text_w)
            .max(line)
    }

    /// A paragraph that is one link to a file in the notebook: an attachment object.
    fn is_file_paragraph(&self, runs: &[Run]) -> bool {
        is_file_paragraph(runs)
    }

    /// Lay out and clear the text collected before or after a picture.
    fn paragraph_text(&mut self, pending: &mut Vec<Run>, x: f32, width: f32, y: &mut f32) {
        let blank = pending.iter().all(|r| r.text.trim().is_empty());
        if !blank {
            let h = self.text(pending, BODY_SIZE, false, self.tokens.text, x, *y, width);
            *y += h + BODY_SIZE * 0.4;
        }
        pending.clear();
    }

    fn small_galley(&self, text: &str, color: Color32, width: f32) -> Arc<Galley> {
        let run = Run::plain(text);
        self.galley(&[run], BODY_SIZE * 0.85, false, color, width)
    }

    /// A picture at its natural size, shrunk to fit the column; or a placeholder.
    fn picture(&mut self, run: &Run, x: f32, width: f32, y: &mut f32) {
        let link = run.link.clone().unwrap_or_default();
        let shown = if is_file_link(&link) {
            self.pictures.picture(&link)
        } else {
            Shown::Failed("pictures from the web are not loaded".to_owned())
        };
        let alt = if run.text.trim().is_empty() {
            link_file_name(&link)
        } else {
            run.text.clone()
        };
        let nth = {
            let seen = self.picture_counts.entry(link.clone()).or_insert(0);
            *seen += 1;
            *seen - 1
        };
        // A picture with a place of its own is drawn there, wide as it likes, and takes no
        // room in its container.
        let place = self.place_of(ObjectKind::Picture, &link, nth);
        let before_owner = self.owner.clone();
        if place.is_some() {
            self.set_owner(Some(ObjectRef::Picture {
                src: link.clone(),
                nth,
            }));
        }
        let (x, top, width) = match place {
            Some(at) => (at.x, at.y, PLACED_MAX_WIDTH),
            None => (x, *y, width),
        };
        let (w, h, label) = match &shown {
            Shown::Ready {
                width: w,
                height: h,
                ..
            } => {
                // The width the user chose (or is dragging to), else the natural size; never
                // wider than the column.
                let wanted = self
                    .pictures
                    .preview_width(&link, nth)
                    .or(run.image_width.map(f32::from))
                    .unwrap_or(*w);
                let scale = (wanted.min(width) / w.max(1.0)).max(0.0);
                (w * scale, h * scale, alt.clone())
            }
            Shown::Loading => (
                width.min(240.0),
                PLACEHOLDER_HEIGHT,
                "Loading picture".to_owned(),
            ),
            Shown::Failed(why) => (
                width.min(320.0),
                PLACEHOLDER_HEIGHT,
                format!("Picture not shown: {alt} ({why})"),
            ),
        };
        let galley = self.small_galley(&label, self.tokens.text_muted, (w - 16.0).max(40.0));
        let rect = Rect::from_min_size(Pos2::new(x, top), egui::vec2(w.max(1.0), h.max(1.0)));
        self.picture_hits.push(PictureHit {
            rect,
            link: link.clone(),
            nth,
            max_width: width,
            ready: matches!(shown, Shown::Ready { .. }),
            placed: place.is_some(),
            alt,
        });
        self.items.push(Item::Picture {
            rect,
            shown,
            label: galley,
        });
        if place.is_some() {
            self.note_placed(rect);
        } else {
            *y += h + BODY_SIZE * 0.6;
        }
        self.set_owner(before_owner);
    }

    /// Where the `nth` object of `kind` with link `link` sits when it has a place of its own:
    /// the spot it is being dragged to, else the saved one.
    fn place_of(&self, kind: ObjectKind, link: &str, nth: usize) -> Option<Pos2> {
        if let Some(at) = self.pictures.preview_pos(kind, link, nth) {
            return Some(Pos2::new(at.x, at.y));
        }
        self.placed
            .iter()
            .find(|o| o.is(kind, link, nth))
            .map(|o| Pos2::new(o.pos.x, o.pos.y))
    }

    /// Keep the scrollable page big enough to reach an object with a place of its own.
    fn note_placed(&mut self, rect: Rect) {
        self.placed_right = self.placed_right.max(rect.max.x);
        self.placed_bottom = self.placed_bottom.max(rect.max.y);
    }

    /// A file attachment: icon and name. Clicking it opens the file.
    fn file(&mut self, run: &Run, x: f32, width: f32, y: &mut f32) {
        let link = run.link.clone().unwrap_or_default();
        let name = run.text.trim().to_owned();
        let nth = {
            let seen = self.file_counts.entry(link.clone()).or_insert(0);
            *seen += 1;
            *seen - 1
        };
        let place = self.place_of(ObjectKind::File, &link, nth);
        let before_owner = self.owner.clone();
        if place.is_some() {
            self.set_owner(Some(ObjectRef::File {
                src: link.clone(),
                nth,
            }));
        }
        let (x, top, width) = match place {
            Some(at) => (at.x, at.y, COLUMN_WIDTH),
            None => (x, *y, width),
        };
        let w = (width * 0.6).clamp(180.0, 360.0).min(width);
        let galley = self.small_galley(&name, self.tokens.text, w - FILE_HEIGHT - 8.0);
        let rect = Rect::from_min_size(Pos2::new(x, top), egui::vec2(w, FILE_HEIGHT));
        self.files.push(FileHit {
            rect,
            link: link.clone(),
            nth,
            placed: place.is_some(),
            name: name.clone(),
        });
        self.items.push(Item::File {
            rect,
            name: galley,
            ext: extension_of(&link_file_name(&link)),
        });
        if place.is_some() {
            self.note_placed(rect);
        } else {
            *y += FILE_HEIGHT + BODY_SIZE * 0.6;
        }
        self.set_owner(before_owner);
    }

    fn list(
        &mut self,
        kind: ListKind,
        items: &[notecraft_markdown::ListItem],
        tight: bool,
        x: f32,
        width: f32,
        y: &mut f32,
    ) {
        let first_number = match kind {
            ListKind::Ordered(n) => n,
            _ => 1,
        };
        for (index, item) in items.iter().enumerate() {
            if self.full() {
                return;
            }
            let top = *y;
            let line = BODY_SIZE * 1.4;
            let marker_x = x + 2.0;
            match item.task {
                Some(checked) => {
                    let size = BODY_SIZE * 0.95;
                    let min = Pos2::new(marker_x, top + (line - size) / 2.0);
                    self.items.push(Item::Check {
                        rect: Rect::from_min_size(min, egui::vec2(size, size)),
                        checked,
                    });
                }
                None if matches!(kind, ListKind::Ordered(_)) => {
                    let number = u64::from(first_number).saturating_add(index as u64);
                    let label = vec![Run::plain(format!("{number}."))];
                    let units = self.units.len();
                    self.text(
                        &label,
                        BODY_SIZE,
                        false,
                        self.tokens.text,
                        marker_x,
                        top,
                        INDENT,
                    );
                    // The number is not page text.
                    self.units.truncate(units);
                }
                None => self.items.push(Item::Dot {
                    center: Pos2::new(marker_x + 5.0, top + line / 2.0),
                    radius: 2.2,
                }),
            }
            self.list_depth += 1;
            self.blocks(&item.blocks, x + INDENT + 4.0, width - INDENT - 4.0, y);
            self.list_depth -= 1;
            if *y == top {
                *y += line;
            }
            if !tight {
                *y += BODY_SIZE * 0.3;
            }
        }
    }

    fn code(&mut self, literal: &str, color: Color32, x: f32, width: f32, y: &mut f32) {
        let pad = 8.0;
        let size = BODY_SIZE * 0.9;
        let top = *y;
        let galley = self.galley(
            &[Run {
                text: literal.to_owned(),
                code: true,
                ..Run::default()
            }],
            size,
            false,
            color,
            width - 2.0 * pad,
        );
        let height = galley.size().y / self.zoom;
        let fill = mix(self.tokens.canvas_bg, self.tokens.text, 0.07);
        self.items.push(Item::Fill {
            rect: Rect::from_min_size(Pos2::new(x, top), egui::vec2(width, height + 2.0 * pad)),
            color: fill,
        });
        self.units.push(Unit {
            pos: Pos2::new(x + pad, top + pad),
            galley: galley.clone(),
            links: Vec::new(),
            spell_skip: whole_piece(),
        });
        self.items.push(Item::Text {
            pos: Pos2::new(x + pad, top + pad),
            galley,
            bold: None,
        });
        *y += height + 2.0 * pad;
    }

    fn table(&mut self, table: &Table, x: f32, width: f32, y: &mut f32) {
        let columns = std::iter::once(&table.header)
            .chain(&table.rows)
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .min(MAX_COLUMNS);
        if columns == 0 {
            return;
        }
        let pad = 6.0;
        let col_w = width / columns as f32;
        let grid = self.tokens.border;
        let top = *y;
        let rows =
            std::iter::once((&table.header, true)).chain(table.rows.iter().map(|r| (r, false)));
        // An empty header row (GFM needs one) is not drawn: the table looks as if it had none.
        let header_hidden = !table.rows.is_empty()
            && table.header.iter().all(|cell| {
                cell.runs
                    .iter()
                    .all(|r| r.text.trim().is_empty() && !r.image && r.page_link.is_none())
            });
        for (row, is_header) in rows {
            if self.full() || row.is_empty() {
                continue;
            }
            let row_top = *y;
            let mut cells = Vec::new();
            let mut row_h = BODY_SIZE * 1.4;
            for (c, cell) in row.iter().take(columns).enumerate() {
                let align = table.align.get(c).copied().unwrap_or_default();
                let (galley, marks) = self.cell(cell, is_header, col_w - 2.0 * pad);
                row_h = row_h.max(galley.size().y / self.zoom + 2.0 * pad);
                let skip = self.skip_ranges(&cell.runs, BODY_SIZE);
                cells.push((c, galley, marks, align, skip));
            }
            if is_header && header_hidden {
                // Find on page still lists its (empty) cells, so the pieces keep their order.
                for (c, galley, _, _, _) in cells {
                    let pos = Pos2::new(x + c as f32 * col_w + pad, row_top + pad);
                    self.units.push(Unit {
                        pos,
                        galley,
                        links: Vec::new(),
                        spell_skip: Vec::new(),
                    });
                }
                continue;
            }
            if is_header {
                self.items.push(Item::Fill {
                    rect: Rect::from_min_size(Pos2::new(x, row_top), egui::vec2(width, row_h)),
                    color: mix(self.tokens.canvas_bg, self.tokens.text, 0.07),
                });
            }
            for (c, galley, marks, align, skip) in cells {
                let gw = galley.size().x / self.zoom;
                let room = (col_w - 2.0 * pad - gw).max(0.0);
                let dx = match align {
                    Align::Right => room,
                    Align::Center => room / 2.0,
                    Align::None | Align::Left => 0.0,
                };
                let pos = Pos2::new(x + c as f32 * col_w + pad + dx, row_top + pad);
                let bold = (is_header && !self.bold_face).then(|| galley.clone());
                let links = self.link_spans(&galley, &marks, pos);
                self.units.push(Unit {
                    pos,
                    galley: galley.clone(),
                    links,
                    spell_skip: skip,
                });
                self.items.push(Item::Text { pos, galley, bold });
            }
            *y += row_h;
            self.items.push(Item::Line {
                from: Pos2::new(x, *y),
                to: Pos2::new(x + width, *y),
                color: grid,
            });
        }
        self.items.push(Item::Line {
            from: Pos2::new(x, top),
            to: Pos2::new(x + width, top),
            color: grid,
        });
        for c in 0..=columns {
            let cx = x + c as f32 * col_w;
            self.items.push(Item::Line {
                from: Pos2::new(cx, top),
                to: Pos2::new(cx, *y),
                color: grid,
            });
        }
    }

    /// The character ranges of the text laid out for `runs` that spell checking skips: code,
    /// links, page links, equations, and pictures. The ranges follow `job`'s text.
    fn skip_ranges(&self, runs: &[Run], size: f32) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut at = 0usize;
        for run in runs {
            let len = if run.math == Math::Inline
                && self
                    .inline_math
                    .contains_key(&(run.text.clone(), size.to_bits()))
            {
                // The formula's drawing leaves one placeholder character.
                1
            } else if run.math == Math::None {
                run.text.chars().count()
            } else {
                math::source_run(run).text.chars().count()
            };
            let skipped = run.code
                || run.link.is_some()
                || run.page_link.is_some()
                || run.image
                || run.math != Math::None;
            if skipped && len > 0 {
                out.push(at..at + len);
            }
            at += len;
        }
        out
    }

    fn cell(&self, cell: &Cell, header: bool, width: f32) -> (Arc<Galley>, Vec<LinkMark>) {
        self.galley_marked(&cell.runs, BODY_SIZE, header, self.tokens.text, width)
    }

    /// Lay out `runs` at (`x`, `y`) wrapped to `width`; returns the height in page units.
    fn text(
        &mut self,
        runs: &[Run],
        size: f32,
        bold: bool,
        color: Color32,
        x: f32,
        y: f32,
        width: f32,
    ) -> f32 {
        if runs.is_empty() {
            return 0.0;
        }
        self.prepare_inline_math(runs, size);
        let (galley, marks) = self.galley_marked(runs, size, bold, color, width);
        let height = galley.size().y / self.zoom;
        let wants_ghost = runs.iter().any(|r| self.overstruck(r, bold));
        let ghost = wants_ghost.then(|| self.galley_bold_only(runs, size, bold, color, width));
        // With a centered or right alignment the galley is anchored at the middle or right edge.
        let x = match self.align {
            egui::Align::Min => x,
            egui::Align::Center => x + width / 2.0,
            egui::Align::Max => x + width,
        };
        let links = self.link_spans(&galley, &marks, Pos2::new(x, y));
        let spell_skip = self.skip_ranges(runs, size);
        self.units.push(Unit {
            pos: Pos2::new(x, y),
            galley: galley.clone(),
            links,
            spell_skip,
        });
        self.place_inline_math(runs, size, &galley, Pos2::new(x, y));
        self.items.push(Item::Text {
            pos: Pos2::new(x, y),
            galley,
            bold: ghost,
        });
        height
    }

    /// Whether `run` is bold text that has to be faked by drawing it twice: there is no bold
    /// face, or the run is monospace code (no bold face is loaded for it).
    fn overstruck(&self, run: &Run, bold: bool) -> bool {
        (bold || run.bold) && (run.code || !self.bold_face)
    }

    fn job(
        &self,
        runs: &[Run],
        size: f32,
        bold: bool,
        color: Color32,
        width: f32,
        only_bold: bool,
    ) -> (LayoutJob, Vec<SectionMark>) {
        let mut marks = Vec::new();
        let mut job = LayoutJob::default();
        job.wrap.max_width = (width * self.zoom).max(1.0);
        job.halign = self.align;
        for run in runs {
            if run.math == Math::Inline {
                if let Some(ready) = self.inline_math.get(&(run.text.clone(), size.to_bits())) {
                    // Room for the formula, drawn over the gap after layout.
                    let wanted = (ready.ascent + ready.descent) * 1.1 * self.zoom;
                    job.append(
                        &math::PLACEHOLDER.to_string(),
                        ready.width * self.zoom,
                        TextFormat {
                            font_id: FontId::new(size * self.zoom, FontFamily::Proportional),
                            color: Color32::TRANSPARENT,
                            line_height: (wanted > size * 1.3 * self.zoom).then_some(wanted),
                            valign: egui::Align::Center,
                            ..TextFormat::default()
                        },
                    );
                    continue;
                }
            }
            // A formula that is not drawn is shown as its source.
            let source_run;
            let run = if run.math == Math::None {
                run
            } else {
                source_run = math::source_run(run);
                &source_run
            };
            let is_bold = self.overstruck(run, bold);
            let family = if run.code {
                FontFamily::Monospace
            } else if (bold || run.bold) && self.bold_face {
                bold_family()
            } else {
                FontFamily::Proportional
            };
            let mut run_size = if run.code { size * 0.92 } else { size };
            if let Some(points) = run.size_pt {
                run_size *= f32::from(points) / 11.0;
            }
            let valign = match run.script {
                Script::None => egui::Align::Center,
                Script::Sub => egui::Align::BOTTOM,
                Script::Sup => egui::Align::TOP,
            };
            if run.script != Script::None {
                run_size *= 0.7;
            }
            let url_target = run
                .link
                .as_deref()
                .filter(|link| !run.image && notecraft_markdown::url::is_url(link));
            let status = run
                .page_link
                .as_deref()
                .map(|target| {
                    self.links
                        .map_or(LinkStatus::Found, |links| links.status(target))
                })
                .or_else(|| url_target.map(|_| LinkStatus::Url));
            let is_link = run.link.is_some() || status.is_some();
            let mut text_color = if let Some(status) = &status {
                link_color(status, self.tokens)
            } else if is_link {
                self.tokens.accent
            } else if let Some(rgb) = run.color {
                rgb_color(rgb)
            } else {
                color
            };
            if only_bold && !is_bold {
                text_color = Color32::TRANSPARENT;
            }
            // Ambiguous and missing links are underlined with dots or dashes when painted.
            let drawn_apart =
                matches!(status, Some(LinkStatus::Ambiguous(_) | LinkStatus::Missing));
            let underline = if (is_link || run.underline)
                && !(drawn_apart && !run.underline)
                && text_color != Color32::TRANSPARENT
            {
                Stroke::new(1.0, text_color)
            } else {
                Stroke::NONE
            };
            let strikethrough = if run.strike && text_color != Color32::TRANSPARENT {
                Stroke::new(1.0, text_color)
            } else {
                Stroke::NONE
            };
            let background = if only_bold {
                Color32::TRANSPARENT
            } else if let Some(rgb) = run.highlight {
                // Blended with the paper so dark text stays readable on it.
                mix(self.tokens.canvas_bg, rgb_color(rgb), 0.7)
            } else if run.code {
                mix(self.tokens.canvas_bg, self.tokens.text, 0.09)
            } else {
                Color32::TRANSPARENT
            };
            let mark_target = run.page_link.as_deref().or(url_target);
            if let (Some(status), Some(target)) = (status, mark_target) {
                if !only_bold {
                    marks.push((job.sections.len(), target.to_owned(), status));
                }
            }
            job.append(
                &run.text,
                0.0,
                TextFormat {
                    font_id: FontId::new(run_size * self.zoom, family),
                    color: text_color,
                    italics: run.italic,
                    underline,
                    strikethrough,
                    background,
                    valign,
                    ..TextFormat::default()
                },
            );
        }
        (job, marks)
    }

    /// The galley for `runs`, and the page links in it.
    fn galley_marked(
        &self,
        runs: &[Run],
        size: f32,
        bold: bool,
        color: Color32,
        width: f32,
    ) -> (Arc<Galley>, Vec<LinkMark>) {
        let (job, raw) = self.job(runs, size, bold, color, width, false);
        // Link positions as character ranges, read before the job is consumed.
        let chars = |end: usize| job.text.get(..end).map_or(0, |t| t.chars().count());
        let marks: Vec<LinkMark> = raw
            .into_iter()
            .filter_map(|(section, target, status)| {
                let range = job.sections.get(section)?.byte_range.clone();
                Some(LinkMark {
                    target,
                    status,
                    from: chars(range.start.0),
                    to: chars(range.end.0),
                })
            })
            .collect();
        (self.painter.layout_job(job), marks)
    }

    /// Where each link of a galley placed at `pos` is, in page units.
    fn link_spans(&self, galley: &Galley, marks: &[LinkMark], pos: Pos2) -> Vec<LinkSpan> {
        marks
            .iter()
            .map(|mark| LinkSpan {
                target: mark.target.clone(),
                status: mark.status.clone(),
                rects: galley_rects(galley, pos, self.zoom, mark.from, mark.to),
            })
            .collect()
    }

    fn galley(
        &self,
        runs: &[Run],
        size: f32,
        bold: bool,
        color: Color32,
        width: f32,
    ) -> Arc<Galley> {
        self.painter
            .layout_job(self.job(runs, size, bold, color, width, false).0)
    }

    fn galley_bold_only(
        &self,
        runs: &[Run],
        size: f32,
        bold: bool,
        color: Color32,
        width: f32,
    ) -> Arc<Galley> {
        self.painter
            .layout_job(self.job(runs, size, bold, color, width, true).0)
    }
}

impl Flow {
    /// The runs of items and who owns each, in item order.
    fn segments(&self) -> Vec<(Range<usize>, Option<&ObjectRef>)> {
        let mut edges: Vec<(usize, Option<&ObjectRef>)> = Vec::new();
        if self.owners.first().is_none_or(|(at, _)| *at > 0) {
            edges.push((0, None));
        }
        edges.extend(self.owners.iter().map(|(at, o)| (*at, o.as_ref())));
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

    /// The item runs whose owner `pick` accepts, merged where they touch.
    pub(super) fn ranges(&self, pick: impl Fn(Option<&ObjectRef>) -> bool) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        for (range, owner) in self.segments() {
            if !pick(owner) {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.end == range.start => last.end = range.end,
                _ => out.push(range),
            }
        }
        out
    }

    /// The item runs of each owner that has a place of its own.
    pub(super) fn owner_ranges(&self) -> std::collections::HashMap<&ObjectRef, Vec<Range<usize>>> {
        let mut out: std::collections::HashMap<&ObjectRef, Vec<Range<usize>>> =
            std::collections::HashMap::new();
        for (range, owner) in self.segments() {
            if let Some(owner) = owner {
                out.entry(owner).or_default().push(range);
            }
        }
        out
    }

    /// How many things the page draws (for the perf probes).
    pub(super) fn items_len(&self) -> usize {
        self.items.len()
    }

    /// The zoom the page was laid out at (galley sizes are in screen points at this zoom).
    pub(super) fn zoom(&self) -> f32 {
        self.zoom
    }

    /// The matches of `query` in the page text, in page order. Each match is the rectangles
    /// it covers (one per row of text it spans), in page units. Case-insensitive; at most
    /// `notecraft_engine::find::MAX_MATCHES`.
    pub(super) fn find_rects(&self, query: &str) -> Vec<Vec<Rect>> {
        let query = notecraft_engine::find::clean_query(query);
        let mut out: Vec<Vec<Rect>> = Vec::new();
        for unit in &self.units {
            let room = notecraft_engine::find::MAX_MATCHES.saturating_sub(out.len());
            if room == 0 {
                break;
            }
            let text = &unit.galley.job.text;
            for range in notecraft_engine::find::find_ranges(text, &query, room) {
                let from = text.get(..range.start).map_or(0, |t| t.chars().count());
                let to = text.get(..range.end).map_or(from, |t| t.chars().count());
                out.push(galley_rects(&unit.galley, unit.pos, self.zoom, from, to));
            }
        }
        out
    }

    /// The color of the text under page position `at`, or `None` when there is no text there.
    /// Text with no color of its own is drawn in `automatic`.
    pub(super) fn text_color_at(&self, at: Vec2, automatic: Color32) -> Option<Color32> {
        let z = self.zoom.max(0.01);
        for item in &self.items {
            let Item::Text { pos, galley, .. } = item else {
                continue;
            };
            let local = egui::vec2((at.x - pos.x) * z, (at.y - pos.y) * z);
            if !galley.rect.contains(local.to_pos2()) {
                continue;
            }
            let on_text = galley
                .rows
                .iter()
                .any(|row| row.rect_without_leading_space().contains(local.to_pos2()));
            if !on_text {
                continue;
            }
            let char_index = galley.cursor_from_pos(local).index.0;
            let byte = galley
                .job
                .text
                .char_indices()
                .nth(char_index)
                .map_or(galley.job.text.len(), |(b, _)| b);
            let section = galley
                .job
                .sections
                .iter()
                .find(|s| s.byte_range.start.0 <= byte && byte < s.byte_range.end.0)
                .or_else(|| galley.job.sections.last())?;
            let color = section.format.color;
            return Some(if color == Color32::PLACEHOLDER || color.a() == 0 {
                automatic
            } else {
                color
            });
        }
        None
    }
}

/// The rectangles, in page units, of characters `from..to` of `galley`, which sits at `pos` and
/// was laid out at `zoom`. One per row; an empty range gives none.
pub(super) fn galley_rects(
    galley: &Galley,
    pos: Pos2,
    zoom: f32,
    from: usize,
    to: usize,
) -> Vec<Rect> {
    use egui::text::CCursor;
    if to <= from {
        return Vec::new();
    }
    let zoom = zoom.max(0.01);
    let min = galley.layout_from_cursor(CCursor::new(from));
    let max = galley.layout_from_cursor(CCursor::new(to));
    let mut rects = Vec::new();
    for row_index in min.row..=max.row {
        let Some(placed) = galley.rows.get(row_index) else {
            break;
        };
        let left = if row_index == min.row {
            placed.x_offset(min.column)
        } else {
            0.0
        };
        let right = if row_index == max.row {
            placed.x_offset(max.column)
        } else {
            placed.size.x
        };
        if right <= left {
            continue;
        }
        let rect = Rect::from_min_max(
            Pos2::new(placed.pos.x + left, placed.pos.y),
            Pos2::new(placed.pos.x + right, placed.pos.y + placed.size.y),
        );
        rects.push(Rect::from_min_max(
            pos + rect.min.to_vec2() / zoom,
            pos + rect.max.to_vec2() / zoom,
        ));
    }
    rects
}

/// Draw the laid-out page.
pub(super) fn paint(painter: &Painter, map: PageToScreen, flow: &Flow, tokens: &ThemeTokens) {
    paint_items(painter, map, flow, tokens, &flow.items);
    paint_link_marks(painter, map, flow, tokens);
}

/// Draw the laid-out page in the page's paint order (docs/markdown.md section 3.4): the first
/// call draws the text that flows and everything whose owner is not in `listed` (and the dashed
/// marks of page links); later calls draw one listed owner each, with [`paint_owner`].
pub(super) fn paint_flow(
    painter: &Painter,
    map: PageToScreen,
    flow: &Flow,
    tokens: &ThemeTokens,
    listed: &std::collections::HashSet<ObjectRef>,
) {
    for range in flow.ranges(|owner| owner.is_none_or(|o| !listed.contains(o))) {
        paint_items(
            painter,
            map,
            flow,
            tokens,
            flow.items.get(range).unwrap_or_default(),
        );
    }
    paint_link_marks(painter, map, flow, tokens);
}

/// Draw the items of the owners in `ranges` (from [`Flow::owner_ranges`]) for `owner`.
pub(super) fn paint_owner(
    painter: &Painter,
    map: PageToScreen,
    flow: &Flow,
    tokens: &ThemeTokens,
    ranges: &[Range<usize>],
) {
    for range in ranges {
        paint_items(
            painter,
            map,
            flow,
            tokens,
            flow.items.get(range.clone()).unwrap_or_default(),
        );
    }
}

fn paint_items(
    painter: &Painter,
    map: PageToScreen,
    flow: &Flow,
    tokens: &ThemeTokens,
    items: &[Item],
) {
    let clip = painter.clip_rect();
    let to_screen = |p: Pos2| map.pos(Vec2::new(p.x, p.y));
    let z = map.zoom;
    debug_assert!((z - flow.zoom).abs() < 1e-3 || flow.zoom > 0.0);
    for item in items {
        match item {
            Item::Text { pos, galley, bold } => {
                let at = to_screen(*pos);
                let rect = Rect::from_min_size(at, galley.size());
                if !rect.intersects(clip) {
                    continue;
                }
                painter.galley(at, galley.clone(), tokens.text);
                if let Some(bold) = bold {
                    painter.galley(
                        at + egui::vec2(0.7 * z.min(2.0), 0.0),
                        bold.clone(),
                        tokens.text,
                    );
                }
            }
            Item::Fill { rect, color } => {
                let r = Rect::from_min_max(to_screen(rect.min), to_screen(rect.max));
                if r.intersects(clip) {
                    painter.rect_filled(r, 0.0, *color);
                }
            }
            Item::Line { from, to, color } => {
                let (a, b) = (to_screen(*from), to_screen(*to));
                if Rect::from_two_pos(a, b).expand(2.0).intersects(clip) {
                    painter.line_segment([a, b], Stroke::new(1.0, *color));
                }
            }
            Item::Dot { center, radius } => {
                let c = to_screen(*center);
                if clip.expand(8.0).contains(c) {
                    painter.circle_filled(c, radius * z, tokens.text);
                }
            }
            Item::Picture { rect, shown, label } => {
                let r = Rect::from_min_max(to_screen(rect.min), to_screen(rect.max));
                if !r.intersects(clip) {
                    continue;
                }
                match shown {
                    Shown::Ready { texture, .. } => {
                        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                        painter.image(*texture, r, uv, Color32::WHITE);
                    }
                    Shown::Loading | Shown::Failed(_) => {
                        painter.rect_filled(r, 4.0 * z, mix(tokens.canvas_bg, tokens.text, 0.06));
                        painter.rect_stroke(
                            r,
                            4.0 * z,
                            Stroke::new(1.0, tokens.border),
                            egui::StrokeKind::Inside,
                        );
                        painter.galley(
                            r.min + egui::vec2(8.0, 8.0) * z,
                            label.clone(),
                            tokens.text_muted,
                        );
                    }
                }
            }
            Item::Math { rect, texture } => {
                let r = Rect::from_min_max(to_screen(rect.min), to_screen(rect.max));
                if r.intersects(clip) {
                    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                    painter.image(*texture, r, uv, Color32::WHITE);
                }
            }
            Item::File { rect, name, ext } => {
                let r = Rect::from_min_max(to_screen(rect.min), to_screen(rect.max));
                if !r.intersects(clip) {
                    continue;
                }
                painter.rect_filled(r, 4.0 * z, mix(tokens.canvas_bg, tokens.text, 0.05));
                painter.rect_stroke(
                    r,
                    4.0 * z,
                    Stroke::new(1.0, tokens.border),
                    egui::StrokeKind::Inside,
                );
                // A page with a folded corner, drawn in code, with the extension on it.
                let icon = Rect::from_min_size(
                    r.min + egui::vec2(8.0, 6.0) * z,
                    egui::vec2(26.0, 32.0) * z,
                );
                painter.rect_stroke(
                    icon,
                    2.0 * z,
                    Stroke::new(1.2, tokens.accent),
                    egui::StrokeKind::Inside,
                );
                let fold = 7.0 * z;
                painter.line_segment(
                    [
                        icon.right_top() - egui::vec2(fold, 0.0),
                        icon.right_top() + egui::vec2(0.0, fold),
                    ],
                    Stroke::new(1.2, tokens.accent),
                );
                if !ext.is_empty() {
                    painter.text(
                        icon.center() + egui::vec2(0.0, 5.0 * z),
                        egui::Align2::CENTER_CENTER,
                        ext,
                        FontId::proportional(7.5 * z),
                        tokens.accent,
                    );
                }
                let text_at = Pos2::new(icon.max.x + 8.0 * z, r.center().y - name.size().y / 2.0);
                painter.galley(text_at, name.clone(), tokens.text);
            }
            Item::Tag { rect, mark } => {
                let r = Rect::from_min_max(to_screen(rect.min), to_screen(rect.max));
                if r.intersects(clip) {
                    crate::icons::paint_tag(painter, r, mark.icon, rgb_color(mark.color));
                }
            }
            Item::Check { rect, checked } => {
                let r = Rect::from_min_max(to_screen(rect.min), to_screen(rect.max));
                if !r.intersects(clip) {
                    continue;
                }
                let stroke = Stroke::new(1.2, tokens.text);
                painter.rect_stroke(r, 2.0 * z, stroke, egui::StrokeKind::Inside);
                if *checked {
                    let w = r.width();
                    let tick = [
                        r.min + egui::vec2(w * 0.22, w * 0.52),
                        r.min + egui::vec2(w * 0.42, w * 0.72),
                        r.min + egui::vec2(w * 0.78, w * 0.28),
                    ];
                    painter.add(egui::Shape::line(
                        tick.to_vec(),
                        Stroke::new(1.6, tokens.accent),
                    ));
                }
            }
        }
    }
}

/// The color of a page link's text.
fn link_color(status: &LinkStatus, tokens: &ThemeTokens) -> Color32 {
    match status {
        // A link to a page that does not exist yet reads a little quieter.
        LinkStatus::Missing => mix(tokens.accent, tokens.text_muted, 0.4),
        LinkStatus::Found | LinkStatus::Ambiguous(_) | LinkStatus::Url => tokens.accent,
    }
}

/// Underline ambiguous links with dots and missing links with dashes. (A link to one page
/// keeps the ordinary solid underline of its text.)
fn paint_link_marks(painter: &Painter, map: PageToScreen, flow: &Flow, tokens: &ThemeTokens) {
    let clip = painter.clip_rect();
    let z = map.zoom.max(0.5);
    for unit in &flow.units {
        for link in &unit.links {
            let (dash, gap) = match link.status {
                LinkStatus::Found | LinkStatus::Url => continue,
                LinkStatus::Ambiguous(_) => (1.2 * z, 2.4 * z),
                LinkStatus::Missing => (5.0 * z, 3.0 * z),
            };
            let stroke = Stroke::new(1.0, link_color(&link.status, tokens));
            for rect in &link.rects {
                let r = Rect::from_min_max(
                    map.pos(Vec2::new(rect.min.x, rect.min.y)),
                    map.pos(Vec2::new(rect.max.x, rect.max.y)),
                );
                if !r.intersects(clip) {
                    continue;
                }
                // Near the bottom of the row, where a text underline sits.
                let y = r.max.y - r.height() * 0.14;
                let mut x = r.min.x;
                while x < r.max.x {
                    let end = (x + dash).min(r.max.x);
                    painter.line_segment([Pos2::new(x, y), Pos2::new(end, y)], stroke);
                    x = end + gap;
                }
            }
        }
    }
}

impl Flow {
    /// The page link under page position `at`, if there is one.
    pub(super) fn link_at(&self, at: Pos2) -> Option<&LinkSpan> {
        self.units
            .iter()
            .flat_map(|unit| unit.links.iter())
            .find(|link| link.rects.iter().any(|r| r.contains(at)))
    }
}

/// 0xRRGGBB as an opaque color.
fn rgb_color(rgb: u32) -> Color32 {
    Color32::from_rgb(
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
    )
}

/// The egui alignment for a paragraph alignment.
fn egui_align(align: Align) -> egui::Align {
    match align {
        Align::Center => egui::Align::Center,
        Align::Right => egui::Align::Max,
        Align::Left | Align::None => egui::Align::Min,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::pictures::NoPictures;
    use crate::themes::{Preset, ThemeTokens};

    fn with_painter<R>(f: impl FnOnce(&Painter) -> R) -> R {
        let ctx = egui::Context::default();
        let mut out = None;
        let mut f = Some(f);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(f) = f.take() {
                out = Some(f(ui.painter()));
            }
        });
        output.textures_delta.clear();
        out.expect("ran once")
    }

    fn tokens() -> ThemeTokens {
        ThemeTokens::for_variant(Preset::M365, false)
    }

    /// Lay out `text` with every container in the flow, and the caret where `cursor` says.
    pub(in crate::canvas) fn lay(
        painter: &Painter,
        text: &str,
        zoom: f32,
        tokens: &ThemeTokens,
        cursor: Option<TextCursor>,
    ) -> Flow {
        let doc = notecraft_markdown::parse(text);
        let runs = notecraft_markdown::split_containers(text, &doc);
        let geometry: Vec<Container> = runs.iter().map(|r| Container::flow(&r.id)).collect();
        let input = Input {
            text,
            doc: &doc,
            runs: &runs,
            geometry: &geometry,
            cursor,
            preedit: "",
            objects: &[],
            links: None,
            tags: None,
        };
        layout(painter, &input, zoom, tokens, &mut NoPictures)
    }

    /// Every picture is 400 by 200, with a drag preview for the second one.
    struct Fixed;

    impl PictureSource for Fixed {
        fn picture(&mut self, _link: &str) -> Shown {
            Shown::Ready {
                texture: egui::TextureId::default(),
                width: 400.0,
                height: 200.0,
            }
        }

        fn preview_width(&self, _link: &str, nth: usize) -> Option<f32> {
            (nth == 1).then_some(100.0)
        }
    }

    /// Lay out `text` with placed `objects` and the `Fixed` pictures; `Fixed2` drags the
    /// first picture to (50, 700).
    fn lay_placed(text: &str, objects: &[PlacedObject], dragged: bool) -> Flow {
        struct Dragged;
        impl PictureSource for Dragged {
            fn picture(&mut self, _link: &str) -> Shown {
                Fixed.picture("")
            }
            fn preview_pos(&self, kind: ObjectKind, _link: &str, nth: usize) -> Option<Vec2> {
                (kind == ObjectKind::Picture && nth == 0).then(|| Vec2::new(50.0, 700.0))
            }
        }
        let tokens = tokens();
        with_painter(|painter| {
            let doc = notecraft_markdown::parse(text);
            let runs = notecraft_markdown::split_containers(text, &doc);
            let geometry: Vec<Container> = runs.iter().map(|r| Container::flow(&r.id)).collect();
            let input = Input {
                text,
                doc: &doc,
                runs: &runs,
                geometry: &geometry,
                cursor: None,
                preedit: "",
                objects,
                links: None,
                tags: None,
            };
            if dragged {
                layout(painter, &input, 1.0, &tokens, &mut Dragged)
            } else {
                layout(painter, &input, 1.0, &tokens, &mut Fixed)
            }
        })
    }

    fn placed(kind: ObjectKind, src: &str, nth: usize, x: f32, y: f32) -> PlacedObject {
        PlacedObject {
            id: format!("o{nth}"),
            kind,
            src: src.to_owned(),
            nth,
            pos: Vec2::new(x, y),
        }
    }

    #[test]
    fn a_placed_picture_and_file_sit_at_their_place_and_take_no_room_in_the_text() {
        let text = "intro\n\n![a](x.png)\n\n[Doc](d.pdf)\n\nafter\n";
        let flowing = lay_placed(text, &[], false);
        let objects = [
            placed(ObjectKind::Picture, "x.png", 0, 900.0, 1500.0),
            placed(ObjectKind::File, "d.pdf", 0, 300.0, 40.0),
        ];
        let free = lay_placed(text, &objects, false);
        let hit = free.picture_hits.first().expect("picture");
        assert!(hit.placed && hit.rect.min == Pos2::new(900.0, 1500.0));
        assert_eq!((hit.rect.width(), hit.rect.height()), (400.0, 200.0));
        let file = free.files.first().expect("file");
        assert!(file.placed && file.rect.min == Pos2::new(300.0, 40.0));
        // The text below no longer waits for them, and the page reaches the far picture.
        let after = |f: &Flow| f.blocks.last().map(|b| b.rect.min.y).unwrap_or_default();
        assert!(after(&free) < after(&flowing) - 200.0);
        assert!(free.height >= 1700.0 && free.width >= 1300.0);
        // A picture past the column is not squeezed into it.
        assert_eq!(hit.max_width, PLACED_MAX_WIDTH);
        // Another file link with the same name is not placed.
        let other = lay_placed(
            text,
            &[placed(ObjectKind::File, "z.pdf", 0, 1.0, 1.0)],
            false,
        );
        assert!(!other.files[0].placed);
        // The second copy of a link is placed only when its own number says so.
        let two = "![a](x.png)\n\n![a](x.png)\n";
        let second = lay_placed(
            two,
            &[placed(ObjectKind::Picture, "x.png", 1, 500.0, 600.0)],
            false,
        );
        assert!(!second.picture_hits[0].placed && second.picture_hits[1].placed);
    }

    #[test]
    fn a_dragged_picture_follows_the_pointer_even_when_it_has_no_place_yet() {
        let text = "![a](x.png)\n\nafter\n";
        let flow = lay_placed(text, &[], true);
        let hit = flow.picture_hits.first().expect("picture");
        assert!(hit.placed);
        assert_eq!(hit.rect.min, Pos2::new(50.0, 700.0));
    }

    #[test]
    fn a_picture_shows_at_its_saved_width_and_keeps_its_proportions() {
        let tokens = tokens();
        let text = "![a](x.png)\n\n![b](x.png)<!-- notecraft:width=100 -->\n\n![c](y.png)<!-- notecraft:width=300 -->\n\n![d](z.png)<!-- notecraft:width=4000 -->\n";
        let hits = with_painter(|painter| {
            let doc = notecraft_markdown::parse(text);
            let runs = notecraft_markdown::split_containers(text, &doc);
            let geometry: Vec<Container> = runs.iter().map(|r| Container::flow(&r.id)).collect();
            let input = Input {
                text,
                doc: &doc,
                runs: &runs,
                geometry: &geometry,
                cursor: None,
                preedit: "",
                objects: &[],
                links: None,
                tags: None,
            };
            layout(painter, &input, 1.0, &tokens, &mut Fixed).picture_hits
        });
        let sizes: Vec<(usize, f32, f32)> = hits
            .iter()
            .map(|h| (h.nth, h.rect.width(), h.rect.height()))
            .collect();
        // The second x.png is previewed at 100; y.png is saved at 300; z.png is cut to the
        // column. Heights follow the 2:1 proportions.
        assert_eq!(sizes[0], (0, 400.0, 200.0));
        assert_eq!(sizes[1], (1, 100.0, 50.0));
        assert_eq!(sizes[2], (0, 300.0, 150.0));
        assert_eq!(sizes[3].0, 0);
        assert!(sizes[3].1 <= COLUMN_WIDTH + 0.5 && (sizes[3].1 / sizes[3].2 - 2.0).abs() < 0.01);
    }

    #[test]
    fn flow_grows_with_content_and_shows_every_block() {
        let tokens = tokens();
        let long = "Paragraph of words.\n\n".repeat(60);
        let (h_short, h_long, texts) = with_painter(|painter| {
            let short = lay(painter, "Hello", 1.0, &tokens, None);
            let long = lay(painter, &long, 1.0, &tokens, None);
            let texts = long
                .items
                .iter()
                .filter(|i| matches!(i, Item::Text { .. }))
                .count();
            (short.height, long.height, texts)
        });
        assert!(h_long > h_short + 500.0);
        assert_eq!(texts, 60);
    }

    #[test]
    fn welcome_page_lays_out_every_block_kind() {
        let tokens = tokens();
        let flow = with_painter(|painter| {
            lay(
                painter,
                notecraft_engine::mock::WELCOME_SOURCE,
                1.0,
                &tokens,
                None,
            )
        });
        let has = |f: fn(&Item) -> bool| flow.items.iter().any(f);
        assert!(has(|i| matches!(i, Item::Text { .. })));
        assert!(has(|i| matches!(i, Item::Check { checked: true, .. })));
        assert!(has(|i| matches!(i, Item::Check { checked: false, .. })));
        assert!(has(|i| matches!(i, Item::Dot { .. })));
        assert!(has(|i| matches!(i, Item::Fill { .. })));
        assert!(has(|i| matches!(i, Item::Line { .. })));
        let text: String = flow
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text { galley, .. } => Some(galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        for word in [
            "Welcome to NoteCraft",
            "plain markdown",
            "Add a page",
            "Pick a section",
            "Reading comes first",
            "cargo xtask ci",
        ] {
            assert!(text.contains(word), "missing {word}");
        }
    }

    #[test]
    fn a_gfm_table_draws_its_cells_and_grid() {
        let tokens = tokens();
        let flow = with_painter(|painter| {
            lay(
                painter,
                "| Name | Qty |\n|---|---:|\n| Pen | 3 |\n| Ink | 12 |\n",
                1.0,
                &tokens,
                None,
            )
        });
        let cells: Vec<String> = flow
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text { galley, .. } => Some(galley.text().to_owned()),
                _ => None,
            })
            .collect();
        for word in ["Name", "Qty", "Pen", "3", "Ink", "12"] {
            assert!(cells.iter().any(|c| c == word), "missing cell {word}");
        }
        assert!(flow.items.iter().any(|i| matches!(i, Item::Line { .. })));
    }

    #[test]
    fn formatted_runs_and_alignment_lay_out() {
        let tokens = tokens();
        let plain = with_painter(|p| lay(p, "word\n", 1.0, &tokens, None));
        let styled = with_painter(|p| {
            lay(
                p,
                "<!-- notecraft:align=center -->\n<u>a</u> <sup>b</sup> ==c== <span style=\"color:#FF0000\"><span style=\"font-size:22pt\">d</span></span>\n",
                1.0,
                &tokens,
                None,
            )
        });
        assert!(plain.height.is_finite() && styled.height.is_finite());
        let texts = styled
            .items
            .iter()
            .filter(|i| matches!(i, Item::Text { .. }))
            .count();
        assert_eq!(texts, 1, "the alignment comment draws nothing of its own");
    }

    #[test]
    fn the_color_under_a_point_is_the_text_color_or_none() {
        let tokens = tokens();
        let automatic = Color32::from_rgb(1, 2, 3);
        let plain = with_painter(|p| lay(p, "word\n", 1.0, &tokens, None));
        let red = with_painter(|p| {
            lay(
                p,
                "<span style=\"color:#FF0000\">word</span>\n",
                1.0,
                &tokens,
                None,
            )
        });
        let origin = |flow: &Flow| {
            flow.items.iter().find_map(|item| match item {
                Item::Text { pos, .. } => Some(*pos),
                _ => None,
            })
        };
        for (flow, expected) in [(&plain, tokens.text), (&red, Color32::from_rgb(255, 0, 0))] {
            let pos = origin(flow).expect("a text item");
            let on = Vec2::new(pos.x + 4.0, pos.y + 6.0);
            assert_eq!(flow.text_color_at(on, automatic), Some(expected));
            // Past the end of the word, and above the page, is bare paper.
            let beside = Vec2::new(pos.x + 400.0, pos.y + 6.0);
            assert_eq!(flow.text_color_at(beside, automatic), None);
            assert_eq!(flow.text_color_at(Vec2::new(-50.0, -50.0), automatic), None);
        }
    }

    #[test]
    fn hostile_pages_lay_out_without_panicking() {
        let tokens = tokens();
        let deep = format!("{}x", "> ".repeat(3000));
        let wide = format!("{}\n{}\n", "|a".repeat(500), "|-".repeat(500));
        let markers = "<!-- notecraft:container id=c1 -->\n".repeat(200);
        with_painter(|painter| {
            for text in [deep.as_str(), wide.as_str(), "", markers.as_str()] {
                for zoom in [0.1, 1.0, 4.0, f32::NAN, 0.0] {
                    for cursor in [None, Some(TextCursor::caret(text.len() / 2))] {
                        let flow = lay(painter, text, zoom, &tokens, cursor);
                        assert!(flow.height.is_finite());
                    }
                }
            }
        });
    }

    const FIND_PAGE: &str = "# Find me

1. first find
2. second

- bullet FIND

> quoted find

```
code find
```

| a | Find |
|---|---|
| x | y find |

<!-- notecraft:align=center -->
Centered find

Before ![find alt](a.png) after find

[find.txt](files/find.txt)

<!-- notecraft:container id=c1 -->
In the second find container
";

    #[test]
    fn the_laid_out_text_pieces_are_the_ones_the_engine_searches() {
        let tokens = tokens();
        with_painter(|painter| {
            let flow = lay(painter, FIND_PAGE, 1.0, &tokens, None);
            let doc = notecraft_markdown::parse(FIND_PAGE);
            let runs = notecraft_markdown::split_containers(FIND_PAGE, &doc);
            let units = notecraft_engine::find::page_units(&doc, &runs);
            let laid: Vec<&str> = flow
                .units
                .iter()
                .map(|u| u.galley.job.text.as_str())
                .collect();
            assert_eq!(laid, units, "layout and engine disagree");
            for query in [
                "find",
                "FIND",
                "e",
                "x",
                "nothing here",
                "second find container",
            ] {
                let engine = notecraft_engine::find::find_in_units(&units, query).len();
                assert_eq!(flow.find_rects(query).len(), engine, "{query}");
            }
            assert!(flow.find_rects("find").len() >= 9);
            assert!(flow.find_rects("").is_empty());
        });
    }

    #[test]
    fn a_match_that_wraps_covers_one_rectangle_per_row() {
        let tokens = tokens();
        let text = "word ".repeat(200);
        with_painter(|painter| {
            let flow = lay(painter, &text, 1.0, &tokens, None);
            // 200 characters: longer than a row, and under the query limit.
            let whole = flow.find_rects(&"word ".repeat(40));
            assert_eq!(whole.len(), 4);
            let rects = whole.first().expect("a match");
            assert!(rects.len() >= 2, "{rects:?}");
            assert!(rects.iter().all(|r| r.width() > 0.0 && r.height() > 0.0));
            let one = flow.find_rects("word");
            assert_eq!(one.len(), 200);
            // Matches go down the page in order.
            let tops: Vec<f32> = one
                .iter()
                .filter_map(|m| m.first())
                .map(|r| r.min.y)
                .collect();
            assert!(tops.windows(2).all(|w| w[0] <= w[1]));
        });
    }

    #[test]
    fn a_zoomed_page_gives_matches_in_page_units() {
        let tokens = tokens();
        with_painter(|painter| {
            let at_100 = lay(
                painter,
                "Hello find here
",
                1.0,
                &tokens,
                None,
            )
            .find_rects("find");
            let at_200 = lay(
                painter,
                "Hello find here
",
                2.0,
                &tokens,
                None,
            )
            .find_rects("find");
            let (a, b) = (at_100[0][0], at_200[0][0]);
            assert!((a.min.x - b.min.x).abs() < 1.5 && (a.width() - b.width()).abs() < 1.5);
        });
    }

    #[test]
    fn the_caret_block_is_shown_as_raw_markdown_and_the_rest_is_styled() {
        let tokens = tokens();
        let text = "# Title\n\nSome **bold** words.\n\nLast one.\n";
        let at = text.find("Some").expect("para") + 3;
        with_painter(|painter| {
            let flow = lay(painter, text, 1.0, &tokens, Some(TextCursor::caret(at)));
            assert_eq!(flow.raws.len(), 1);
            let raw = flow.raws.first().expect("raw");
            assert_eq!(raw.text, "Some **bold** words.");
            // The other two blocks stay styled blocks.
            assert_eq!(flow.blocks.len(), 2);
            assert!(flow.caret.is_some());
            let caret = flow.caret.expect("caret");
            assert!(raw.rect().expand(2.0).contains(caret.center()));
            // Without a caret nothing is raw.
            let flow = lay(painter, text, 1.0, &tokens, None);
            assert!(flow.raws.is_empty() && flow.caret.is_none());
            assert_eq!(flow.blocks.len(), 3);
        });
    }

    /// Lay out `text` with the default tag gallery and the caret where `cursor` says.
    fn lay_tagged(painter: &Painter, text: &str, cursor: Option<TextCursor>) -> Flow {
        let doc = notecraft_markdown::parse(text);
        let runs = notecraft_markdown::split_containers(text, &doc);
        let geometry: Vec<Container> = runs.iter().map(|r| Container::flow(&r.id)).collect();
        let set = notecraft_markdown::TagSet::default();
        let items = notecraft_markdown::tags::tagged_items(text, &doc);
        let input = Input {
            text,
            doc: &doc,
            runs: &runs,
            geometry: &geometry,
            cursor,
            preedit: "",
            objects: &[],
            links: None,
            tags: Some(TagInput {
                set: &set,
                items: &items,
            }),
        };
        layout(painter, &input, 1.0, &tokens(), &mut NoPictures)
    }

    fn tag_icons(flow: &Flow) -> Vec<notecraft_markdown::TagIcon> {
        flow.items
            .iter()
            .filter_map(|item| match item {
                Item::Tag { mark, .. } => Some(mark.icon),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn tagged_paragraphs_draw_icons_and_untagged_ones_do_not() {
        let text =
            "#important #question Call Ada\n\nPlain\n\n- #idea listed\n\n#highlight Marked\n";
        with_painter(|painter| {
            let flow = lay_tagged(painter, text, None);
            use notecraft_markdown::TagIcon::{Bulb, Question, Star};
            assert_eq!(tag_icons(&flow), [Star, Question, Bulb]);
            // The first icons hang in the margin, left of the text column.
            let first = flow
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Tag { rect, .. } => Some(*rect),
                    _ => None,
                })
                .expect("icon");
            assert!(first.max.x <= LEFT && first.min.x >= 2.0, "{first:?}");
            // A list item keeps its icon inline, right of the bullet.
            let rects: Vec<Rect> = flow
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Tag { rect, .. } => Some(*rect),
                    _ => None,
                })
                .collect();
            assert!(rects[2].min.x > LEFT, "{:?}", rects[2]);
            // The tag names are not in the shown text.
            let shown: String = flow
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Text { galley, .. } => Some(galley.job.text.clone()),
                    _ => None,
                })
                .collect();
            assert!(!shown.contains('#'), "{shown}");
            assert!(shown.contains("Call Ada") && shown.contains("Marked"));
        });
    }

    #[test]
    fn the_paragraph_with_the_caret_shows_its_tags_as_text() {
        let text = "#important Call Ada\n\n#question Other\n";
        with_painter(|painter| {
            let flow = lay_tagged(painter, text, Some(TextCursor::caret(5)));
            assert_eq!(flow.raws.len(), 1);
            assert_eq!(flow.raws[0].text, "#important Call Ada");
            assert_eq!(tag_icons(&flow), [notecraft_markdown::TagIcon::Question]);
        });
    }

    #[test]
    fn a_caret_on_a_new_blank_line_gets_its_own_raw_row() {
        let tokens = tokens();
        let text = "Hello\n\n";
        with_painter(|painter| {
            let flow = lay(painter, text, 1.0, &tokens, Some(TextCursor::caret(6)));
            assert_eq!(flow.blocks.len(), 1);
            assert_eq!(flow.raws.len(), 1);
            let raw = flow.raws.first().expect("raw");
            assert!(raw.span.start >= 6 && raw.text.trim().is_empty());
            let block = flow.blocks.first().expect("block");
            // The empty row sits below the paragraph.
            assert!(raw.pos.y > block.rect.min.y);
        });
    }

    #[test]
    fn selection_across_blocks_is_one_raw_region_with_highlights() {
        let tokens = tokens();
        let text = "one\n\ntwo\n\nthree\n";
        with_painter(|painter| {
            let cursor = TextCursor {
                anchor: 1,
                head: 12,
            };
            let flow = lay(painter, text, 1.0, &tokens, Some(cursor));
            assert_eq!(flow.raws.len(), 1);
            let fills = flow
                .items
                .iter()
                .filter(|i| matches!(i, Item::Fill { .. }))
                .count();
            assert!(fills >= 3, "one highlight per row, got {fills}");
        });
    }

    #[test]
    fn containers_are_placed_and_the_flow_skips_positioned_ones() {
        let tokens = tokens();
        let text = "first\n\n<!-- notecraft:container id=c1 -->\nsecond\n\n<!-- notecraft:container id=c2 -->\nthird\n";
        with_painter(|painter| {
            let doc = notecraft_markdown::parse(text);
            let runs = notecraft_markdown::split_containers(text, &doc);
            assert_eq!(runs.len(), 3);
            let geometry = vec![
                Container::flow("c0"),
                Container::at("c1", Vec2::new(500.0, 300.0), 200.0),
                Container::flow("c2"),
            ];
            let input = Input {
                text,
                doc: &doc,
                runs: &runs,
                geometry: &geometry,
                cursor: None,
                preedit: "",
                objects: &[],
                links: None,
                tags: None,
            };
            let flow = layout(painter, &input, 1.0, &tokens, &mut NoPictures);
            let rect = |i: usize| flow.containers.get(i).expect("box").rect;
            assert_eq!(rect(1).min, Pos2::new(500.0, 300.0));
            assert_eq!(rect(1).width(), 200.0);
            // c2 follows c0 in the flow, not c1.
            assert_eq!(rect(2).min.x, LEFT);
            assert!(rect(2).min.y > rect(0).max.y && rect(2).min.y < 300.0);
            assert!(flow.width >= 500.0 + 200.0);
        });
    }

    #[test]
    fn the_flow_reaches_a_container_placed_far_right_and_down() {
        let tokens = tokens();
        let text = "<!-- notecraft:container id=c1 -->\nfar away\n";
        with_painter(|painter| {
            let doc = notecraft_markdown::parse(text);
            let runs = notecraft_markdown::split_containers(text, &doc);
            let geometry = vec![Container::at("c1", Vec2::new(3000.0, 4000.0), 240.0)];
            let input = Input {
                text,
                doc: &doc,
                runs: &runs,
                geometry: &geometry,
                cursor: None,
                preedit: "",
                objects: &[],
                links: None,
                tags: None,
            };
            let flow = layout(painter, &input, 1.0, &tokens, &mut NoPictures);
            assert!(flow.width >= 3240.0, "width {}", flow.width);
            assert!(flow.height >= 4000.0, "height {}", flow.height);
        });
    }

    #[test]
    fn a_blank_implicit_container_is_laid_out_only_while_the_caret_is_in_it() {
        let tokens = tokens();
        with_painter(|painter| {
            let none = lay(painter, "", 1.0, &tokens, None);
            assert!(none.containers.is_empty());
            assert!(none.caret.is_none());
            let with = lay(painter, "", 1.0, &tokens, Some(TextCursor::caret(0)));
            assert_eq!(with.containers.len(), 1);
            assert!(with.caret.is_some());
            // Text makes it a container as before, with or without the caret.
            let text = lay(painter, "a\n", 1.0, &tokens, None);
            assert_eq!(text.containers.len(), 1);
        });
    }

    #[test]
    fn an_empty_container_still_has_room_for_the_caret() {
        let tokens = tokens();
        let text = "a\n\n<!-- notecraft:container id=c1 -->\n";
        with_painter(|painter| {
            let at = text.len();
            let flow = lay(painter, text, 1.0, &tokens, Some(TextCursor::caret(at)));
            let empty = flow.containers.get(1).expect("c1");
            assert!(empty.rect.height() >= BODY_SIZE);
            assert!(flow.caret.is_some());
        });
    }

    #[test]
    fn an_ime_composition_shows_at_the_caret_without_touching_the_text() {
        let tokens = tokens();
        let text = "ab";
        with_painter(|painter| {
            let doc = notecraft_markdown::parse(text);
            let runs = notecraft_markdown::split_containers(text, &doc);
            let geometry = vec![Container::flow("c0")];
            let input = Input {
                text,
                doc: &doc,
                runs: &runs,
                geometry: &geometry,
                cursor: Some(TextCursor::caret(1)),
                preedit: "\u{4e2d}\u{6587}",
                objects: &[],
                links: None,
                tags: None,
            };
            let flow = layout(painter, &input, 1.0, &tokens, &mut NoPictures);
            let raw = flow.raws.first().expect("raw");
            assert_eq!(raw.text, "ab");
            assert_eq!(raw.galley.text(), "a\u{4e2d}\u{6587}b");
            assert_eq!(raw.preedit, Some((1, 2)));
            // Clicks map back to page offsets around the composition.
            let right_of_b = raw.rect().right_center() + egui::vec2(20.0, 0.0);
            assert_eq!(raw.offset_at(right_of_b), 2);
            let left = raw.rect().left_center() - egui::vec2(20.0, 0.0);
            assert_eq!(raw.offset_at(left), 0);
        });
    }

    #[test]
    fn vertical_moves_leave_the_region_at_its_first_and_last_row() {
        let tokens = tokens();
        let text = "one\ntwo\nthree";
        with_painter(|painter| {
            let flow = lay(painter, text, 1.0, &tokens, Some(TextCursor::caret(5)));
            let raw = flow.raws.first().expect("raw");
            let (up, _) = raw.vertical(5, false, None).expect("row above");
            assert!(up < 4);
            assert!(raw.vertical(0, false, None).is_none());
            assert!(raw.vertical(text.len(), true, None).is_none());
            let (down, _) = raw.vertical(1, true, None).expect("row below");
            assert!((4..8).contains(&down));
            assert_eq!(raw.row_edge(5, false), 4);
            assert_eq!(raw.row_edge(5, true), 7);
        });
    }

    /// Run `f` once the fonts are loaded; with `bold` the bold family is registered (backed by
    /// egui's own fonts, which is enough to test which family text is laid out with).
    fn with_bold_painter<R>(bold: bool, f: impl FnOnce(&Painter) -> R) -> R {
        let ctx = egui::Context::default();
        let mut definitions = egui::FontDefinitions::default();
        if bold {
            let names = definitions.families[&FontFamily::Proportional].clone();
            definitions
                .families
                .insert(crate::themes::bold_family(), names);
        }
        ctx.set_fonts(definitions);
        // The fonts take effect at the start of the next frame.
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let mut out = None;
        let mut f = Some(f);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(f) = f.take() {
                out = Some(f(ui.painter()));
            }
        });
        output.textures_delta.clear();
        out.expect("ran once")
    }

    /// The text items of a flow: whether each is overstruck, and the families of its runs.
    fn text_items(flow: &Flow) -> Vec<(bool, Vec<FontFamily>)> {
        flow.items
            .iter()
            .filter_map(|item| match item {
                Item::Text { galley, bold, .. } => Some((
                    bold.is_some(),
                    galley
                        .job
                        .sections
                        .iter()
                        .map(|s| s.format.font_id.family.clone())
                        .collect(),
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_bold_run_lays_out_with_the_bold_family_when_it_is_loaded() {
        let tokens = tokens();
        let text = "plain **loud** plain\n\n# Heading\n\n| a |\n|---|\n| b |\n";
        with_bold_painter(true, |painter| {
            let flow = lay(painter, text, 1.0, &tokens, None);
            let items = text_items(&flow);
            assert!(!items.is_empty());
            let bold = crate::themes::bold_family();
            // Real bold: nothing is drawn twice.
            assert!(items.iter().all(|(overstruck, _)| !overstruck));
            let paragraph = &items[0].1;
            assert_eq!(paragraph.len(), 3);
            assert_eq!(paragraph[0], FontFamily::Proportional);
            assert_eq!(paragraph[1], bold);
            assert_eq!(paragraph[2], FontFamily::Proportional);
            // Headings and table header cells use it too.
            assert!(items.iter().filter(|(_, f)| f.contains(&bold)).count() >= 3);
        });
    }

    #[test]
    fn bold_falls_back_to_overstriking_without_a_bold_face() {
        let tokens = tokens();
        let text = "plain **loud** plain\n\n# Heading\n";
        with_bold_painter(false, |painter| {
            let flow = lay(painter, text, 1.0, &tokens, None);
            let items = text_items(&flow);
            assert_eq!(items.len(), 2);
            assert!(items.iter().all(|(overstruck, _)| *overstruck));
            let bold = crate::themes::bold_family();
            assert!(items.iter().all(|(_, f)| !f.contains(&bold)));
        });
    }

    #[test]
    fn bold_code_stays_overstruck_and_monospace_with_a_bold_face() {
        let tokens = tokens();
        with_bold_painter(true, |painter| {
            let flow = lay(painter, "**`code`**\n", 1.0, &tokens, None);
            let items = text_items(&flow);
            assert_eq!(items.len(), 1);
            assert!(items[0].0);
            assert_eq!(items[0].1, vec![FontFamily::Monospace]);
        });
    }

    /// Lay out `text` as the page at `from`, with page links resolved against `index`.
    fn lay_links(painter: &Painter, text: &str, index: &LinkIndex, from: &str) -> Flow {
        let tokens = tokens();
        let doc = notecraft_markdown::parse(text);
        let runs = notecraft_markdown::split_containers(text, &doc);
        let geometry: Vec<Container> = runs.iter().map(|r| Container::flow(&r.id)).collect();
        let input = Input {
            text,
            doc: &doc,
            runs: &runs,
            geometry: &geometry,
            cursor: None,
            preedit: "",
            objects: &[],
            links: Some(LinkContext { index, from }),
            tags: None,
        };
        layout(painter, &input, 1.0, &tokens, &mut NoPictures)
    }

    fn link_pages() -> LinkIndex {
        use notecraft_markdown::LinkPage;
        LinkIndex::new(vec![
            LinkPage::new("nb/S/A.md", "S/A.md"),
            LinkPage::new("nb/S/Plan.md", "S/Plan.md"),
            LinkPage::new("nb/S/Dup.md", "S/Dup.md"),
            LinkPage::new("nb/T/Dup.md", "T/Dup.md"),
        ])
    }

    fn link_statuses(flow: &Flow) -> Vec<(String, LinkStatus)> {
        flow.units
            .iter()
            .flat_map(|unit| unit.links.iter())
            .map(|link| (link.target.clone(), link.status.clone()))
            .collect()
    }

    #[test]
    fn page_links_are_found_ambiguous_or_missing() {
        let index = link_pages();
        with_painter(|painter| {
            let text = "[[Plan]] and [[Dup]] and [[Nope]] and [[Plan|shown]]\n";
            let flow = lay_links(painter, text, &index, "Z/A.md");
            assert_eq!(
                link_statuses(&flow),
                [
                    ("Plan".to_owned(), LinkStatus::Found),
                    (
                        "Dup".to_owned(),
                        LinkStatus::Ambiguous(vec!["S/Dup".to_owned(), "T/Dup".to_owned()])
                    ),
                    ("Nope".to_owned(), LinkStatus::Missing),
                    ("Plan".to_owned(), LinkStatus::Found),
                ]
            );
        });
    }

    #[test]
    fn a_link_is_found_by_its_position_and_the_text_around_it_is_not() {
        let index = link_pages();
        with_painter(|painter| {
            let flow = lay_links(painter, "Go to [[Nope]] now\n", &index, "S/A.md");
            let at = super::super::links::first_link_point(&flow, "Nope").expect("a link");
            let hit = flow.link_at(Pos2::new(at.x, at.y)).expect("hit");
            assert_eq!(hit.target, "Nope");
            assert_eq!(hit.status, LinkStatus::Missing);
            // The word before the link, and the empty space below the text, are not links.
            assert!(flow.link_at(Pos2::new(LEFT + 2.0, TOP + 8.0)).is_none());
            assert!(flow.link_at(Pos2::new(LEFT + 2.0, TOP + 400.0)).is_none());
        });
    }

    #[test]
    fn links_in_table_cells_and_lists_are_found_too() {
        let index = link_pages();
        with_painter(|painter| {
            let text = "- item [[Plan]]\n\n| a | b |\n|---|---|\n| [[Nope]] | x |\n";
            let flow = lay_links(painter, text, &index, "S/A.md");
            let targets: Vec<String> = link_statuses(&flow).into_iter().map(|(t, _)| t).collect();
            assert_eq!(targets, ["Plan", "Nope"]);
        });
    }

    #[test]
    fn without_a_resolver_every_link_looks_found() {
        let tokens = tokens();
        with_painter(|painter| {
            let flow = lay(painter, "[[Whatever]]\n", 1.0, &tokens, None);
            assert_eq!(
                link_statuses(&flow),
                [("Whatever".to_owned(), LinkStatus::Found)]
            );
        });
    }
}
