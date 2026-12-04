//! HTML export (build_plan/05 PR 3.8, parity row EX-03): pages and sections to one
//! self-contained HTML string with no window and no UI crate.
//!
//! [`export_html`] is a plain function from pages ([`PdfPage`], the same plain data the PDF
//! export takes) and options to a string. File > Export (`file.export_html`) calls it, and so
//! will `notecraft-cli`.
//!
//! The file needs nothing else to open: the CSS is inline; pictures are `data:` URIs; note
//! tag icons, ink, and shapes are inline SVG; equations are inline PNG images with their LaTeX
//! source as the alt text; page links are `#page-N` anchors when the target is in the same
//! export. The file never loads anything from the web and carries no script.
//!
//! Pictures and containers with a place of their own are positioned on a page-sized canvas, as
//! on screen; the rest flows in a column. The output is bounded: [`HtmlOptions::max_bytes`]
//! (64 MiB by default) caps the whole file. Pictures that would pass the cap are left out and
//! counted in [`HtmlOutput::pictures_left_out`]; a page whose text would pass it ends the
//! export ([`HtmlOutput::truncated`]) with a note in the file.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write;
use std::io::Cursor;

use notecraft_canvas::math as math_draw;
use notecraft_markdown::tags::{tagged_items, TaggedItem};
use notecraft_markdown::{
    objects, parse, split_containers, Align, Block, BlockKind, Cell, LinkIndex, ListItem, ListKind,
    Math, Resolved, Run, Script, Span, Table, TagSet,
};
use notecraft_model::{Container, ObjectKind, PlacedObject};

use super::model::PdfPage;
use super::svg::{base64, hex, num, overlay, overlay_layers, tag_icon};
use super::tags::{self, TagInput};
use crate::view::PageStyle;
use notecraft_canvas::paper::RuleKind;

/// The default cap on the size of the whole file, in bytes.
pub const MAX_HTML_BYTES: usize = 64 * 1024 * 1024;
/// Largest picture file embedded, in bytes.
pub const MAX_PICTURE_BYTES: usize = 16 * 1024 * 1024;
/// Largest file attachment embedded as a download link by default, in bytes (1 MiB).
pub const MAX_HTML_FILE_BYTES: usize = 1024 * 1024;
/// Most attachment bytes embedded in one file by default (8 MiB); later files stay icon and name.
pub const MAX_HTML_FILES_TOTAL: usize = 8 * 1024 * 1024;
/// Deepest block nesting walked.
const MAX_DEPTH: usize = 32;
/// Most table columns written.
const MAX_COLUMNS: usize = 64;
/// Room kept for the closing markup and the note about what was left out.
const RESERVE: usize = 16 * 1024;
/// Where the text column starts and where it starts from the top, as on the canvas.
const LEFT: f32 = 48.0;
const TOP: f32 = 124.0;
/// Body text size: 11 pt in page units.
const BODY_SIZE: f32 = 11.0 * 96.0 / 72.0;
/// Bitmap pixels per page unit for equations.
const FORMULA_SCALE: f32 = 3.0;
/// Size assumed for a placed picture or file whose size cannot be read.
const FALLBACK_SIZE: (f32, f32) = (320.0, 240.0);

/// What the export writes.
#[derive(Clone, Debug)]
pub struct HtmlOptions {
    /// The page title, its line, and the date (on by default).
    pub include_title: bool,
    /// The page's background color and rule lines or grid (on by default).
    pub page_style: bool,
    /// The cap on the size of the file, in bytes.
    pub max_bytes: usize,
    /// The largest file attachment embedded as a download link, in bytes.
    pub max_file_bytes: usize,
    /// The most attachment bytes embedded in the file; later files stay icon and name.
    pub max_files_total: usize,
}

impl Default for HtmlOptions {
    fn default() -> Self {
        Self {
            include_title: true,
            page_style: true,
            max_bytes: MAX_HTML_BYTES,
            max_file_bytes: MAX_HTML_FILE_BYTES,
            max_files_total: MAX_HTML_FILES_TOTAL,
        }
    }
}

/// A picture file to embed.
#[derive(Clone, Debug)]
pub struct HtmlAsset {
    /// `image/png`, `image/jpeg`, `image/webp`, or `image/svg+xml`.
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// Where the export gets picture files. A picture that cannot be had is written as a labeled
/// placeholder.
pub trait HtmlAssets {
    /// The file for `link` as written on page `page_id`, or a short plain reason.
    fn asset(&self, page_id: &str, link: &str) -> Result<HtmlAsset, String>;

    /// The bytes of the attached file `link` as written on page `page_id`, when it is at most
    /// `max` bytes, to embed as a download link; or a short plain reason.
    fn file(&self, _page_id: &str, _link: &str, _max: usize) -> Result<Vec<u8>, String> {
        Err("the file is not available".to_owned())
    }
}

/// An asset source with no pictures: every picture is a placeholder.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoAssets;

impl HtmlAssets for NoAssets {
    fn asset(&self, _page_id: &str, _link: &str) -> Result<HtmlAsset, String> {
        Err("pictures are not available".to_owned())
    }
}

/// The MIME type of a picture file, from its first bytes. `None` for anything that is not a
/// PNG, JPEG, WebP, or SVG picture.
pub fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() > 12 && bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        let head = String::from_utf8_lossy(bytes.get(..bytes.len().min(2048)).unwrap_or(bytes));
        head.contains("<svg").then_some("image/svg+xml")
    }
}

/// Everything an export needs.
pub struct HtmlInput<'a> {
    pub pages: &'a [PdfPage],
    pub tags: &'a TagSet,
    /// The pages page links resolve against; with `None` no page link becomes an anchor.
    pub links: Option<&'a LinkIndex>,
    pub assets: &'a dyn HtmlAssets,
    pub options: &'a HtmlOptions,
    /// The document title (the page or section name).
    pub title: &'a str,
}

/// The finished file.
#[derive(Clone, Debug)]
pub struct HtmlOutput {
    pub html: String,
    /// Pages written.
    pub pages: usize,
    /// Pictures written as a placeholder because the file would pass its size cap.
    pub pictures_left_out: usize,
    /// File attachments written as a download link with the file inside.
    pub files_embedded: usize,
    /// File attachments written as icon and name only: the file is missing, over the per-file
    /// cap, or would pass the total or file size cap.
    pub files_left_out: usize,
    /// The text of some page passed the cap: the pages after that point are not in the file.
    pub truncated: bool,
}

/// Why an export did not produce a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HtmlError {
    /// There is nothing to export.
    NoPages,
}

impl std::fmt::Display for HtmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPages => f.write_str("there is no page to export"),
        }
    }
}

impl std::error::Error for HtmlError {}

/// Write `input.pages` to one self-contained HTML file. Never panics; whatever cannot be
/// drawn is left out or written as a labeled placeholder.
pub fn export_html(input: &HtmlInput<'_>) -> Result<HtmlOutput, HtmlError> {
    if input.pages.is_empty() {
        return Err(HtmlError::NoPages);
    }
    let ids: HashMap<&str, usize> = input
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i + 1))
        .collect();
    let mut writer = Gen {
        input,
        ids,
        limit: input.options.max_bytes.saturating_sub(RESERVE).max(RESERVE),
        out: String::new(),
        left_out: 0,
        files_embedded: 0,
        files_left_out: 0,
        files_bytes: 0,
        truncated: false,
        cur: PageState::default(),
    };
    Ok(writer.generate())
}

/// Per-page state while a page is written.
#[derive(Default)]
struct PageState {
    id: String,
    path: String,
    objects: Vec<PlacedObject>,
    tag_items: Vec<TaggedItem>,
    picture_counts: HashMap<String, usize>,
    file_counts: HashMap<String, usize>,
    /// Markup of pictures and files with a place of their own.
    placed: String,
    /// The `z-index` of each placed container, picture, and file by its id, when the page has
    /// its own paint order.
    ranks: HashMap<String, usize>,
    /// The right and bottom edges of everything with a place of its own.
    extent: (f32, f32),
    pending_align: Option<Align>,
    /// Bytes of the top-level blocks of this page already written to local strings.
    written: usize,
    /// Bytes of pictures and equations embedded in the block being written.
    pending: usize,
    /// The paragraphs being written are in a tight list item: no `<p>` around them.
    bare: bool,
}

struct Gen<'a> {
    input: &'a HtmlInput<'a>,
    ids: HashMap<&'a str, usize>,
    limit: usize,
    out: String,
    left_out: usize,
    files_embedded: usize,
    files_left_out: usize,
    /// Bytes of attachments embedded so far (before base64).
    files_bytes: usize,
    truncated: bool,
    cur: PageState,
}

/// Escape text for an element or a quoted attribute.
pub fn escape(text: &str) -> Cow<'_, str> {
    if !text.contains(['&', '<', '>', '"', '\'']) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

fn css_color(value: u32) -> String {
    format!("#{:06x}", value & 0xFF_FFFF)
}

/// A font family name safe to put in a style attribute: letters, digits, spaces, `-`, `_`.
fn family_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(64)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn is_web_link(link: &str) -> bool {
    let lower = link.get(..8).unwrap_or(link).to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

fn align_css(align: Align) -> Option<&'static str> {
    match align {
        Align::None => None,
        Align::Left => Some("left"),
        Align::Center => Some("center"),
        Align::Right => Some("right"),
    }
}

fn file_name(link: &str) -> String {
    notecraft_storage::attachments::decode_link_path(link)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The date and time parts of an RFC 3339 time, as shown under the title.
fn split_created(created: &str) -> Option<(String, String)> {
    let (date, rest) = created.trim().split_once(['T', ' '])?;
    let time: String = rest.chars().take(5).collect();
    (date.len() == 10 && time.len() == 5).then(|| (date.to_owned(), time))
}

/// The size of a picture in the file, in pixels, read from its header.
fn dimensions(asset: &HtmlAsset) -> Option<(u32, u32)> {
    if asset.mime == "image/svg+xml" {
        return svg_size(&asset.bytes);
    }
    image::ImageReader::new(Cursor::new(&asset.bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// The `width` and `height` (or `viewBox`) of an SVG picture.
fn svg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let head = String::from_utf8_lossy(bytes.get(..bytes.len().min(4096))?);
    let tag_start = head.find("<svg")?;
    let tag = head.get(tag_start..)?;
    let tag = tag.get(..tag.find('>')?)?;
    let attr = |name: &str| -> Option<f32> {
        let key = format!("{name}=\"");
        let from = tag.find(&key)? + key.len();
        let rest = tag.get(from..)?;
        let value = rest.get(..rest.find('"')?)?;
        let digits: String = value
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        digits.parse::<f32>().ok().filter(|v| *v > 0.0)
    };
    if let (Some(w), Some(h)) = (attr("width"), attr("height")) {
        return Some((w as u32, h as u32));
    }
    let key = "viewBox=\"";
    let from = tag.find(key)? + key.len();
    let rest = tag.get(from..)?;
    let nums: Vec<f32> = rest
        .get(..rest.find('"')?)?
        .split([' ', ','])
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match nums.as_slice() {
        [_, _, w, h] if *w > 0.0 && *h > 0.0 => Some((*w as u32, *h as u32)),
        _ => None,
    }
}

fn png_data_uri(width: u32, height: u32, rgba: &[u8]) -> Option<String> {
    let mut bytes = Vec::new();
    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    image
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .ok()?;
    Some(format!("data:image/png;base64,{}", base64(&bytes)))
}

impl Gen<'_> {
    /// Bytes of the file so far, counting what the current page has built but not yet added.
    fn used(&self) -> usize {
        self.out.len() + self.cur.written + self.cur.pending + self.cur.placed.len()
    }

    fn full(&self) -> bool {
        self.used() >= self.limit
    }

    fn generate(&mut self) -> HtmlOutput {
        let opts = self.input.options;
        let title = escape(if self.input.title.trim().is_empty() {
            "NoteCraft"
        } else {
            self.input.title.trim()
        })
        .into_owned();
        let _ = writeln!(
            self.out,
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"generator\" content=\"NoteCraft\">\n<title>{title}</title>\n<style>\n{CSS}</style>\n</head>\n<body>\n<main>"
        );
        let pages = self.input.pages;
        if pages.len() > 1 {
            self.out.push_str("<nav class=\"toc\"><h2>Pages</h2><ol>");
            for (i, page) in pages.iter().enumerate() {
                let name = if page.title.trim().is_empty() {
                    "Untitled page"
                } else {
                    page.title.trim()
                };
                let _ = write!(
                    self.out,
                    "<li><a href=\"#page-{}\">{}</a></li>",
                    i + 1,
                    escape(name)
                );
            }
            self.out.push_str("</ol></nav>\n");
        }
        let mut written = 0usize;
        for (i, page) in pages.iter().enumerate() {
            if self.full() {
                self.truncated = true;
                break;
            }
            self.page(i + 1, page);
            written += 1;
        }
        if self.truncated || self.left_out > 0 || self.files_left_out > 0 {
            let mut note = String::new();
            if self.truncated {
                let _ = write!(
                    note,
                    "The file reached its size limit of {} MB, so the last {} page(s) are not in it. ",
                    opts.max_bytes / (1024 * 1024),
                    pages.len() - written
                );
            }
            if self.left_out > 0 {
                let _ = write!(
                    note,
                    "{} picture(s) were left out to stay under the size limit of {} MB.",
                    self.left_out,
                    opts.max_bytes / (1024 * 1024)
                );
            }
            if self.files_left_out > 0 {
                let _ = write!(
                    note,
                    " {} attached file(s) are shown as an icon and name only (missing, or over the size limit of {} KB each and {} MB in all).",
                    self.files_left_out,
                    opts.max_file_bytes / 1024,
                    opts.max_files_total / (1024 * 1024)
                );
            }
            let _ = writeln!(self.out, "<p class=\"limit\">{}</p>", escape(note.trim()));
        }
        self.out.push_str("</main>\n</body>\n</html>\n");
        HtmlOutput {
            html: std::mem::take(&mut self.out),
            pages: written,
            pictures_left_out: self.left_out,
            files_embedded: self.files_embedded,
            files_left_out: self.files_left_out,
            truncated: self.truncated,
        }
    }

    // ---- pages ----

    fn page(&mut self, number: usize, page: &PdfPage) {
        let doc = parse(&page.text);
        let runs = split_containers(&page.text, &doc);
        self.cur = PageState {
            id: page.id.clone(),
            path: page.path.clone(),
            objects: page.objects.clone(),
            tag_items: tagged_items(&page.text, &doc),
            ..PageState::default()
        };
        // The paint order across kinds (docs/markdown.md section 3.4): each placed object and
        // each run of shapes or ink gets a `z-index`, in order. A page with the default order
        // gets none, and the page is as it was.
        let layers = super::order::layers(page);
        let mut ranked: Vec<(&super::order::Layer, usize)> = Vec::new();
        if let Some(layers) = &layers {
            let mut next = 1usize;
            for layer in layers {
                match layer {
                    super::order::Layer::Layout(ids) => {
                        for id in ids {
                            self.cur.ranks.insert(id.clone(), next);
                            next += 1;
                        }
                    }
                    _ => {
                        ranked.push((layer, next));
                        next += 1;
                    }
                }
            }
        }
        let geometry: HashMap<&str, &Container> =
            page.containers.iter().map(|c| (c.id.as_str(), c)).collect();
        let mut flow = String::new();
        let mut placed_containers = String::new();
        let mut flow_width = 0.0f32;
        for run in &runs {
            if self.full() {
                break;
            }
            let blocks = notecraft_markdown::containers::run_blocks(&doc, run);
            if blocks.is_empty() {
                continue;
            }
            let default = Container::flow(&run.id);
            let c = geometry.get(run.id.as_str()).copied().unwrap_or(&default);
            let mut body = String::new();
            self.blocks(blocks, &mut body, 0);
            match c.pos {
                Some(pos) => {
                    let _ = write!(
                        placed_containers,
                        "<div class=\"container placed\" data-id=\"{}\" style=\"left:{}px;top:{}px;width:{}px{}\">{}</div>",
                        escape(&run.id),
                        num(pos.x),
                        num(pos.y),
                        num(c.width),
                        self.z_style(&run.id),
                        body
                    );
                    self.cur.extent.0 = self.cur.extent.0.max(pos.x + c.width);
                    // The height is not known here; the browser grows the page to the flow.
                    self.cur.extent.1 = self.cur.extent.1.max(pos.y + BODY_SIZE * 4.0);
                }
                None => {
                    let _ = write!(
                        flow,
                        "<div class=\"container\" data-id=\"{}\" style=\"width:{}px\">{}</div>",
                        escape(&run.id),
                        num(c.width),
                        body
                    );
                    flow_width = flow_width.max(c.width);
                }
            }
        }
        let overlay = if layers.is_some() {
            overlay_layers(&page.strokes, &page.shapes, &ranked)
        } else {
            overlay(&page.strokes, &page.shapes)
        };
        let style = &page.style;
        let page_width = (LEFT + flow_width + LEFT)
            .max(self.cur.extent.0 + LEFT)
            .max(overlay.as_ref().map_or(0.0, |o| o.1))
            .max(if flow_width > 0.0 { 0.0 } else { 600.0 });
        let min_height = self.cur.extent.1.max(overlay.as_ref().map_or(0.0, |o| o.2)) + LEFT;
        let (look, dark) = if self.input.options.page_style {
            page_look(style)
        } else {
            (String::new(), false)
        };
        let _ = writeln!(
            self.out,
            "<section class=\"page{}\" id=\"page-{number}\" data-page=\"{}\" style=\"width:{}px;min-height:{}px;{look}\">",
            if dark { " dark" } else { "" },
            escape(&page.id),
            num(page_width),
            num(min_height.max(TOP + 100.0))
        );
        if self.input.options.page_style {
            if let Some(margin) = style.rule_lines.margin() {
                let _ = write!(
                    self.out,
                    "<div class=\"margin\" style=\"left:{}px\"></div>",
                    num(margin)
                );
            }
        }
        if self.input.options.include_title {
            self.title(page);
        }
        let _ = write!(
            self.out,
            "<div class=\"flow\" style=\"padding:{}px 0 0 {}px\">{flow}</div>",
            num(if self.input.options.include_title {
                TOP
            } else {
                LEFT
            }),
            num(LEFT)
        );
        self.out.push_str(&placed_containers);
        let placed = std::mem::take(&mut self.cur.placed);
        self.out.push_str(&placed);
        if let Some((svg, _, _)) = overlay {
            if self.out.len() + svg.len() <= self.limit + RESERVE / 2 {
                self.out.push_str(&svg);
            } else {
                self.truncated = true;
            }
        }
        self.out.push_str("\n</section>\n");
        self.cur = PageState::default();
    }

    fn title(&mut self, page: &PdfPage) {
        let title = page.title.trim();
        let _ = write!(
            self.out,
            "<header class=\"title\"><h1>{}</h1>",
            if title.is_empty() {
                Cow::Borrowed("Untitled page")
            } else {
                escape(title)
            }
        );
        if let Some((date, time)) = page.created.as_deref().and_then(split_created) {
            let _ = write!(
                self.out,
                "<p class=\"when\"><span>{}</span> <span>{}</span></p>",
                escape(&date),
                escape(&time)
            );
        }
        self.out.push_str("</header>");
    }

    // ---- blocks ----

    fn blocks(&mut self, blocks: &[Block], out: &mut String, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for block in blocks {
            if self.full() {
                return;
            }
            let before = out.len();
            self.block(block, out, depth);
            if depth == 0 {
                self.cur.written += out.len() - before;
                self.cur.pending = 0;
            }
        }
    }

    fn block(&mut self, block: &Block, out: &mut String, depth: usize) {
        let pending = self.cur.pending_align.take();
        if let BlockKind::Html { literal } = &block.kind {
            if let Some(align) = notecraft_markdown::markup::parse_align_comment(literal) {
                self.cur.pending_align = Some(align);
                return;
            }
        }
        let style = pending
            .and_then(align_css)
            .map(|a| format!(" style=\"text-align:{a}\""))
            .unwrap_or_default();
        match &block.kind {
            BlockKind::Heading { level, runs } => {
                let tag = (*level).clamp(1, 5) + 1;
                let (shown, marks) = self.tagged(block.span, runs);
                let _ = write!(
                    out,
                    "<h{tag} class=\"lv{}\"{style}>{}",
                    (*level).clamp(1, 6),
                    marks
                );
                self.runs(&shown, out);
                let _ = write!(out, "</h{tag}>");
            }
            BlockKind::Paragraph { runs } if objects::is_file_paragraph(runs) => {
                if let Some(run) = runs.first() {
                    self.file(run, out);
                }
            }
            BlockKind::Paragraph { runs } => {
                let (shown, marks) = self.tagged(block.span, runs);
                let mut inner = String::new();
                self.runs(&shown, &mut inner);
                // A paragraph that was only placed pictures leaves nothing in the flow.
                if inner.trim().is_empty() && marks.is_empty() {
                    return;
                }
                if self.cur.bare {
                    let _ = write!(out, "{marks}{inner}");
                } else {
                    let _ = write!(out, "<p{style}>{marks}{inner}</p>");
                }
            }
            BlockKind::List { kind, items, tight } => {
                self.list(*kind, items, *tight, out, depth);
            }
            BlockKind::Table(table) => self.table(table, out),
            BlockKind::Code { literal, info, .. } => {
                let lang: String = info
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '#'))
                    .take(24)
                    .collect();
                let class = if lang.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"language-{lang}\"")
                };
                let _ = write!(
                    out,
                    "<pre><code{class}>{}</code></pre>",
                    escape(literal.trim_end_matches('\n'))
                );
            }
            BlockKind::Html { literal } => {
                // Comments are bookkeeping (alignment, picture widths, container markers).
                if !literal.trim_start().starts_with("<!--") {
                    let _ = write!(
                        out,
                        "<pre class=\"raw\">{}</pre>",
                        escape(literal.trim_end_matches('\n'))
                    );
                }
            }
            BlockKind::Quote { blocks } => {
                out.push_str("<blockquote>");
                let bare = std::mem::take(&mut self.cur.bare);
                self.blocks(blocks, out, depth + 1);
                self.cur.bare = bare;
                out.push_str("</blockquote>");
            }
            BlockKind::Rule => out.push_str("<hr>"),
        }
    }

    /// The runs of a paragraph or heading as they are shown, and the icons of its note tags.
    fn tagged<'r>(&self, holder: Span, runs: &'r [Run]) -> (Cow<'r, [Run]>, String) {
        let input = TagInput {
            set: self.input.tags,
            items: &self.cur.tag_items,
        };
        let (shown, marks) = tags::apply(Some(input), holder, runs);
        let mut icons = String::new();
        if !marks.is_empty() {
            icons.push_str("<span class=\"tags\">");
            for mark in &marks {
                icons.push_str(&tag_icon(mark.icon, mark.color));
            }
            icons.push_str("</span>");
        }
        (shown, icons)
    }

    fn list(
        &mut self,
        kind: ListKind,
        items: &[ListItem],
        tight: bool,
        out: &mut String,
        depth: usize,
    ) {
        let (open, close) = match kind {
            ListKind::Bullet => ("<ul>".to_owned(), "</ul>"),
            ListKind::Task => ("<ul class=\"tasks\">".to_owned(), "</ul>"),
            ListKind::Ordered(1) => ("<ol>".to_owned(), "</ol>"),
            ListKind::Ordered(n) => (format!("<ol start=\"{n}\">"), "</ol>"),
        };
        out.push_str(&open);
        for item in items {
            if self.full() {
                break;
            }
            let class = if tight { "" } else { " class=\"loose\"" };
            match item.task {
                Some(checked) => {
                    let _ = write!(
                        out,
                        "<li{class}><input type=\"checkbox\" disabled{} aria-label=\"{}\"> ",
                        if checked { " checked" } else { "" },
                        if checked { "done" } else { "to do" }
                    );
                }
                None => {
                    let _ = write!(out, "<li{class}>");
                }
            }
            let bare = std::mem::replace(&mut self.cur.bare, tight);
            self.blocks(&item.blocks, out, depth + 1);
            self.cur.bare = bare;
            out.push_str("</li>");
        }
        out.push_str(close);
    }

    fn table(&mut self, table: &Table, out: &mut String) {
        let columns = std::iter::once(&table.header)
            .chain(&table.rows)
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .min(MAX_COLUMNS);
        if columns == 0 {
            return;
        }
        out.push_str("<div class=\"table-wrap\"><table>");
        if !table.header.is_empty() {
            out.push_str("<thead><tr>");
            for (c, cell) in table.header.iter().take(columns).enumerate() {
                self.cell("th", cell, table, c, out);
            }
            out.push_str("</tr></thead>");
        }
        out.push_str("<tbody>");
        for row in &table.rows {
            if self.full() {
                break;
            }
            out.push_str("<tr>");
            for (c, cell) in row.iter().take(columns).enumerate() {
                self.cell("td", cell, table, c, out);
            }
            out.push_str("</tr>");
        }
        out.push_str("</tbody></table></div>");
    }

    fn cell(&mut self, tag: &str, cell: &Cell, table: &Table, column: usize, out: &mut String) {
        let align = table.align.get(column).copied().unwrap_or_default();
        match align_css(align) {
            Some(a) => {
                let _ = write!(out, "<{tag} style=\"text-align:{a}\">");
            }
            None => {
                let _ = write!(out, "<{tag}>");
            }
        }
        self.runs(&cell.runs, out);
        let _ = write!(out, "</{tag}>");
    }

    // ---- inline ----

    fn runs(&mut self, runs: &[Run], out: &mut String) {
        for run in runs {
            self.run(run, out);
        }
    }

    fn run(&mut self, run: &Run, out: &mut String) {
        if run.image {
            if let Some(markup) = self.picture(run) {
                out.push_str(&markup);
            }
            return;
        }
        if run.math != Math::None {
            self.formula(run, out);
            return;
        }
        // The text, with line breaks.
        let mut inner = String::new();
        for (i, part) in run.text.split('\n').enumerate() {
            if i > 0 {
                inner.push_str("<br>");
            }
            inner.push_str(&escape(part));
        }
        if run.code {
            inner = format!("<code>{inner}</code>");
        }
        if run.bold {
            inner = format!("<strong>{inner}</strong>");
        }
        if run.italic {
            inner = format!("<em>{inner}</em>");
        }
        if run.underline {
            inner = format!("<u>{inner}</u>");
        }
        if run.strike {
            inner = format!("<s>{inner}</s>");
        }
        match run.script {
            Script::Sub => inner = format!("<sub>{inner}</sub>"),
            Script::Sup => inner = format!("<sup>{inner}</sup>"),
            Script::None => {}
        }
        let mut css = String::new();
        if let Some(color) = run.color {
            let _ = write!(css, "color:{};", css_color(color));
        }
        if let Some(bg) = run.highlight {
            let _ = write!(css, "background-color:{};", css_color(bg));
        }
        if let Some(size) = run.size_pt {
            let _ = write!(css, "font-size:{}pt;", size.clamp(1, 400));
        }
        if let Some(family) = run.family.as_deref().map(family_name) {
            if !family.is_empty() {
                let _ = write!(css, "font-family:'{family}',sans-serif;");
            }
        }
        if !css.is_empty() {
            inner = format!("<span style=\"{css}\">{inner}</span>");
        }
        if let Some(target) = &run.page_link {
            inner = self.page_link(target, &inner);
        } else if let Some(link) = run.link.as_deref().map(str::trim) {
            if is_web_link(link) {
                inner = format!(
                    "<a href=\"{}\" rel=\"noopener noreferrer\">{inner}</a>",
                    escape(link)
                );
            } else {
                inner = format!(
                    "<span class=\"link\" title=\"{}\">{inner}</span>",
                    escape(link)
                );
            }
        }
        out.push_str(&inner);
    }

    fn page_link(&self, target: &str, inner: &str) -> String {
        let resolved = self
            .input
            .links
            .map(|index| index.resolve(target, &self.cur.path));
        match resolved {
            Some(Resolved::Page(p) | Resolved::Ambiguous { chosen: p, .. }) => {
                match self.ids.get(p.id.as_str()) {
                    Some(n) => format!("<a class=\"plink\" href=\"#page-{n}\">{inner}</a>"),
                    None => format!(
                        "<span class=\"plink\" title=\"A page that is not in this file\">{inner}</span>"
                    ),
                }
            }
            _ => format!(
                "<span class=\"plink missing\" title=\"No page with this name\">{inner}</span>"
            ),
        }
    }

    /// An equation as an inline PNG whose alt text is its LaTeX source; a formula that cannot
    /// be typeset is written as its source in code.
    fn formula(&mut self, run: &Run, out: &mut String) {
        let display = run.math == Math::Display;
        let em = if display { BODY_SIZE * 1.2 } else { BODY_SIZE };
        let drawn = math_draw::draw(&run.text, display, em, 0x1F1F1F, FORMULA_SCALE)
            .ok()
            .and_then(|m| {
                png_data_uri(m.texture_width, m.texture_height, &m.rgba).map(|uri| (m, uri))
            });
        let source = notecraft_markdown::math::wrap(&run.text, run.math);
        match drawn {
            Some((m, uri)) if self.used() + out.len() + uri.len() < self.limit => {
                self.cur.pending += uri.len();
                let cls = if display { "math display" } else { "math" };
                let _ = write!(
                    out,
                    "<img class=\"{cls}\" src=\"{uri}\" alt=\"{alt}\" title=\"{alt}\" width=\"{w}\" height=\"{h}\" style=\"vertical-align:-{d}px\">",
                    alt = escape(&source),
                    w = num(m.width),
                    h = num(m.ascent + m.descent),
                    d = num(m.descent)
                );
            }
            Some(_) => {
                self.left_out += 1;
                let _ = write!(
                    out,
                    "<code class=\"math-source\">{}</code>",
                    escape(&source)
                );
            }
            None => {
                let _ = write!(
                    out,
                    "<code class=\"math-source\">{}</code>",
                    escape(&source)
                );
            }
        }
    }

    // ---- pictures and files ----

    /// `;z-index:N` for the container or placed object `id` when the page has its own paint
    /// order, else nothing.
    fn z_style(&self, id: &str) -> String {
        self.cur
            .ranks
            .get(id)
            .map_or_else(String::new, |rank| format!(";z-index:{rank}"))
    }

    /// [`Self::z_style`] for the placed picture or file `kind`, `link`, `nth`.
    fn object_z_style(&self, kind: ObjectKind, link: &str, nth: usize) -> String {
        self.cur
            .objects
            .iter()
            .find(|o| o.is(kind, link, nth))
            .map_or_else(String::new, |o| self.z_style(&o.id))
    }

    fn place_of(&self, kind: ObjectKind, link: &str, nth: usize) -> Option<(f32, f32)> {
        self.cur
            .objects
            .iter()
            .find(|o| o.is(kind, link, nth))
            .map(|o| (o.pos.x, o.pos.y))
    }

    /// The markup of a picture in the flow, or `None` when it has a place of its own (it then
    /// goes to the page's placed objects).
    fn picture(&mut self, run: &Run) -> Option<String> {
        let link = run.link.clone().unwrap_or_default();
        let alt = if run.text.trim().is_empty() {
            file_name(&link)
        } else {
            run.text.clone()
        };
        let nth = {
            let seen = self.cur.picture_counts.entry(link.clone()).or_insert(0);
            *seen += 1;
            *seen - 1
        };
        let place = self.place_of(ObjectKind::Picture, &link, nth);
        let pending_before = self.cur.pending;
        let loaded = self.load(&link);
        let (markup, size) = match loaded {
            Ok((uri, (w, h))) => {
                let wanted = run.image_width.map_or(w as f32, f32::from);
                let scale = if w > 0 { wanted / w as f32 } else { 1.0 };
                let (dw, dh) = ((w as f32 * scale).max(1.0), (h as f32 * scale).max(1.0));
                (
                    format!(
                        "<img class=\"picture\" src=\"{uri}\" alt=\"{}\" width=\"{}\" height=\"{}\">",
                        escape(&alt),
                        num(dw),
                        num(dh)
                    ),
                    (dw, dh),
                )
            }
            Err(why) => (
                format!(
                    "<span class=\"missing-picture\">Picture not shown: {} ({})</span>",
                    escape(&alt),
                    escape(&why)
                ),
                (320.0, 72.0),
            ),
        };
        match place {
            Some((x, y)) => {
                // The placed markup counts for itself from here.
                self.cur.pending = pending_before;
                let _ = write!(
                    self.cur.placed,
                    "<figure class=\"placed\" style=\"left:{}px;top:{}px{}\">{markup}</figure>",
                    num(x),
                    num(y),
                    self.object_z_style(ObjectKind::Picture, &link, nth)
                );
                self.cur.extent.0 = self.cur.extent.0.max(x + size.0);
                self.cur.extent.1 = self.cur.extent.1.max(y + size.1);
                None
            }
            None => Some(markup),
        }
    }

    /// The data URI and pixel size of the picture `link`, or why it is not shown.
    fn load(&mut self, link: &str) -> Result<(String, (u32, u32)), String> {
        if !objects::is_file_link(link) {
            return Err("pictures from the web are not loaded".to_owned());
        }
        let asset = self.input.assets.asset(&self.cur.id, link)?;
        if asset.bytes.len() > MAX_PICTURE_BYTES {
            return Err("the picture is too large to embed".to_owned());
        }
        let size = dimensions(&asset).unwrap_or((FALLBACK_SIZE.0 as u32, FALLBACK_SIZE.1 as u32));
        let uri_len = asset.bytes.len().div_ceil(3) * 4 + 40;
        if self.used() + uri_len > self.limit {
            self.left_out += 1;
            return Err("left out: the file would pass its size limit".to_owned());
        }
        let uri = format!("data:{};base64,{}", asset.mime, base64(&asset.bytes));
        self.cur.pending += uri.len();
        Ok((uri, size))
    }

    /// The data URI of the attached file `link`, or why it stays icon and name. Counts the file
    /// in `files_embedded` or `files_left_out`.
    fn embed_file(&mut self, link: &str, name: &str) -> Option<String> {
        let opts = self.input.options;
        let bytes = if objects::is_file_link(link) {
            self.input
                .assets
                .file(&self.cur.id, link, opts.max_file_bytes)
                .ok()
        } else {
            None
        };
        let fits = bytes.as_ref().is_some_and(|b| {
            b.len() <= opts.max_file_bytes
                && self.files_bytes + b.len() <= opts.max_files_total
                && self.used() + b.len().div_ceil(3) * 4 + 80 <= self.limit
        });
        let Some(bytes) = bytes.filter(|_| fits) else {
            self.files_left_out += 1;
            return None;
        };
        let uri = format!(
            "data:{};base64,{}",
            super::write::mime_for(name),
            base64(&bytes)
        );
        self.files_bytes += bytes.len();
        self.files_embedded += 1;
        self.cur.pending += uri.len();
        Some(uri)
    }

    /// A file attachment: icon and name, and a download link with the file inside when it is
    /// small enough (see [`HtmlOptions::max_file_bytes`]).
    fn file(&mut self, run: &Run, out: &mut String) {
        let link = run.link.clone().unwrap_or_default();
        let name = run.text.trim().to_owned();
        let nth = {
            let seen = self.cur.file_counts.entry(link.clone()).or_insert(0);
            *seen += 1;
            *seen - 1
        };
        let place = self.place_of(ObjectKind::File, &link, nth);
        let ext: String = file_name(&link)
            .rsplit_once('.')
            .map(|(_, e)| e.chars().take(4).collect::<String>().to_uppercase())
            .unwrap_or_default();
        let download = file_name(&link);
        let download = if download.is_empty() {
            name.clone()
        } else {
            download
        };
        let embedded = self.embed_file(&link, &download);
        let inner = format!(
            "<svg class=\"file-icon\" xmlns=\"http://www.w3.org/2000/svg\" width=\"26\" height=\"32\" viewBox=\"0 0 26 32\" aria-hidden=\"true\"><path d=\"M1 1H18L25 8V31H1Z\" fill=\"none\" stroke=\"#1b5faa\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/><path d=\"M18 1V8H25\" fill=\"none\" stroke=\"#1b5faa\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/><text x=\"13\" y=\"24\" text-anchor=\"middle\" font-size=\"7\" fill=\"#1b5faa\" font-family=\"sans-serif\">{}</text></svg><span class=\"file-name\">{}</span>",
            escape(&ext),
            escape(&name)
        );
        let markup = match embedded {
            Some(uri) => format!(
                "<div class=\"file\" title=\"{}\"><a class=\"file-link\" download=\"{}\" href=\"{uri}\">{inner}</a></div>",
                escape(&link),
                escape(&download)
            ),
            None => format!(
                "<div class=\"file\" title=\"{}\">{inner}</div>",
                escape(&link)
            ),
        };
        match place {
            Some((x, y)) => {
                let _ = write!(
                    self.cur.placed,
                    "<div class=\"placed\" style=\"left:{}px;top:{}px{}\">{markup}</div>",
                    num(x),
                    num(y),
                    self.object_z_style(ObjectKind::File, &link, nth)
                );
                self.cur.extent.0 = self.cur.extent.0.max(x + 300.0);
                self.cur.extent.1 = self.cur.extent.1.max(y + 44.0);
            }
            None => out.push_str(&markup),
        }
    }
}

/// The CSS for a page's background color and rules, and whether the page is dark.
fn page_look(style: &PageStyle) -> (String, bool) {
    let mut css = String::new();
    let mut dark = false;
    if let Some([r, g, b, _]) = style.color {
        let _ = write!(css, "background-color:{};", hex([r, g, b]));
        let lum = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
        dark = lum < 255.0 * 0.4;
    }
    let rule = style
        .rule_color
        .map_or_else(|| hex([0xC8, 0xD4, 0xE3]), |c| hex([c[0], c[1], c[2]]));
    let s = style.rule_lines.spacing();
    if s > 0.0 && s.is_finite() {
        let s = num(s);
        match style.rule_lines.kind() {
            RuleKind::None => {}
            RuleKind::Lines => {
                let _ = write!(
                    css,
                    "background-image:linear-gradient(to bottom,transparent calc({s}px - 1px),{rule} calc({s}px - 1px));background-size:100% {s}px;"
                );
            }
            RuleKind::Grid => {
                let _ = write!(
                    css,
                    "background-image:linear-gradient(to bottom,transparent calc({s}px - 1px),{rule} calc({s}px - 1px)),linear-gradient(to right,transparent calc({s}px - 1px),{rule} calc({s}px - 1px));background-size:100% {s}px,{s}px 100%;"
                );
            }
            RuleKind::Dots => {
                let half = num(style.rule_lines.spacing() / 2.0);
                let _ = write!(
                    css,
                    "background-image:radial-gradient(circle,{rule} 1px,transparent 1.5px);background-size:{s}px {s}px;background-position:-{half}px -{half}px;"
                );
            }
        }
    }
    (css, dark)
}

const CSS: &str = "\
:root{color-scheme:light}\n\
*{box-sizing:border-box}\n\
body{margin:0;padding:16px;background:#e9edf2;color:#1f1f1f;font-family:'Segoe UI',system-ui,-apple-system,'Helvetica Neue',Arial,sans-serif;font-size:11pt;line-height:1.4}\n\
main{display:flex;flex-direction:column;align-items:center;gap:24px}\n\
.toc{background:#fff;border:1px solid #bfbfbf;border-radius:4px;padding:8px 24px;min-width:320px}\n\
.toc h2{font-size:12pt;margin:8px 0}\n\
.page{position:relative;background-color:#fff;border:1px solid #bfbfbf;box-shadow:0 1px 4px rgba(0,0,0,.15);overflow:hidden;max-width:none}\n\
.page.dark{color:#f0f0f0}\n\
.page.dark a{color:#8ab4f8}\n\
.title{position:absolute;left:48px;top:36px;right:48px}\n\
.title h1{font-size:20pt;font-weight:400;margin:0 0 4px;padding-bottom:4px;border-bottom:1px solid #bfbfbf;display:inline-block;min-width:384px}\n\
.when{margin:4px 0 0;font-size:10pt;color:#6b6b6b}\n\
.when span+span{margin-left:24px}\n\
.margin{position:absolute;top:0;bottom:0;width:1px;background:#e09a9a}\n\
.container.placed,.placed{position:absolute}\n\
.container{margin-bottom:.8em;max-width:100%}\n\
p{margin:0 0 .6em}\n\
h2,h3,h4,h5,h6{margin:.35em 0 .3em;font-weight:700;line-height:1.3}\n\
h2.lv1{font-size:2em}h3.lv2{font-size:1.6em}h4.lv3{font-size:1.3em}h5.lv4{font-size:1.15em}h6.lv5{font-size:1.05em}h6.lv6{font-size:1em}\n\
a{color:#1b5faa}\n\
.plink{color:#1b5faa}.plink.missing,.link{color:#6b6b6b}\n\
ul,ol{margin:0 0 .4em;padding-left:28px}\n\
li>p{margin:0}li.loose{margin-bottom:.3em}\n\
ul.tasks{list-style:none;padding-left:4px}\n\
ul.tasks input{margin:0 6px 0 0;vertical-align:middle}\n\
blockquote{margin:0 0 .6em;padding-left:14px;border-left:3px solid #bfbfbf}\n\
hr{border:0;border-top:1px solid #bfbfbf;margin:.5em 0 .9em}\n\
pre{margin:0 0 .6em;padding:8px;background:#f0f0f0;border-radius:3px;overflow:auto;font-size:.9em}\n\
pre.raw{color:#6b6b6b}\n\
code{font-family:Consolas,'DejaVu Sans Mono',Menlo,monospace}\n\
p code,li code,td code,th code{background:#f0f0f0;padding:0 3px;border-radius:2px}\n\
pre code{background:none;padding:0}\n\
.table-wrap{overflow:auto;margin:0 0 .6em}\n\
table{border-collapse:collapse}\n\
th,td{border:1px solid #bfbfbf;padding:6px;vertical-align:top;text-align:left}\n\
th{background:#f0f0f0}\n\
.tags{display:inline-flex;gap:3px;margin-right:6px;vertical-align:-3px}\n\
.tag{width:1.05em;height:1.05em}\n\
img.picture{max-width:100%;height:auto}\n\
img.math{vertical-align:middle}img.math.display{display:block;margin:.4em auto}\n\
.missing-picture{display:inline-block;padding:8px;border:1px solid #bfbfbf;border-radius:4px;background:#f2f2f2;color:#6b6b6b;font-size:.85em;max-width:320px}\n\
.file{display:inline-flex;align-items:center;gap:8px;min-width:180px;max-width:360px;padding:6px 8px;border:1px solid #bfbfbf;border-radius:4px;background:#f2f2f2;margin:0 0 .6em}\n\
.file-name{font-size:.85em;overflow-wrap:anywhere}\n\
.file-link{display:inline-flex;align-items:center;gap:8px;color:inherit;text-decoration:none}\n\
.file-link:hover .file-name{text-decoration:underline}\n\
figure.placed{margin:0}\n\
svg.ink{position:absolute;left:0;top:0;pointer-events:none;overflow:visible}\n\
.limit{max-width:720px;padding:8px 12px;border:1px solid #e09a9a;border-radius:4px;background:#fff}\n\
@media print{body{background:#fff;padding:0}.page{box-shadow:none;border:0;break-after:page}.toc{display:none}}\n";
