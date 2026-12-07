//! Lay out one page for PDF from the same model the canvas uses (docs/printing.md section 3):
//! the title area, the containers (flow or placed), headings, paragraphs, lists, tables,
//! code, quotes, rules, pictures, file attachments, equations, note tags, and ink.
//!
//! The geometry follows the egui front end's flow layout (`canvas/flow.rs`): the same margins,
//! sizes, and spacing, in page units (96 per inch), so a page prints the way it looks. The
//! result is a [`Laid`] display list; `paginate` cuts it and `write` draws it.
//!
//! Shapes (PR 3.1) become [`super::display::ShapeDraw`] values from the canvas's own geometry
//! (`super::shapes`), drawn after the text and before the ink, as on the canvas.

use std::cell::Cell as StdCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use notecraft_canvas::math as math_draw;
use notecraft_canvas::paper::PaperSize;
use notecraft_markdown::tags::{tagged_items, TaggedItem};
use notecraft_markdown::{
    objects, parse, split_containers, Align, Block, BlockKind, Cell, ContainerRun, Document,
    LinkIndex, ListItem, ListKind, Math, Resolved, Run, Span, Table, TagSet,
};
use notecraft_model::{Container, ObjectKind, PlacedObject};

use super::display::{mix, palette, Bitmap, FileRef, Item, Laid, LinkTarget, Rect, Rgb};
use super::fonts::FaceSet;
use super::model::{PdfOptions, PdfPage, PictureSource, MAX_ORIGINAL_BYTES};
use super::tags::{self, TagInput};
use super::text::Spec;

/// Left edge of the text column (matches the title area).
pub const LEFT: f32 = 48.0;
/// Top of the text: below the title, its line, and the date.
pub const TOP: f32 = 124.0;
/// Body text size: 11 pt.
pub const BODY_SIZE: f32 = 11.0 * 96.0 / 72.0;
/// Indent of nested lists and quotes.
const INDENT: f32 = 24.0;
/// Gap between containers stacked in the flow.
const CONTAINER_GAP: f32 = BODY_SIZE * 0.8;
/// Space between note tag icons.
const TAG_GAP: f32 = 3.0;
/// Most table columns laid out.
const MAX_COLUMNS: usize = 64;
/// Most items made for one page; the rest of a huge page is left out.
const MAX_ITEMS: usize = 400_000;
/// Height of a file attachment box.
const FILE_HEIGHT: f32 = 44.0;
/// Height of a picture that could not be loaded.
const PLACEHOLDER_HEIGHT: f32 = 72.0;
/// Widest a picture or file with a place of its own may be.
const PLACED_MAX_WIDTH: f32 = 4096.0;
/// Size of the em a display formula is typeset with, relative to the body text.
const DISPLAY_SCALE: f32 = 1.2;
/// Bitmap pixels per page unit for formulas (3 gives 288 dots per inch).
const FORMULA_SCALE: f32 = 3.0;
/// Deepest block nesting walked.
const MAX_DEPTH: usize = 32;

/// Title area geometry (matches `canvas/title.rs`).
const TITLE_X: f32 = 48.0;
const TITLE_Y: f32 = 36.0;
const TITLE_SIZE: f32 = 20.0 * 96.0 / 72.0;
const DATE_SIZE: f32 = 10.0 * 96.0 / 72.0;
const MIN_TITLE_LINE: f32 = 4.0 * 96.0;

/// A formula ready to draw.
#[derive(Clone, Debug)]
pub struct Formula {
    pub bitmap: Bitmap,
    /// In page units.
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
}

/// What a layout needs besides the page itself.
pub struct Env<'a> {
    pub tags: &'a TagSet,
    pub links: Option<&'a LinkIndex>,
    pub pictures: &'a dyn PictureSource,
    /// The ids of the pages in this export, which links may jump to.
    pub export_pages: &'a HashSet<String>,
    pub options: &'a PdfOptions,
    /// Picture file bytes the export may still keep as they are (shared by every page).
    pub original_budget: StdCell<usize>,
    /// Full-resolution pictures and textured ink (off for the print preview, which only needs
    /// the layout).
    pub full_quality: bool,
}

/// A loaded picture, shared by every use of its link.
struct Loaded {
    bitmap: Bitmap,
    width: f32,
    height: f32,
}

pub struct Layout<'a> {
    pub(super) env: &'a Env<'a>,
    pub(super) faces: &'a mut FaceSet,
    pub(super) page: &'a PdfPage,
    pub(super) laid: Laid,
    pictures: HashMap<String, Result<Loaded, String>>,
    picture_counts: HashMap<String, usize>,
    file_counts: HashMap<String, usize>,
    formulas: HashMap<(String, bool, u32, Rgb), Option<Formula>>,
    tag_items: Vec<TaggedItem>,
    list_depth: usize,
    pending_align: Option<Align>,
    align: Align,
    /// Who the items being pushed belong to (see [`Laid::owners`]).
    owner: Option<String>,
}

/// Lay out `page`. Never fails: whatever cannot be drawn is left out or drawn as a labeled box.
pub fn lay_page(env: &Env<'_>, faces: &mut FaceSet, page: &PdfPage) -> Laid {
    let doc = parse(&page.text);
    let runs = split_containers(&page.text, &doc);
    let tag_items = tagged_items(&page.text, &doc);
    let mut layout = Layout {
        env,
        faces,
        page,
        laid: Laid::default(),
        pictures: HashMap::new(),
        picture_counts: HashMap::new(),
        file_counts: HashMap::new(),
        formulas: HashMap::new(),
        tag_items,
        list_depth: 0,
        pending_align: None,
        align: Align::None,
        owner: None,
    };
    if env.options.include_title {
        layout.title();
    }
    let geometry: HashMap<&str, &Container> =
        page.containers.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut y_flow = TOP;
    for run in &runs {
        if layout.full() {
            break;
        }
        if run.is_blank_implicit(&page.text) {
            continue;
        }
        let default = Container::flow(&run.id);
        let c = geometry.get(run.id.as_str()).copied().unwrap_or(&default);
        let (x, top) = match c.pos {
            Some(pos) => (pos.x, pos.y),
            None => (LEFT, y_flow),
        };
        let mut y = top;
        layout.set_owner(c.pos.map(|_| run.id.clone()));
        layout.container(&doc, run, x, c.width, &mut y);
        layout.set_owner(None);
        let height = (y - top).max(BODY_SIZE * 1.4);
        if c.pos.is_none() {
            y_flow = top + height + CONTAINER_GAP;
        }
    }
    layout.laid.layers = super::order::layers(page);
    layout.laid.shapes = super::shapes::draw(&page.shapes);
    layout.laid.ink = super::ink::shapes(&page.strokes, env.full_quality);
    layout.laid
}

impl Layout<'_> {
    pub(super) fn full(&self) -> bool {
        self.laid.items.len() >= MAX_ITEMS
    }

    /// From the next item on, items belong to `owner` (`None`: the text that flows).
    fn set_owner(&mut self, owner: Option<String>) {
        if self.owner != owner {
            self.laid
                .owners
                .push((self.laid.items.len(), owner.clone()));
            self.owner = owner;
        }
    }

    /// The id of the placed object `kind`, `link`, `nth`, which the paint order names it by.
    fn placed_id(&self, kind: ObjectKind, link: &str, nth: usize) -> Option<String> {
        self.page
            .objects
            .iter()
            .find(|o: &&PlacedObject| o.is(kind, link, nth))
            .map(|o| o.id.clone())
    }

    fn push(&mut self, item: Item) {
        self.laid.items.push(item);
    }

    fn title(&mut self) {
        let spec = Spec {
            size: TITLE_SIZE,
            bold: false,
            color: palette::TEXT,
            align: Align::None,
            mono: false,
        };
        let title = self.page.title.trim();
        let mut bottom = TITLE_Y + TITLE_SIZE * 1.3;
        let mut line_end = TITLE_X + MIN_TITLE_LINE;
        if !title.is_empty() {
            let width = 720.0;
            let before = self.laid.items.len();
            let height = self.text(&[Run::plain(title)], spec, TITLE_X, TITLE_Y, width);
            bottom = bottom.max(TITLE_Y + height);
            for item in self.laid.items.iter().skip(before) {
                if let Item::Text(run) = item {
                    line_end = line_end.max(run.x + run.width());
                }
            }
        }
        self.push(Item::Line {
            from: (TITLE_X, bottom),
            to: (line_end, bottom),
            color: palette::BORDER,
            width: 1.0,
        });
        if let Some((date, time)) = self.page.created.as_deref().and_then(split_created) {
            let small = Spec {
                size: DATE_SIZE,
                bold: false,
                color: palette::MUTED,
                align: Align::None,
                mono: false,
            };
            let at = bottom + 8.0;
            let before = self.laid.items.len();
            self.text(&[Run::plain(date)], small, TITLE_X, at, 400.0);
            let mut end = TITLE_X;
            for item in self.laid.items.iter().skip(before) {
                if let Item::Text(run) = item {
                    end = end.max(run.x + run.width());
                }
            }
            self.text(&[Run::plain(time)], small, end + 24.0, at, 200.0);
        }
    }

    fn container(&mut self, doc: &Document, run: &ContainerRun, x: f32, width: f32, y: &mut f32) {
        let blocks = notecraft_markdown::containers::run_blocks(doc, run);
        self.blocks(blocks, x, width, y, 0);
    }

    fn blocks(&mut self, blocks: &[Block], x: f32, width: f32, y: &mut f32, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for block in blocks {
            if self.full() {
                return;
            }
            self.block(block, x, width, y, depth);
        }
    }

    fn block(&mut self, block: &Block, x: f32, width: f32, y: &mut f32, depth: usize) {
        let pending = self.pending_align.take();
        if let BlockKind::Html { literal } = &block.kind {
            if let Some(align) = notecraft_markdown::markup::parse_align_comment(literal) {
                // A paragraph alignment comment draws nothing; it aligns the block below it.
                self.pending_align = Some(align);
                return;
            }
        }
        match &block.kind {
            BlockKind::Heading { level, runs } => {
                let size = BODY_SIZE * heading_scale(*level);
                *y += size * 0.35;
                self.align = pending.unwrap_or(Align::None);
                let h = self.tagged_text(block.span, runs, size, true, x, *y, width);
                self.align = Align::None;
                *y += h + size * 0.3;
            }
            BlockKind::Paragraph { runs } if objects::is_file_paragraph(runs) => {
                if let Some(run) = runs.first() {
                    self.file(run, x, width, y);
                }
            }
            BlockKind::Paragraph { runs } if runs.iter().any(|r| r.image) => {
                let mut pending_runs: Vec<Run> = Vec::new();
                for run in runs {
                    if !run.image {
                        pending_runs.push(run.clone());
                        continue;
                    }
                    self.paragraph_text(&mut pending_runs, x, width, y);
                    self.picture(run, x, width, y);
                }
                self.paragraph_text(&mut pending_runs, x, width, y);
            }
            BlockKind::Paragraph { runs } if runs.iter().any(|r| r.math == Math::Display) => {
                let mut pending_runs: Vec<Run> = Vec::new();
                for run in runs {
                    if run.math != Math::Display {
                        pending_runs.push(run.clone());
                        continue;
                    }
                    self.paragraph_text(&mut pending_runs, x, width, y);
                    self.display_math(run, x, width, y);
                }
                self.paragraph_text(&mut pending_runs, x, width, y);
            }
            BlockKind::Paragraph { runs } => {
                self.align = pending.unwrap_or(Align::None);
                let h = self.tagged_text(block.span, runs, BODY_SIZE, false, x, *y, width);
                self.align = Align::None;
                *y += h + BODY_SIZE * 0.6;
            }
            BlockKind::List { kind, items, tight } => {
                self.list(*kind, items, *tight, x, width, y, depth);
                *y += BODY_SIZE * 0.4;
            }
            BlockKind::Table(table) => {
                self.table(table, x, width, y);
                *y += BODY_SIZE * 0.6;
            }
            BlockKind::Code { literal, .. } => {
                self.code(literal.trim_end_matches('\n'), palette::TEXT, x, width, y);
                *y += BODY_SIZE * 0.6;
            }
            BlockKind::Html { literal } => {
                // Comments are bookkeeping (alignment, picture widths, container markers).
                if !literal.trim_start().starts_with("<!--") {
                    self.code(literal.trim_end_matches('\n'), palette::MUTED, x, width, y);
                    *y += BODY_SIZE * 0.6;
                }
            }
            BlockKind::Quote { blocks } => {
                let top = *y;
                self.blocks(
                    blocks,
                    x + INDENT * 0.75,
                    width - INDENT * 0.75,
                    y,
                    depth + 1,
                );
                let bottom = (*y - BODY_SIZE * 0.6).max(top);
                self.push(Item::Fill {
                    rect: Rect::new(x + 2.0, top, x + 5.0, bottom),
                    color: palette::BORDER,
                });
            }
            BlockKind::Rule => {
                let at = *y + BODY_SIZE * 0.5;
                self.push(Item::Line {
                    from: (x, at),
                    to: (x + width, at),
                    color: palette::BORDER,
                    width: 1.0,
                });
                *y += BODY_SIZE * 1.4;
            }
        }
    }

    fn spec(&self, size: f32, bold: bool) -> Spec {
        Spec {
            size,
            bold,
            color: palette::TEXT,
            align: self.align,
            mono: false,
        }
    }

    /// A paragraph or heading and its note tags: the tag icons hang in the margin before the
    /// text (inside a list, and when there is no margin, they come first on the line and the
    /// text moves over). Returns the height.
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
        let input = TagInput {
            set: self.env.tags,
            items: &self.tag_items,
        };
        let (shown, marks) = tags::apply(Some(input), holder, runs);
        let shown = shown.into_owned();
        let spec = self.spec(size, bold);
        if marks.is_empty() {
            return self.text(&shown, spec, x, y, width);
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
            let min_x = icons_x + i as f32 * step;
            let mut items = Vec::new();
            tags::icon_items(
                Rect::from_size(min_x, top, icon, icon),
                mark.icon,
                mark.color,
                &mut items,
            );
            self.laid.items.extend(items);
        }
        self.text(&shown, spec, text_x, y, text_w).max(line)
    }

    /// Lay out and clear the text collected before or after a picture.
    fn paragraph_text(&mut self, pending: &mut Vec<Run>, x: f32, width: f32, y: &mut f32) {
        let blank = pending.iter().all(|r| r.text.trim().is_empty());
        if !blank {
            let spec = self.spec(BODY_SIZE, false);
            let h = self.text(pending, spec, x, *y, width);
            *y += h + BODY_SIZE * 0.4;
        }
        pending.clear();
    }

    /// One short line of small text, wrapped to `width`. Returns the height.
    fn small(&mut self, text: &str, color: Rgb, x: f32, y: f32, width: f32) -> f32 {
        let spec = Spec {
            size: BODY_SIZE * 0.85,
            bold: false,
            color,
            align: Align::None,
            mono: false,
        };
        self.text(&[Run::plain(text)], spec, x, y, width)
    }

    // ---- pictures and files ----

    fn load_picture(&mut self, link: &str) -> &Result<Loaded, String> {
        if !self.pictures.contains_key(link) {
            let loaded = if objects::is_file_link(link) {
                let original = self.original_of(link);
                self.env
                    .pictures
                    .picture(&self.page.id, link)
                    .map(|p| Loaded {
                        width: p.width as f32,
                        height: p.height as f32,
                        bitmap: Bitmap {
                            width: p.texture_width,
                            height: p.texture_height,
                            rgba: Arc::new(p.rgba),
                            original,
                        },
                    })
            } else {
                Err("pictures from the web are not loaded".to_owned())
            };
            self.pictures.insert(link.to_owned(), loaded);
        }
        match self.pictures.get(link) {
            Some(found) => found,
            None => &NOT_LOADED,
        }
    }

    /// The picture file's own bytes, when it is a PNG, JPEG, or WebP within the size caps. The
    /// writer embeds them as they are; anything else keeps the decoded copy.
    fn original_of(&self, link: &str) -> Option<Arc<Vec<u8>>> {
        let bytes = self.env.pictures.original(&self.page.id, link).ok()?;
        let embeddable = bytes.starts_with(&[0x89, b'P', b'N', b'G'])
            || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
            || (bytes.len() > 12
                && bytes.starts_with(b"RIFF")
                && bytes.get(8..12) == Some(b"WEBP"));
        let left = self.env.original_budget.get();
        if !embeddable || bytes.len() > MAX_ORIGINAL_BYTES || bytes.len() > left {
            return None;
        }
        self.env.original_budget.set(left - bytes.len());
        Some(Arc::new(bytes))
    }

    fn place_of(&self, kind: ObjectKind, link: &str, nth: usize) -> Option<(f32, f32)> {
        self.page
            .objects
            .iter()
            .find(|o: &&PlacedObject| o.is(kind, link, nth))
            .map(|o| (o.pos.x, o.pos.y))
    }

    fn picture(&mut self, run: &Run, x: f32, width: f32, y: &mut f32) {
        let link = run.link.clone().unwrap_or_default();
        let alt = if run.text.trim().is_empty() {
            file_name(&link)
        } else {
            run.text.clone()
        };
        let nth = {
            let seen = self.picture_counts.entry(link.clone()).or_insert(0);
            *seen += 1;
            *seen - 1
        };
        let place = self.place_of(ObjectKind::Picture, &link, nth);
        let before_owner = self.owner.clone();
        if place.is_some() {
            let id = self.placed_id(ObjectKind::Picture, &link, nth);
            self.set_owner(id);
        }
        let (x, top, width) = match place {
            Some((px, py)) => (px, py, PLACED_MAX_WIDTH),
            None => (x, *y, width),
        };
        let shown = match self.load_picture(&link) {
            Ok(p) => Ok((p.bitmap.clone(), p.width, p.height)),
            Err(why) => Err(why.clone()),
        };
        match shown {
            Ok((bitmap, w, h)) => {
                let wanted = run.image_width.map_or(w, f32::from);
                let scale = (wanted.min(width) / w.max(1.0)).max(0.0);
                let (w, h) = ((w * scale).max(1.0), (h * scale).max(1.0));
                self.push(Item::Image {
                    rect: Rect::from_size(x, top, w, h),
                    bitmap,
                });
                if place.is_none() {
                    *y += h + BODY_SIZE * 0.6;
                }
            }
            Err(why) => {
                let w = width.min(320.0);
                let rect = Rect::from_size(x, top, w, PLACEHOLDER_HEIGHT);
                self.push(Item::RoundFill {
                    rect,
                    color: mix(palette::PAPER, palette::TEXT, 0.06),
                    radius: 4.0,
                });
                self.push(Item::Frame {
                    rect,
                    color: palette::BORDER,
                    width: 1.0,
                    radius: 4.0,
                });
                let label = format!("Picture not shown: {alt} ({why})");
                self.small(
                    &label,
                    palette::MUTED,
                    x + 8.0,
                    top + 8.0,
                    (w - 16.0).max(40.0),
                );
                if place.is_none() {
                    *y += PLACEHOLDER_HEIGHT + BODY_SIZE * 0.6;
                }
            }
        }
        self.set_owner(before_owner);
    }

    /// A file attachment: icon and name here; the writer also embeds the file in the PDF.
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
            let id = self.placed_id(ObjectKind::File, &link, nth);
            self.set_owner(id);
        }
        let (x, top, width) = match place {
            Some((px, py)) => (px, py, 720.0),
            None => (x, *y, width),
        };
        let w = (width * 0.6).clamp(180.0, 360.0).min(width);
        let rect = Rect::from_size(x, top, w, FILE_HEIGHT);
        self.laid.files.push(FileRef {
            link: link.clone(),
            name: if name.is_empty() {
                file_name(&link)
            } else {
                name.clone()
            },
            rect,
        });
        self.push(Item::RoundFill {
            rect,
            color: mix(palette::PAPER, palette::TEXT, 0.05),
            radius: 4.0,
        });
        self.push(Item::Frame {
            rect,
            color: palette::BORDER,
            width: 1.0,
            radius: 4.0,
        });
        let icon = Rect::from_size(x + 8.0, top + 6.0, 26.0, 32.0);
        self.push(Item::Frame {
            rect: icon,
            color: palette::ACCENT,
            width: 1.2,
            radius: 2.0,
        });
        self.push(Item::Poly {
            points: vec![
                (icon.x1 - 7.0, icon.y0),
                (icon.x1 - 7.0, icon.y0 + 7.0),
                (icon.x1, icon.y0 + 7.0),
            ],
            closed: false,
            fill: None,
            stroke: Some((palette::ACCENT, 1.2)),
        });
        let ext = extension_of(&file_name(&link));
        if !ext.is_empty() {
            let small = Spec {
                size: 7.5,
                bold: false,
                color: palette::ACCENT,
                align: Align::Center,
                mono: false,
            };
            self.text(
                &[Run::plain(ext)],
                small,
                icon.x0,
                icon.y0 + 18.0,
                icon.width(),
            );
        }
        let text_x = icon.x1 + 8.0;
        let name_w = (rect.x1 - text_x - 8.0).max(20.0);
        self.small(&name, palette::TEXT, text_x, top + 14.0, name_w);
        if place.is_none() {
            *y += FILE_HEIGHT + BODY_SIZE * 0.6;
        }
        self.set_owner(before_owner);
    }

    // ---- equations ----

    /// A formula drawn at `em` page units in `color`, or `None` when it cannot be typeset.
    pub(super) fn formula(
        &mut self,
        src: &str,
        display: bool,
        em: f32,
        color: Rgb,
    ) -> Option<Formula> {
        let key = (src.to_owned(), display, em.to_bits(), color);
        if let Some(found) = self.formulas.get(&key) {
            return found.clone();
        }
        let rgb = (u32::from(color[0]) << 16) | (u32::from(color[1]) << 8) | u32::from(color[2]);
        let drawn = math_draw::draw(src, display, em, rgb, FORMULA_SCALE)
            .ok()
            .map(|m| Formula {
                width: m.width,
                ascent: m.ascent,
                descent: m.descent,
                bitmap: Bitmap {
                    width: m.texture_width,
                    height: m.texture_height,
                    rgba: Arc::new(m.rgba),
                    original: None,
                },
            });
        self.formulas.insert(key, drawn.clone());
        drawn
    }

    fn display_math(&mut self, run: &Run, x: f32, width: f32, y: &mut f32) {
        let em = BODY_SIZE * DISPLAY_SCALE;
        match self.formula(&run.text, true, em, palette::TEXT) {
            Some(f) => {
                // Wider than the column: shrunk to fit.
                let fit = (width / f.width.max(1.0)).min(1.0);
                let (w, h) = (f.width * fit, (f.ascent + f.descent) * fit);
                let pad = BODY_SIZE * 0.4;
                self.push(Item::Image {
                    rect: Rect::from_size(x + (width - w) / 2.0, *y + pad, w, h),
                    bitmap: f.bitmap,
                });
                *y += h + 2.0 * pad + BODY_SIZE * 0.2;
            }
            None => {
                let source = Run {
                    text: notecraft_markdown::math::wrap(&run.text, run.math),
                    code: true,
                    ..Run::default()
                };
                let mut runs = vec![source];
                self.paragraph_text(&mut runs, x, width, y);
            }
        }
    }

    // ---- lists, code, tables ----

    #[allow(clippy::too_many_arguments)]
    fn list(
        &mut self,
        kind: ListKind,
        items: &[ListItem],
        tight: bool,
        x: f32,
        width: f32,
        y: &mut f32,
        depth: usize,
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
                    let rect = Rect::from_size(marker_x, top + (line - size) / 2.0, size, size);
                    self.push(Item::Frame {
                        rect,
                        color: palette::TEXT,
                        width: 1.2,
                        radius: 2.0,
                    });
                    if checked {
                        let w = size;
                        self.push(Item::Poly {
                            points: vec![
                                (rect.x0 + w * 0.22, rect.y0 + w * 0.52),
                                (rect.x0 + w * 0.42, rect.y0 + w * 0.72),
                                (rect.x0 + w * 0.78, rect.y0 + w * 0.28),
                            ],
                            closed: false,
                            fill: None,
                            stroke: Some((palette::ACCENT, 1.6)),
                        });
                    }
                }
                None if matches!(kind, ListKind::Ordered(_)) => {
                    let number = u64::from(first_number).saturating_add(index as u64);
                    let spec = self.spec(BODY_SIZE, false);
                    self.text(
                        &[Run::plain(format!("{number}."))],
                        Spec {
                            align: Align::None,
                            ..spec
                        },
                        marker_x,
                        top,
                        INDENT,
                    );
                }
                None => self.push(Item::Disc {
                    center: (marker_x + 5.0, top + line / 2.0),
                    radius: 2.2,
                    color: palette::TEXT,
                }),
            }
            self.list_depth += 1;
            self.blocks(
                &item.blocks,
                x + INDENT + 4.0,
                width - INDENT - 4.0,
                y,
                depth + 1,
            );
            self.list_depth -= 1;
            if (*y - top).abs() < f32::EPSILON {
                *y += line;
            }
            if !tight {
                *y += BODY_SIZE * 0.3;
            }
        }
    }

    fn code(&mut self, literal: &str, color: Rgb, x: f32, width: f32, y: &mut f32) {
        let pad = 8.0;
        let size = BODY_SIZE * 0.9;
        let top = *y;
        let fill_at = self.laid.items.len();
        let spec = Spec {
            size,
            bold: false,
            color,
            align: Align::None,
            mono: true,
        };
        let runs = [Run {
            text: literal.replace('\t', "    "),
            code: true,
            ..Run::default()
        }];
        let height = self.text(&runs, spec, x + pad, top + pad, width - 2.0 * pad);
        // The background goes under the text that was just laid out.
        self.laid.items.insert(
            fill_at,
            Item::Fill {
                rect: Rect::from_size(x, top, width, height + 2.0 * pad),
                color: mix(palette::PAPER, palette::TEXT, 0.07),
            },
        );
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
        let top = *y;
        let rows =
            std::iter::once((&table.header, true)).chain(table.rows.iter().map(|r| (r, false)));
        for (row, is_header) in rows {
            if self.full() || row.is_empty() {
                continue;
            }
            let row_top = *y;
            // Lay the cells out once to learn the row height, then again in place: the first
            // pass is thrown away.
            let mark = self.laid.items.len();
            let bands = self.laid.text_bands.len();
            let mut row_h = BODY_SIZE * 1.4;
            for (c, cell) in row.iter().take(columns).enumerate() {
                let h = self.cell(
                    cell,
                    table,
                    c,
                    is_header,
                    x + c as f32 * col_w + pad,
                    row_top + pad,
                    col_w - 2.0 * pad,
                );
                row_h = row_h.max(h + 2.0 * pad);
            }
            let _ = (mark, bands);
            if is_header {
                self.laid.items.insert(
                    mark,
                    Item::Fill {
                        rect: Rect::from_size(x, row_top, width, row_h),
                        color: mix(palette::PAPER, palette::TEXT, 0.07),
                    },
                );
            }
            *y += row_h;
            self.push(Item::Line {
                from: (x, *y),
                to: (x + width, *y),
                color: palette::BORDER,
                width: 1.0,
            });
        }
        self.push(Item::Line {
            from: (x, top),
            to: (x + width, top),
            color: palette::BORDER,
            width: 1.0,
        });
        for c in 0..=columns {
            let cx = x + c as f32 * col_w;
            self.push(Item::Line {
                from: (cx, top),
                to: (cx, *y),
                color: palette::BORDER,
                width: 1.0,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn cell(
        &mut self,
        cell: &Cell,
        table: &Table,
        column: usize,
        header: bool,
        x: f32,
        y: f32,
        width: f32,
    ) -> f32 {
        let align = table.align.get(column).copied().unwrap_or_default();
        let spec = Spec {
            align,
            ..self.spec(BODY_SIZE, header)
        };
        self.text(&cell.runs, spec, x, y, width)
    }

    // ---- links ----

    /// Where a run's link goes and what color its text is, if it is a link.
    pub(super) fn link_of(&self, run: &Run) -> Option<(Option<LinkTarget>, Rgb)> {
        if let Some(target) = &run.page_link {
            let index = self.env.links?;
            let from = self.page.path.as_str();
            return Some(match index.resolve(target, from) {
                Resolved::Page(p) | Resolved::Ambiguous { chosen: p, .. } => {
                    let jump = self
                        .env
                        .export_pages
                        .contains(&p.id)
                        .then(|| LinkTarget::Page(p.id.clone()));
                    (jump, palette::ACCENT)
                }
                Resolved::Unresolved => (None, palette::MUTED),
            });
        }
        if run.image {
            return None;
        }
        let link = run.link.as_deref()?.trim();
        if is_web_link(link) {
            Some((Some(LinkTarget::Uri(link.to_owned())), palette::ACCENT))
        } else {
            Some((None, palette::ACCENT))
        }
    }
}

static NOT_LOADED: Result<Loaded, String> = Err(String::new());

/// Whether `link` is an address a PDF viewer can open.
pub fn is_web_link(link: &str) -> bool {
    let lower = link.get(..8).unwrap_or(link).to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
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

fn file_name(link: &str) -> String {
    let decoded = notecraft_storage::attachments::decode_link_path(link);
    decoded
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn extension_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.chars().take(4).collect::<String>().to_uppercase())
        .unwrap_or_default()
}

/// The date and time parts of an RFC 3339 time, as shown under the title.
fn split_created(created: &str) -> Option<(String, String)> {
    let (date, rest) = created.trim().split_once(['T', ' '])?;
    let time: String = rest.chars().take(5).collect();
    if date.len() == 10 && time.len() == 5 {
        Some((date.to_owned(), time))
    } else {
        None
    }
}

/// The paper size to print a page on: the options', else the page's own, else Letter.
pub fn paper_for(options: &PdfOptions, page: &PdfPage) -> PaperSize {
    let size = options.paper.unwrap_or(page.style.paper_size);
    if size == PaperSize::Auto {
        PaperSize::Letter
    } else {
        size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_times_split_into_date_and_time() {
        assert_eq!(
            split_created("2026-11-02T10:12:45Z"),
            Some(("2026-11-02".to_owned(), "10:12".to_owned()))
        );
        assert_eq!(split_created("yesterday"), None);
    }

    #[test]
    fn only_web_and_mail_addresses_are_links_a_viewer_opens() {
        assert!(is_web_link("https://example.com/a"));
        assert!(is_web_link("HTTP://example.com"));
        assert!(is_web_link("mailto:a@b.c"));
        assert!(!is_web_link("attachments/a.pdf"));
        assert!(!is_web_link("#anchor"));
    }
}
