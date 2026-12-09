//! NoteCraft L4: map NoteCraft pages to the OneNote tree.
//!
//! This is the reverse of `notecraft-onenote-import` (docs/onenote-write.md sections 1.8 and
//! 1.10). Pages are NoteCraft markdown text; the result is the reader's OneNote tree
//! ([`notecraft_onenote::tree`]), which `notecraft_onenote::write` turns into `.one`,
//! `.onetoc2`, and `.onepkg` bytes. Whatever has no OneNote form, or only an approximate one,
//! is listed in the [`ExportReport`]; an export is never lossy in silence.
//!
//! There is no file I/O here (pictures come through the [`Media`] trait), so the crate builds
//! for wasm32.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
#![forbid(unsafe_code)]

mod html;
mod links;
mod math;
mod native;

pub use links::{LinkMap, LinkTarget};

use notecraft_markdown::{
    parse, parse_frontmatter, tags::scan_tags, Align, Block, BlockKind, ListItem as MdListItem,
    ListKind, Math, Run, Script, TagDef, TagIcon, TagSet,
};
use notecraft_onenote::model::sniff_image;
use notecraft_onenote::observed::shape::{outline as shape_outline, InkShape};
use notecraft_onenote::tree::{
    CharFormat, ElementContent, EmbeddedFile, Image, InkGroup, InkPen, InkStroke, ListItem,
    NoteTag, Notebook, NotebookEntry, Outline, OutlineChild, OutlineElement, Page, PageContent,
    PageRules, Rgb, RichText, RuleSet, Section, SectionGroup, Table, TableCell, TextRun, UnixTime,
};
use notecraft_onenote::write::cabw::Pack;
use notecraft_onenote::write::notebook::write_package;
use notecraft_onenote::write::{NoteKind, WriteError, WriteOptions, Written};
use std::sync::Arc;

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 4;

/// Deepest nesting of blocks the mapping follows (deeper content is flattened into text).
const MAX_DEPTH: usize = 24;
/// Half inches per pixel at 96 dpi (OneNote measures in half inches).
const HALF_INCH_PER_PX: f32 = 1.0 / 48.0;

/// Where pictures come from: the page's link target, as written in the markdown, and the
/// `scope` of the section the page is in ([`ExportSection::scope`]), which says where relative
/// targets start.
pub trait Media {
    fn read(&self, scope: &str, target: &str) -> Option<Vec<u8>>;
}

/// No pictures at all.
pub struct NoMedia;

impl Media for NoMedia {
    fn read(&self, _scope: &str, _target: &str) -> Option<Vec<u8>> {
        None
    }
}

impl<F: Fn(&str, &str) -> Option<Vec<u8>>> Media for F {
    fn read(&self, scope: &str, target: &str) -> Option<Vec<u8>> {
        self(scope, target)
    }
}

/// One page to export.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportPage {
    pub title: String,
    /// 1 for a page, 2 for a subpage, 3 for a sub-subpage.
    pub level: u8,
    pub created: Option<UnixTime>,
    pub modified: Option<UnixTime>,
    /// The page text (frontmatter and markdown).
    pub source: String,
    /// The ink strokes of the page's canvas block, already in OneNote's units and pens
    /// (hundredths of a millimeter from the page origin; docs/onenote-write.md section 17).
    pub ink: Vec<InkStroke>,
    /// Strokes of `ink` whose texture (pencil, rainbow, and the like) became a plain color.
    pub ink_textured: usize,
    /// The shapes of the page's canvas block that OneNote's Shapes gallery has (docs/
    /// onenote-write.md section 18), already in OneNote's units.
    pub shapes: Vec<ExportShape>,
    /// One line for each shape or shape detail the page lost or approximated before this
    /// mapping (a shape OneNote has no kind for, written as ink; a fill; a rotation).
    pub shape_notes: Vec<String>,
    /// Where the text of the page starts, in page units (1/96 inch) from the page origin: the
    /// place of its first container, or the flow origin. `None` is the flow origin.
    pub text_origin: Option<(i32, i32)>,
    /// Path of the page from the notebook folder (`Work/Plan.md`): where `[[Page]]` links on
    /// it are resolved from. Empty when the page has no place in a notebook.
    pub path: String,
    /// The GUID the page gets in the file (docs/onenote-write.md section 24.2), when it is
    /// already known; a page without one is given one when it is written.
    pub guid: Option<String>,
    /// Every page a `[[link]]` can point to. Without it page links are written as text.
    pub links: Option<Arc<LinkMap>>,
}

/// A shape of the Shapes gallery to write: its kind and box, and the pen of its outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportShape {
    pub shape: InkShape,
    pub pen: InkPen,
}

/// Where the text of a page starts when it flows, in page units: the left edge of the text
/// column and the top of the text, below the title area (the canvas's own constants,
/// `canvas/flow.rs`).
pub const FLOW_ORIGIN: (i32, i32) = (48, 124);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportSection {
    pub name: String,
    /// The GUID the section gets (the file identity), when it is already known.
    pub guid: Option<String>,
    /// Handed to [`Media::read`]: for example the section's folder. Empty when not needed.
    pub scope: String,
    pub color: Option<(u8, u8, u8)>,
    pub pages: Vec<ExportPage>,
    /// The tag gallery the `#name` tags of the pages are looked up in; `None` means the
    /// default gallery (a name it does not know still becomes a tag, named after the slug).
    pub tags: Option<TagSet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportGroup {
    pub name: String,
    pub color: Option<(u8, u8, u8)>,
    pub sections: Vec<ExportSection>,
    pub groups: Vec<ExportGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportNotebook {
    pub name: String,
    pub color: Option<(u8, u8, u8)>,
    pub sections: Vec<ExportSection>,
    pub groups: Vec<ExportGroup>,
}

/// What kind of loss an [`ExportItem`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReportKind {
    /// A markdown construct with no OneNote form, written as plain text.
    ConstructAsText,
    /// A markdown construct OneNote has no form for, written as the look a OneNote user would
    /// make (footnotes, a definition list, a simple HTML block; docs/onenote-write.md section 22).
    Emulated,
    /// A link whose target is not an address OneNote opens (a relative path or an anchor): the
    /// text is written and the target is not.
    LinkTargetNotWritten,
    /// A file link whose text is not the name of the file: OneNote shows the file name.
    FileNameApproximated,
    /// An equation written as its LaTeX text.
    EquationAsText,
    /// A picture whose bytes were not available.
    PictureMissing,
    /// Table column alignment has no cell property in the specification.
    TableAlignmentNotWritten,
    /// Color or highlight outside what the property takes, or other approximations.
    Approximated,
    /// A section or group color: OneNote keeps it in the table of contents.
    ColorNotWritten,
    /// The writer dropped something (see the detail).
    Dropped,
    /// Ink strokes whose texture became a plain pen (OneNote has no textured pens).
    InkApproximated,
    /// A shape OneNote's Shapes gallery has no kind for (written as an ink outline), or a shape
    /// detail OneNote has no form for (a fill, a rotation).
    ShapeApproximated,
    /// Page color or rule lines OneNote has no exact form for.
    PageLookApproximated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportItem {
    pub kind: ReportKind,
    /// Section and page title, or empty.
    pub page: String,
    pub detail: String,
}

/// Everything the export could not express, by kind and page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportReport {
    pub items: Vec<ExportItem>,
}

impl ExportReport {
    fn push(&mut self, kind: ReportKind, page: &str, detail: impl Into<String>) {
        self.items.push(ExportItem {
            kind,
            page: page.to_owned(),
            detail: detail.into(),
        });
    }

    /// Count of items per kind, in kind order.
    pub fn counts(&self) -> Vec<(ReportKind, usize)> {
        let mut v: Vec<(ReportKind, usize)> = Vec::new();
        for i in &self.items {
            match v.iter_mut().find(|(k, _)| *k == i.kind) {
                Some((_, n)) => *n += 1,
                None => v.push((i.kind, 1)),
            }
        }
        v.sort_unstable();
        v
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Plain text lines for a report page: one line per kind with the count, then each item by
    /// name (the page, section, or `(notebook)`) and what it is, so a count is never left
    /// unexplained. Identical items are listed once.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (k, n) in self.counts() {
            out.push(format!("{}: {n}", kind_text(k)));
            let mut items: Vec<String> = self
                .items
                .iter()
                .filter(|i| i.kind == k)
                .map(|i| {
                    let name = if i.page.is_empty() {
                        "(notebook)"
                    } else {
                        i.page.as_str()
                    };
                    let detail = i.detail.trim();
                    if detail.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{name}: {detail}")
                    }
                })
                .collect();
            items.sort_unstable();
            items.dedup();
            for item in items.into_iter().take(50) {
                out.push(format!("  {item}"));
            }
        }
        out
    }
}

/// The words for a kind of report line.
pub fn kind_label(k: ReportKind) -> &'static str {
    kind_text(k)
}

fn kind_text(k: ReportKind) -> &'static str {
    match k {
        ReportKind::ConstructAsText => "Markdown construct written as plain text",
        ReportKind::Emulated => "Markdown construct written as its OneNote look-alike",
        ReportKind::LinkTargetNotWritten => "Link target not written",
        ReportKind::FileNameApproximated => "Attachment shown under its file name",
        ReportKind::EquationAsText => "Equation written as text",
        ReportKind::PictureMissing => "Picture not written",
        ReportKind::TableAlignmentNotWritten => "Table alignment not written",
        ReportKind::Approximated => "Approximated",
        ReportKind::ColorNotWritten => "Color kept in the table of contents only",
        ReportKind::Dropped => "Not written",
        ReportKind::InkApproximated => "Ink textures written as plain pens",
        ReportKind::ShapeApproximated => "Shapes written as ink or without a fill or rotation",
        ReportKind::PageLookApproximated => "Rule lines written as the nearest OneNote preset",
    }
}

/// Whether a link target is an address OneNote can open from a field code: a web, mail, or file
/// address with a scheme. A relative path or a bare anchor means nothing outside the notebook.
fn is_web_target(t: &str) -> bool {
    let lower = t.trim().to_ascii_lowercase();
    [
        "http://", "https://", "mailto:", "ftp://", "file://", "onenote:",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
}

fn rgb(c: u32) -> Rgb {
    Rgb(
        ((c >> 16) & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        (c & 0xFF) as u8,
    )
}

struct Mapper<'a> {
    media: &'a dyn Media,
    tags: &'a TagSet,
    scope: String,
    report: &'a mut ExportReport,
    page: String,
    /// The text the blocks being mapped were parsed from (their spans index it).
    src: String,
    /// Footnote definitions of the page, and the labels in the order they are first used.
    foot_defs: Vec<native::FootnoteDef>,
    foot_labels: Vec<String>,
    foot_order: Vec<String>,
    /// References `[^label]` are replaced by numbers (off while the notes themselves are
    /// written).
    foot_on: bool,
    /// The pages a page link can point to, and the path links are resolved from.
    links: Option<Arc<LinkMap>>,
    from: String,
}

fn text_of(runs: &[TextRun]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

fn rich(runs: Vec<TextRun>, style: Option<(&str, CharFormat)>) -> RichText {
    let mut rt = RichText {
        text: text_of(&runs),
        runs,
        ..RichText::default()
    };
    if let Some((name, f)) = style {
        rt.style = Some(name.to_owned());
        rt.style_format = Some(f);
    }
    rt
}

/// An outline element. OutlineElementChildLevel is the indentation of the children relative to
/// the element ([MS-ONE] 2.3.8, MUST be at least 1), not the depth of the element: every
/// element of OneNote's own files has 1 (observed), the nesting is the tree.
fn element(content: Vec<ElementContent>, _depth: usize) -> OutlineElement {
    OutlineElement {
        child_level: Some(1),
        content,
        ..OutlineElement::default()
    }
}

fn style_format(size_half_points: u16, bold: bool, italic: bool, font: &str) -> CharFormat {
    CharFormat {
        bold,
        italic,
        size: Some(size_half_points),
        font: Some(font.to_owned()),
        ..CharFormat::default()
    }
}

/// The NoteTagShape ([MS-ONE] 2.3.86) that draws a gallery icon.
fn shape_of(def: &TagDef) -> u16 {
    match (def.slug.as_str(), def.icon) {
        ("todo-1", _) => 28,
        ("todo-2", _) => 30,
        (_, TagIcon::Checkbox) => 3,
        (_, TagIcon::Star) => 13,
        (_, TagIcon::Question) => 15,
        (_, TagIcon::Marker) => {
            if def.highlight.is_some() {
                0
            } else {
                13
            }
        }
        (_, TagIcon::Person) => 18,
        (_, TagIcon::Pin) => 22,
        (_, TagIcon::Phone) => 109,
        (_, TagIcon::Globe) => 124,
        (_, TagIcon::Bulb) => 21,
        (_, TagIcon::Key) => 27,
        (_, TagIcon::Alert) => 17,
        ("project-a", _) => 102,
        ("project-b", _) => 103,
        (_, TagIcon::Flag) => 14,
        (_, TagIcon::Film) => 122,
        (_, TagIcon::Book) => 132,
        (_, TagIcon::Note) => 121,
        (_, TagIcon::Quote) => 123,
        (_, TagIcon::Pencil) => 136,
        (_, TagIcon::Chat) => 24,
        (_, TagIcon::Mail) => 106,
        (_, TagIcon::Calendar) => 19,
        (_, TagIcon::Callback) => 110,
        (_, TagIcon::Briefcase) => 118,
        (_, TagIcon::Heart) => 142,
        (_, TagIcon::Dot) => 36,
    }
}

/// The OneNote note tag of a gallery tag. The identity (ActionItemType, 0 to 99) is the place
/// in the default gallery for a default tag (observed: To Do is 0, Important is 1), and 30 and
/// up for a custom tag.
fn note_tag_of(def: &TagDef, set: &TagSet) -> NoteTag {
    let defaults = notecraft_markdown::default_tags();
    let ident = match defaults.iter().position(|d| d.slug == def.slug) {
        Some(i) => i as u16,
        None => {
            let at = set.custom().position(|c| c.slug == def.slug).unwrap_or(0);
            (30 + at).min(99) as u16
        }
    };
    NoteTag {
        shape: shape_of(def),
        action_item_type: ident,
        label: Some(def.name.clone()),
        task: false,
        checkable: def.icon == TagIcon::Checkbox,
        highlight: def.highlight.map(rgb),
        text_color: def.font_color.map(rgb),
        ..NoteTag::default()
    }
}

/// A tag the gallery does not know: named after its slug, with a plain dot.
fn unknown_note_tag(slug: &str, set: &TagSet) -> NoteTag {
    let mut label: String = slug.replace(['-', '_'], " ");
    if let Some(first) = label.chars().next() {
        let rest: String = label.chars().skip(1).collect();
        label = format!("{}{rest}", first.to_uppercase());
    }
    let at = 30 + set.custom_count().min(40);
    NoteTag {
        shape: 36,
        action_item_type: (at as u16).min(99),
        label: Some(label),
        ..NoteTag::default()
    }
}

/// Underscores in the line written for a thematic break.
const RULE_LEN: usize = 60;

/// The most tags OneNote keeps on one paragraph ([MS-ONE] 2.2.88).
const MAX_TAGS_ON_PARAGRAPH: usize = 9;

impl Mapper<'_> {
    fn note(&mut self, kind: ReportKind, detail: impl Into<String>) {
        let page = self.page.clone();
        self.report.push(kind, &page, detail);
    }

    /// The inline `#name` tags of a paragraph become note tags on it (the reverse of the
    /// import, which writes `#slug ` in front of a tagged paragraph): the tag text is taken out
    /// of the runs. A tag over the limit of nine per paragraph stays text.
    fn split_tags(&mut self, runs: &[Run]) -> (Vec<Run>, Vec<NoteTag>) {
        let mut out: Vec<Run> = Vec::with_capacity(runs.len());
        let mut tags: Vec<NoteTag> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let mut removed = false;
        for (ri, r) in runs.iter().enumerate() {
            let plain = !r.code
                && !r.image
                && r.link.is_none()
                && r.page_link.is_none()
                && r.math == Math::None;
            if !plain || !r.text.contains('#') {
                out.push(r.clone());
                continue;
            }
            let prev_space = ri == 0
                || ri
                    .checked_sub(1)
                    .and_then(|i| runs.get(i))
                    .and_then(|p| p.text.chars().last())
                    .is_none_or(char::is_whitespace);
            let mut text = String::new();
            let mut at = 0usize;
            for t in scan_tags(&r.text, 0) {
                let (start, end) = (t.span.start, t.span.end);
                if start == 0 && !prev_space {
                    continue;
                }
                if !seen.contains(&t.name) {
                    if tags.len() >= MAX_TAGS_ON_PARAGRAPH {
                        continue;
                    }
                    let tag = match self.tags.get(&t.name) {
                        Some(def) => note_tag_of(def, self.tags),
                        None => unknown_note_tag(&t.name, self.tags),
                    };
                    seen.push(t.name.clone());
                    tags.push(tag);
                }
                text.push_str(r.text.get(at..start).unwrap_or(""));
                at = end;
                // One space after the tag goes with it.
                if r.text.get(at..).is_some_and(|rest| rest.starts_with(' ')) {
                    at += 1;
                }
                removed = true;
            }
            text.push_str(r.text.get(at..).unwrap_or(""));
            let mut run = r.clone();
            run.text = text;
            if !run.text.is_empty() {
                out.push(run);
            }
        }
        if removed {
            if let Some(last) = out.last_mut() {
                let keep = last.text.trim_end_matches(' ').len();
                last.text.truncate(keep);
            }
            out.retain(|r| !r.text.is_empty() || r.image);
        }
        (out, tags)
    }

    /// Runs of a paragraph: text runs, and the pictures and files that go after the text.
    fn inline(&mut self, runs: &[Run], base: &CharFormat) -> (Vec<TextRun>, Vec<ElementContent>) {
        let mut out: Vec<TextRun> = Vec::new();
        let mut images: Vec<ElementContent> = Vec::new();
        for r in runs {
            if r.image {
                let data = r
                    .link
                    .as_deref()
                    .and_then(|t| self.media.read(&self.scope, t));
                match data {
                    Some(d) => {
                        let format = sniff_image(&d);
                        images.push(ElementContent::Image(Image {
                            format,
                            data: Some(Arc::new(d)),
                            alt_text: Some(r.text.clone()).filter(|t| !t.is_empty()),
                            // The name without the store's content-hash prefix, as the
                            // picture was named before NoteCraft stored it.
                            file_name: r.link.as_deref().and_then(|t| {
                                links::attachment_name(t)
                                    .or_else(|| t.rsplit('/').next().map(str::to_owned))
                            }),
                            hyperlink: None,
                            width: r.image_width.map(|w| f32::from(w) * HALF_INCH_PER_PX),
                            height: None,
                            max_width: None,
                            max_height: None,
                            x: None,
                            y: None,
                            is_background: false,
                            tags: Vec::new(),
                        }));
                    }
                    None => {
                        self.note(
                            ReportKind::PictureMissing,
                            r.link.clone().unwrap_or_default(),
                        );
                        out.push(TextRun {
                            text: r.text.clone(),
                            format: base.clone(),
                        });
                    }
                }
                continue;
            }
            let mut f = base.clone();
            f.bold |= r.bold;
            f.italic |= r.italic;
            f.underline |= r.underline;
            f.strikethrough |= r.strike;
            match r.script {
                Script::Sub => f.subscript = true,
                Script::Sup => f.superscript = true,
                Script::None => {}
            }
            if r.code {
                f.font = Some("Consolas".to_owned());
            }
            if let Some(h) = r.highlight {
                f.highlight = Some(rgb(h));
            }
            if let Some(c) = r.color {
                f.color = Some(rgb(c));
            }
            if let Some(s) = r.size_pt {
                f.size = Some(s.saturating_mul(2));
            }
            if let Some(fam) = &r.family {
                f.font = Some(fam.clone());
            }
            if r.math != Math::None {
                // An equation inside a line of text: no sample shows how OneNote keeps one
                // among ordinary runs, so it is written as linear UnicodeMath text in math
                // runs (docs/onenote-write.md section 22.5). One that cannot be read keeps
                // its LaTeX.
                match math::linear_text(&r.text) {
                    Some(linear) => {
                        let mut mf = math::linear_format();
                        mf.size = f.size;
                        self.note(ReportKind::EquationAsText, "inline equation as linear text");
                        out.push(TextRun {
                            text: linear,
                            format: mf,
                        });
                    }
                    None => {
                        f.math = true;
                        self.note(ReportKind::EquationAsText, r.text.clone());
                        out.push(TextRun {
                            text: r.text.clone(),
                            format: f,
                        });
                    }
                }
                continue;
            }
            if self.foot_on && !r.code && r.link.is_none() && r.page_link.is_none() {
                let pieces = native::split_refs(&r.text, &self.foot_labels);
                if pieces.iter().any(|(_, is_ref)| *is_ref) {
                    for (piece, is_ref) in pieces {
                        if is_ref {
                            let n = self.foot_number(piece);
                            let mut sup = f.clone();
                            sup.superscript = true;
                            out.push(TextRun {
                                text: n.to_string(),
                                format: sup,
                            });
                        } else {
                            out.push(TextRun {
                                text: piece.to_owned(),
                                format: f.clone(),
                            });
                        }
                    }
                    continue;
                }
            }
            let mut text = if r.text == "\n" {
                "\u{000B}".to_owned()
            } else {
                r.text.clone()
            };
            if let Some(p) = &r.page_link {
                // A page link is a OneNote page link (docs/onenote-write.md section 24.1); one
                // that points to nothing is its source text, which the import reads as a link
                // again (24.3).
                match self.page_address(p) {
                    Some(address) => {
                        f.hyperlink = true;
                        f.link = Some(address);
                    }
                    None => text = links::source_form(p, &r.text),
                }
            } else if let Some(l) = &r.link {
                if is_web_target(l) {
                    // The target goes in the text as a field code (observed, docs/onenote-import.md
                    // 13.4); the writer adds the code to the first run of the link.
                    f.hyperlink = true;
                    f.link = Some(l.clone());
                } else if let Some(address) = links::file_address(l) {
                    // A file outside the notebook: an ordinary hyperlink.
                    f.hyperlink = true;
                    f.link = Some(address);
                } else if let Some(file) = self.attachment(l, &r.text) {
                    // A file in the notebook: an embedded file, whose bytes go in the file data
                    // store (24.4). The link text is the file's name in OneNote.
                    images.push(ElementContent::File(file));
                    continue;
                } else {
                    self.note(ReportKind::LinkTargetNotWritten, l.clone());
                }
            }
            out.push(TextRun { text, format: f });
        }
        (out, images)
    }

    /// The `onenote:` address of the page `[[target]]` points to, when the page is known.
    fn page_address(&self, target: &str) -> Option<String> {
        self.links.as_ref()?.onenote_link(target, &self.from)
    }

    /// A file the page links to as an embedded file: its bytes from the media, its name from the
    /// link. `None` when the bytes are not there.
    fn attachment(&mut self, link: &str, shown: &str) -> Option<EmbeddedFile> {
        let name = links::attachment_name(link)?;
        let data = self.media.read(&self.scope, link)?;
        let shown = shown.trim();
        if !shown.is_empty() && shown != name {
            self.note(
                ReportKind::FileNameApproximated,
                format!("{shown} is shown as {name}"),
            );
        }
        Some(EmbeddedFile {
            extension: links::extension_of(&name),
            // OneNote always writes the full path the file had (observed); NoteCraft keeps
            // none, so a drive path made from the name stands in (docs/onenote-write.md 25).
            source_path: Some(format!("C:\\{name}")),
            name: Some(name),
            data: Some(Arc::new(data)),
            ..EmbeddedFile::default()
        })
    }

    fn paragraph(
        &mut self,
        runs: &[Run],
        style: Option<(&str, CharFormat)>,
        level: usize,
    ) -> OutlineElement {
        let base = style
            .as_ref()
            .map(|(_, f)| CharFormat {
                bold: f.bold,
                italic: f.italic,
                size: f.size,
                font: f.font.clone(),
                ..CharFormat::default()
            })
            .unwrap_or_default();
        if style.is_none() {
            if let Some(e) = self.equation_paragraph(runs, level) {
                return e;
            }
        }
        let (runs, tags) = self.split_tags(runs);
        let (tr, images) = self.inline(&runs, &base);
        let mut content = Vec::new();
        if !tr.is_empty() || images.is_empty() {
            let mut rt = rich(tr, style);
            rt.tags = tags;
            content.push(ElementContent::Text(rt));
        }
        content.extend(images);
        element(content, level)
    }

    /// A paragraph that holds one equation and nothing else: the equation as OneNote keeps a
    /// built-up one (docs/onenote-write.md section 22.5). `None` when the paragraph is anything
    /// else, or the LaTeX is not understood (the usual path then writes and reports it).
    fn equation_paragraph(&mut self, runs: &[Run], level: usize) -> Option<OutlineElement> {
        let mut real = runs
            .iter()
            .filter(|r| r.math != Math::None || !r.text.trim().is_empty() || r.image);
        let only = real.next()?;
        if real.next().is_some() || only.math == Math::None {
            return None;
        }
        let built = math::build(&only.text)?;
        if built.linear {
            self.note(
                ReportKind::EquationAsText,
                "part of the equation as linear text",
            );
        }
        let mut rt = rich(built.runs, None);
        rt.math = built.marks;
        // The invariant language the maintainer's equation paragraphs carry.
        rt.language = Some(0x7F);
        Some(element(vec![ElementContent::Text(rt)], level))
    }

    /// The number of footnote `label`: its place in the order the page first uses it.
    fn foot_number(&mut self, label: &str) -> usize {
        match self.foot_order.iter().position(|l| l == label) {
            Some(i) => i + 1,
            None => {
                self.foot_order.push(label.to_owned());
                self.foot_order.len()
            }
        }
    }

    /// The spaces (at most three; four make a code block) before the first character of
    /// paragraph `b` on its line in the source.
    fn leading_spaces(&self, b: &Block) -> usize {
        let start = b.span.start.min(self.src.len());
        let Some(before) = self.src.get(..start) else {
            return 0;
        };
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let Some(line) = self.src.get(line_start..) else {
            return 0;
        };
        let n = line.len() - line.trim_start_matches(' ').len();
        if n <= 3 && line_start + n <= b.span.end.max(start) {
            n
        } else {
            0
        }
    }

    /// Run `f` with the text blocks are parsed from replaced by `src` (their spans index it).
    fn with_src<T>(&mut self, src: String, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::replace(&mut self.src, src);
        let out = f(self);
        self.src = saved;
        out
    }

    /// The runs of a line of markdown that is written on its own (a term, a definition, a
    /// footnote).
    fn runs_of_text(text: &str) -> Vec<Run> {
        let doc = parse(text);
        match doc.blocks.first().map(|b| &b.kind) {
            Some(BlockKind::Paragraph { runs }) => runs.clone(),
            _ => vec![Run::plain(text)],
        }
    }

    /// The definition list that starts at block `at`, with the number of blocks it takes.
    fn definition_list_at(
        &self,
        blocks: &[Block],
        at: usize,
    ) -> Option<(Vec<native::DefItem>, usize)> {
        let first = blocks.get(at)?;
        if !matches!(first.kind, BlockKind::Paragraph { .. }) {
            return None;
        }
        let mut text = first.source(&self.src).to_owned();
        let mut used = 1;
        // A blank line may sit between a term and its `: definition` paragraph.
        while let Some(next) = blocks.get(at + used) {
            let t = next.source(&self.src);
            if !matches!(next.kind, BlockKind::Paragraph { .. }) || !native::starts_definition(t) {
                break;
            }
            text.push('\n');
            text.push_str(t);
            used += 1;
        }
        native::definition_list(&text).map(|items| (items, used))
    }

    /// A definition list as OneNote people write one: the term in bold, each definition an
    /// indented paragraph below it.
    fn definition_list(&mut self, items: &[native::DefItem], level: usize) -> Vec<OutlineChild> {
        let mut out = Vec::new();
        for item in items {
            let mut term = Self::runs_of_text(&item.term);
            for r in &mut term {
                r.bold = true;
            }
            let mut e = self.paragraph(&term, None, level);
            for d in &item.defs {
                let runs = Self::runs_of_text(d);
                let p = self.paragraph(&runs, None, level + 1);
                e.children.push(OutlineChild::Element(Box::new(p)));
            }
            out.push(OutlineChild::Element(Box::new(e)));
        }
        self.note(
            ReportKind::Emulated,
            format!("definition list of {} terms", items.len()),
        );
        out
    }

    /// The "Notes" list at the end of the page: a heading and the footnotes as a numbered list,
    /// in the order the text first uses them (then any no text uses).
    fn notes_list(&mut self) -> Vec<OutlineChild> {
        if self.foot_defs.is_empty() {
            return Vec::new();
        }
        let defs = std::mem::take(&mut self.foot_defs);
        let mut order: Vec<&native::FootnoteDef> = Vec::new();
        for l in &self.foot_order {
            if let Some(d) = defs.iter().find(|d| &d.label == l) {
                order.push(d);
            }
        }
        for d in &defs {
            if !self.foot_order.contains(&d.label) {
                order.push(d);
            }
        }
        self.foot_on = false;
        let f = style_format(24, true, false, "Calibri");
        let heading = self.paragraph(&[Run::plain("Notes")], Some(("h3", f)), 0);
        let mut out = vec![OutlineChild::Element(Box::new(heading))];
        for d in &order {
            let blocks = parse(&d.text).blocks;
            let item = MdListItem {
                span: notecraft_markdown::Span::default(),
                task: None,
                blocks,
            };
            let text = d.text.clone();
            let kids = self.with_src(text, |m| {
                m.list(ListKind::Ordered(1), std::slice::from_ref(&item), 0, 0)
            });
            out.extend(kids);
        }
        self.note(
            ReportKind::Emulated,
            format!("{} footnotes written as a numbered Notes list", order.len()),
        );
        self.foot_defs = defs;
        out
    }

    fn table(&mut self, t: &notecraft_markdown::Table) -> Table {
        let columns = t
            .header
            .len()
            .max(t.rows.iter().map(Vec::len).max().unwrap_or(0));
        if t.align.iter().any(|a| *a != Align::None) {
            self.note(ReportKind::TableAlignmentNotWritten, "");
        }
        let mut rows: Vec<Vec<TableCell>> = Vec::new();
        // A header with no text is the hidden header NoteCraft draws no row for (and the one
        // the import writes, since OneNote tables have no header row): it is not written, so
        // a trip through Markdown does not add an empty row each time.
        let hidden = !t.rows.is_empty()
            && t.header
                .iter()
                .all(|c| c.runs.iter().all(|r| !r.image && r.text.trim().is_empty()));
        let mut all: Vec<&Vec<notecraft_markdown::Cell>> = Vec::new();
        if !hidden {
            all.push(&t.header);
        }
        all.extend(t.rows.iter());
        for (ri, r) in all.iter().enumerate() {
            let mut cells = Vec::new();
            for ci in 0..columns {
                let runs = r.get(ci).map(|c| c.runs.as_slice()).unwrap_or(&[]);
                let base = CharFormat {
                    bold: ri == 0 && !hidden,
                    ..CharFormat::default()
                };
                let (runs, tags) = self.split_tags(runs);
                let (tr, images) = self.inline(&runs, &base);
                let mut rt = rich(tr, None);
                rt.tags = tags;
                let mut content = vec![ElementContent::Text(rt)];
                content.extend(images);
                cells.push(TableCell {
                    shading: None,
                    content: vec![OutlineChild::Element(Box::new(element(content, 0)))],
                });
            }
            rows.push(cells);
        }
        let w = (16.0 / columns.max(1) as f32).clamp(2.0, 8.0);
        Table {
            rows: rows.len() as u32,
            columns: columns as u32,
            column_widths: vec![w; columns.min(255)],
            borders_visible: true,
            cells: rows,
            tags: Vec::new(),
        }
    }

    fn list(
        &mut self,
        kind: ListKind,
        items: &[MdListItem],
        level: usize,
        depth: usize,
    ) -> Vec<OutlineChild> {
        let mut out = Vec::new();
        for (i, it) in items.iter().enumerate() {
            let mut e = OutlineElement {
                child_level: Some(1),
                ..OutlineElement::default()
            };
            let mut item = ListItem::default();
            match kind {
                ListKind::Ordered(n) => {
                    item.format = "\u{FFFD}\u{0}.".to_owned();
                    item.numbered = true;
                    item.number_style = Some(0);
                    if i == 0 && n != 1 {
                        item.restart = Some(n);
                    }
                    e.lists.push(item);
                }
                // A task item is a paragraph with the To Do tag and no bullet: that is what
                // OneNote makes for a To Do (observed, S16: no list node on a tagged
                // paragraph), and the import reads a To Do paragraph back as a task item.
                // Only a bullet item that is not a task gets the bullet.
                ListKind::Bullet | ListKind::Task if it.task.is_some() => {}
                ListKind::Bullet | ListKind::Task => {
                    item.format = "\u{2022}".to_owned();
                    e.lists.push(item);
                }
            }
            let mut first = true;
            for b in &it.blocks {
                match &b.kind {
                    BlockKind::Paragraph { runs } if first => {
                        let p = self.paragraph(runs, None, level);
                        e.content = p.content;
                    }
                    _ => {
                        let kids =
                            self.blocks(std::slice::from_ref(b), level + 1, depth + 1, false);
                        e.children.extend(kids);
                    }
                }
                first = false;
            }
            if e.content.is_empty() {
                e.content.push(ElementContent::Text(rich(Vec::new(), None)));
            }
            if let Some(done) = it.task {
                // The check box is the To Do tag of the gallery.
                let mut todo = match self.tags.get("todo") {
                    Some(def) => note_tag_of(def, self.tags),
                    None => NoteTag {
                        shape: 3,
                        action_item_type: 0,
                        label: Some("To Do".to_owned()),
                        checkable: true,
                        ..NoteTag::default()
                    },
                };
                todo.completed = done;
                if let Some(ElementContent::Text(rt)) = e.content.first_mut() {
                    rt.tags
                        .retain(|t| t.action_item_type != todo.action_item_type);
                    if rt.tags.len() < MAX_TAGS_ON_PARAGRAPH {
                        rt.tags.insert(0, todo);
                    }
                }
            }
            out.push(OutlineChild::Element(Box::new(e)));
        }
        out
    }

    fn blocks(
        &mut self,
        blocks: &[Block],
        level: usize,
        depth: usize,
        quote: bool,
    ) -> Vec<OutlineChild> {
        let mut out: Vec<OutlineChild> = Vec::new();
        if depth > MAX_DEPTH {
            self.note(ReportKind::Dropped, "nesting too deep");
            return out;
        }
        let mut at = 0usize;
        while let Some(b) = blocks.get(at) {
            at += 1;
            if !quote {
                if let Some((items, used)) = self.definition_list_at(blocks, at - 1) {
                    out.extend(self.definition_list(&items, level));
                    at += used - 1;
                    continue;
                }
            }
            match &b.kind {
                BlockKind::Heading { level: h, runs } => {
                    let (size, italic) = match h {
                        1 => (32, false),
                        2 => (28, false),
                        3 => (24, false),
                        4 => (24, true),
                        5 => (22, false),
                        _ => (22, true),
                    };
                    let f = style_format(size, true, italic, "Calibri");
                    let name = format!("h{h}");
                    let e = self.paragraph(runs, Some((&name, f)), level);
                    out.push(OutlineChild::Element(Box::new(e)));
                }
                BlockKind::Paragraph { runs } => {
                    let style = quote.then(|| ("quote", style_format(22, false, true, "Calibri")));
                    // Markdown drops the spaces at the start of a paragraph, but the page
                    // text has them (typed there) and OneNote keeps them: write them.
                    let lead = if level == 0 && !quote {
                        self.leading_spaces(b)
                    } else {
                        0
                    };
                    let mut kept: Vec<Run> = Vec::new();
                    let runs = match runs.first() {
                        Some(first) if lead > 0 => {
                            let mut first = first.clone();
                            first.text.insert_str(0, &" ".repeat(lead));
                            kept.push(first);
                            kept.extend(runs.iter().skip(1).cloned());
                            &kept
                        }
                        _ => runs,
                    };
                    let e = self.paragraph(runs, style, level);
                    out.push(OutlineChild::Element(Box::new(e)));
                }
                BlockKind::List { kind, items, .. } => {
                    out.extend(self.list(*kind, items, level, depth));
                }
                BlockKind::Table(t) => {
                    let tb = self.table(t);
                    out.push(OutlineChild::Element(Box::new(element(
                        vec![ElementContent::Table(tb)],
                        level,
                    ))));
                }
                BlockKind::Code { literal, .. } => {
                    let f = style_format(20, false, false, "Consolas");
                    for line in literal.lines().chain(literal.is_empty().then_some("")) {
                        let run = TextRun {
                            text: line.to_owned(),
                            format: CharFormat {
                                font: Some("Consolas".to_owned()),
                                ..CharFormat::default()
                            },
                        };
                        let e = element(
                            vec![ElementContent::Text(rich(
                                vec![run],
                                Some(("code", f.clone())),
                            ))],
                            level,
                        );
                        out.push(OutlineChild::Element(Box::new(e)));
                    }
                }
                BlockKind::Quote { blocks } => {
                    out.extend(self.blocks(blocks, level, depth + 1, true));
                }
                BlockKind::Rule => {
                    // OneNote has no horizontal line in the text, and a shape sits at a fixed
                    // place on the page, not in the flow of the text. A line of underscores is
                    // what a OneNote user types (docs/onenote-write.md section 22.3).
                    let run = TextRun {
                        text: "_".repeat(RULE_LEN),
                        format: CharFormat {
                            color: Some(Rgb(0x80, 0x80, 0x80)),
                            ..CharFormat::default()
                        },
                    };
                    out.push(OutlineChild::Element(Box::new(element(
                        vec![ElementContent::Text(rich(vec![run], None))],
                        level,
                    ))));
                }
                BlockKind::Html { literal } => {
                    // A container marker is NoteCraft's own layout comment, not content.
                    let is_marker = |l: &str| {
                        let t = l.trim();
                        t.starts_with("<!--")
                            && t.ends_with("-->")
                            && t.contains("notecraft:container")
                    };
                    if literal
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .all(is_marker)
                    {
                        continue;
                    }
                    if let Some(md) = html::to_markdown(literal) {
                        self.note(
                            ReportKind::Emulated,
                            "HTML block written as OneNote content",
                        );
                        let doc = parse(&md);
                        let kids =
                            self.with_src(md, |m| m.blocks(&doc.blocks, level, depth + 1, quote));
                        out.extend(kids);
                        continue;
                    }
                    self.note(ReportKind::ConstructAsText, "HTML block");
                    for line in literal.lines().filter(|l| !l.trim().is_empty()) {
                        let run = TextRun {
                            text: line.to_owned(),
                            format: CharFormat::default(),
                        };
                        out.push(OutlineChild::Element(Box::new(element(
                            vec![ElementContent::Text(rich(vec![run], None))],
                            level,
                        ))));
                    }
                }
            }
        }
        out
    }
}

/// The title block of a page: one outline with the title as text (`IsTitleText`).
fn title_outline(title: &str) -> Outline {
    let run = TextRun {
        text: title.to_owned(),
        format: CharFormat {
            font: Some("Calibri Light".to_owned()),
            size: Some(40),
            ..CharFormat::default()
        },
    };
    let mut rt = rich(vec![run], None);
    rt.is_title_text = true;
    let mut e = element(vec![ElementContent::Text(rt)], 0);
    e.is_title_text = true;
    Outline {
        x: Some(0.0),
        y: Some(0.0),
        is_title_text: true,
        children: vec![OutlineChild::Element(Box::new(e))],
        ..Outline::default()
    }
}

/// `#RRGGBB` or `#RRGGBBAA` (the alpha is not used): the color of a page style key.
fn parse_hex(text: &str) -> Option<[u8; 4]> {
    let digits = text.trim().strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| {
        digits
            .get(i..i + 2)
            .and_then(|d| u8::from_str_radix(d, 16).ok())
    };
    let alpha = if digits.len() == 8 { byte(6)? } else { u8::MAX };
    Some([byte(0)?, byte(2)?, byte(4)?, alpha])
}

/// The OneNote rule line preset for a NoteCraft paper kind and spacing (observed ids, docs/
/// onenote-import.md 13.3: 1 narrow lines, 2 college lines, 7 large grid) and whether it is
/// exact. Only those three were seen and are written; the others take the nearest one.
fn rule_preset(paper: &str, spacing: Option<&str>) -> Option<(u8, bool)> {
    let spacing = spacing.map(str::trim);
    match paper.trim() {
        "lined" => Some(match spacing {
            Some("narrow") => (1, true),
            None | Some("college") => (2, true),
            _ => (2, false),
        }),
        "grid" => Some((7, spacing == Some("large"))),
        _ => None,
    }
}

/// The page color and the rule lines from the `notecraft:` style keys of the page frontmatter
/// (docs/markdown.md section 2.5).
fn page_look(
    source: &str,
    page: &str,
    report: &mut ExportReport,
) -> (Option<Rgb>, Option<PageRules>) {
    let Some(fm) = parse_frontmatter(source) else {
        return (None, None);
    };
    let color = fm
        .notecraft("color")
        .and_then(parse_hex)
        .map(|[r, g, b, _]| Rgb(r, g, b));
    let rules = fm.notecraft("paper").and_then(|paper| {
        let Some((preset, exact)) = rule_preset(paper, fm.notecraft("paper_spacing")) else {
            report.push(
                ReportKind::PageLookApproximated,
                page,
                format!(
                    "{} paper has no OneNote rule lines; not written",
                    paper.trim()
                ),
            );
            return None;
        };
        if !exact {
            report.push(
                ReportKind::PageLookApproximated,
                page,
                format!("rule lines written as OneNote preset {preset}"),
            );
        }
        let line = fm.notecraft("rule_color").and_then(parse_hex);
        let set = |angle: f32, color: Option<[u8; 4]>| RuleSet {
            angle: Some(angle),
            spacing: None,
            color,
        };
        // A grid draws both sets in the line color; lined paper keeps the red margin line.
        let vertical = if preset == 7 { line } else { None };
        Some(PageRules {
            preset,
            sets: vec![set(0.0, line), set(90.0, vertical)],
        })
    });
    (color, rules)
}

fn map_page(
    p: &ExportPage,
    section: &str,
    scope: &str,
    tags: &TagSet,
    media: &dyn Media,
    report: &mut ExportReport,
) -> Page {
    // Footnote definitions are taken out of the text first: the markdown parser has no
    // footnotes and would read `[^1]: word` as a link definition.
    let (source, foot_defs) = native::extract_footnotes(&p.source);
    let doc = parse(&source);
    if p.ink_textured > 0 {
        report.push(
            ReportKind::InkApproximated,
            &format!("{section} / {}", p.title),
            format!("{} strokes", p.ink_textured),
        );
    }
    let mut m = Mapper {
        media,
        tags,
        scope: scope.to_owned(),
        report,
        page: format!("{section} / {}", p.title),
        src: source,
        foot_labels: foot_defs.iter().map(|d| d.label.clone()).collect(),
        foot_on: !foot_defs.is_empty(),
        foot_defs,
        foot_order: Vec::new(),
        links: p.links.clone(),
        from: p.path.clone(),
    };
    let mut children = m.blocks(&doc.blocks, 0, 0, false);
    children.extend(m.notes_list());
    let mut content = Vec::new();
    // The outline sits where the text sits on the NoteCraft page, in the unit OneNote measures
    // positions in (half inches: 48 page units), so ink drawn over the text lands on it. Ink
    // positions use hundredths of a millimeter from the same origin (2540 per 96 page units,
    // 1270 per half inch), which is the same ratio.
    let (ox, oy) = p.text_origin.unwrap_or(FLOW_ORIGIN);
    if !children.is_empty() {
        content.push(PageContent::Outline(Outline {
            x: Some(ox as f32 * HALF_INCH_PER_PX),
            y: Some(oy as f32 * HALF_INCH_PER_PX),
            children,
            ..Outline::default()
        }));
    }
    for note in &p.shape_notes {
        report.push(
            ReportKind::ShapeApproximated,
            &format!("{section} / {}", p.title),
            note.clone(),
        );
    }
    // Shapes go before the ink, as in the canvas's default paint order. The writer makes the
    // container, the geometry array, and the outline strokes.
    for sh in &p.shapes {
        let strokes = shape_outline(&sh.shape)
            .into_iter()
            .map(|points| InkStroke {
                points,
                pen: sh.pen,
            })
            .collect();
        content.push(PageContent::Ink(InkGroup {
            strokes,
            shape: Some(sh.shape),
            ..InkGroup::default()
        }));
    }
    // Ink goes after the text, as one group; the writer makes one container per stroke.
    if !p.ink.is_empty() {
        content.push(PageContent::Ink(InkGroup {
            strokes: p.ink.clone(),
            ..InkGroup::default()
        }));
    }
    let (color, rules) = page_look(&p.source, &format!("{section} / {}", p.title), report);
    Page {
        title: p.title.clone(),
        guid: p.guid.clone(),
        level: p.level.clamp(1, 3),
        created: p.created,
        modified: p.modified.or(p.created),
        width: Some(17.0),
        height: Some(22.0),
        margins: Some([1.0, 1.0, 2.0, 2.0]),
        color,
        rules,
        title_outlines: vec![title_outline(&p.title)],
        content,
        ..Page::default()
    }
}

/// Map one page of the section named `section` (its `scope` is handed to [`Media::read`]).
pub fn export_page(
    p: &ExportPage,
    section: &str,
    scope: &str,
    media: &dyn Media,
    report: &mut ExportReport,
) -> Page {
    export_page_with(p, section, scope, &TagSet::default(), media, report)
}

/// Map one page with the tag gallery its `#name` tags are looked up in.
pub fn export_page_with(
    p: &ExportPage,
    section: &str,
    scope: &str,
    tags: &TagSet,
    media: &dyn Media,
    report: &mut ExportReport,
) -> Page {
    map_page(p, section, scope, tags, media, report)
}

/// Map one section.
pub fn export_section(s: &ExportSection, media: &dyn Media, report: &mut ExportReport) -> Section {
    let default_tags = TagSet::default();
    let tags = s.tags.as_ref().unwrap_or(&default_tags);
    let pages = s
        .pages
        .iter()
        .map(|p| map_page(p, &s.name, &s.scope, tags, media, report))
        .collect();
    Section {
        display_name: Some(s.name.clone()),
        guid: s.guid.clone().unwrap_or_default(),
        color: s.color.map(|(r, g, b)| Rgb(r, g, b)),
        pages,
        ..Section::default()
    }
}

fn map_group(g: &ExportGroup, media: &dyn Media, report: &mut ExportReport) -> SectionGroup {
    SectionGroup {
        name: g.name.clone(),
        color: g.color.map(|(r, g, b)| Rgb(r, g, b)),
        entries: g
            .sections
            .iter()
            .map(|s| NotebookEntry::Section(Box::new(export_section(s, media, report))))
            .collect(),
        groups: g
            .groups
            .iter()
            .map(|x| map_group(x, media, report))
            .collect(),
    }
}

/// Map a notebook: its sections and section groups.
pub fn export_notebook(
    nb: &ExportNotebook,
    media: &dyn Media,
    report: &mut ExportReport,
) -> Notebook {
    Notebook {
        name: Some(nb.name.clone()),
        color: nb.color.map(|(r, g, b)| Rgb(r, g, b)),
        entries: nb
            .sections
            .iter()
            .map(|s| NotebookEntry::Section(Box::new(export_section(s, media, report))))
            .collect(),
        groups: nb
            .groups
            .iter()
            .map(|g| map_group(g, media, report))
            .collect(),
    }
}

/// Map and write a notebook as a `.onepkg`, with its report.
pub fn export_package(
    nb: &ExportNotebook,
    media: &dyn Media,
    opts: &WriteOptions,
    pack: Pack,
) -> Result<(Written, ExportReport), WriteError> {
    let mut report = ExportReport::default();
    let tree = export_notebook(nb, media, &mut report);
    let w = write_package(&tree, opts, pack)?;
    for n in &w.notes {
        let kind = match n.kind {
            NoteKind::LinkTarget => ReportKind::LinkTargetNotWritten,
            NoteKind::MissingData => ReportKind::PictureMissing,
            NoteKind::Clamped => ReportKind::Approximated,
            NoteKind::Dropped => ReportKind::Dropped,
        };
        if kind != ReportKind::LinkTargetNotWritten {
            report.push(kind, &n.where_, n.detail.clone());
        }
    }
    Ok((w, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_onenote::error::ReadOptions;
    use notecraft_onenote::write::emit::write_section;
    use notecraft_onenote::write::strict;
    use notecraft_onenote::{read_section, NoFiles};

    fn export(src: &str) -> (Section, ExportReport) {
        let mut rep = ExportReport::default();
        let s = export_section(
            &ExportSection {
                name: "S".into(),
                scope: String::new(),
                color: None,
                pages: vec![ExportPage {
                    title: "T".into(),
                    level: 1,
                    created: Some(1_700_000_000),
                    modified: None,
                    source: src.into(),
                    ink: Vec::new(),
                    ink_textured: 0,
                    ..ExportPage::default()
                }],
                ..ExportSection::default()
            },
            &NoMedia,
            &mut rep,
        );
        (s, rep)
    }

    #[test]
    fn rich_page_writes_strictly_and_reads_back() {
        let src =
            "# Head\n\nSome **bold** and *italic* text with a [link](https://example.org).\n\n\
                   - one\n- two\n  - nested\n\n1. a\n2. b\n\n- [ ] todo\n- [x] done\n\n\
                   | a | b |\n|:--|--|\n| 1 | 2 |\n\n```\ncode\n```\n\n> quoted\n\n---\n";
        let (sec, rep) = export(src);
        let w = write_section(&sec, &WriteOptions::default()).unwrap();
        let problems = strict::check(&w.bytes);
        assert!(problems.is_empty(), "{problems:#?}");
        let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        let page = &back.pages[0];
        assert_eq!(page.title, "T");
        assert_eq!(page.created, Some(1_700_000_000));
        assert!(!page.content.is_empty());
        let kinds: Vec<ReportKind> = rep.counts().iter().map(|(k, _)| *k).collect();
        // A web link is written (as a field code), so it is not reported.
        assert!(!kinds.contains(&ReportKind::LinkTargetNotWritten));
        let linked = format!("{:?}", page.content);
        assert!(linked.contains("https://example.org"), "{linked}");
        assert!(kinds.contains(&ReportKind::TableAlignmentNotWritten));
        // A thematic break is written as a line, not reported.
        assert!(!kinds.contains(&ReportKind::ConstructAsText));
    }

    #[test]
    fn a_leading_space_typed_at_the_start_of_a_paragraph_is_written() {
        let (sec, _) = export("Before\n\n EDIT-BGroceries for the week\n");
        let content = format!("{:?}", sec.pages[0].content);
        assert!(content.contains("\" EDIT-BGroceries"), "{content}");
        // Four spaces are a code block, not a paragraph with spaces.
        let (sec, _) = export("    code\n");
        let content = format!("{:?}", sec.pages[0].content);
        assert!(!content.contains("\" code"), "{content}");
    }

    #[test]
    fn picture_comes_from_media() {
        let png = vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4];
        let mut rep = ExportReport::default();
        let media = |_: &str, t: &str| (t == "a.png").then(|| png.clone());
        let s = export_section(
            &ExportSection {
                name: "S".into(),
                scope: String::new(),
                color: None,
                pages: vec![ExportPage {
                    title: "P".into(),
                    level: 1,
                    created: None,
                    modified: None,
                    source: "![alt](a.png)\n\n![gone](b.png)\n".into(),
                    ink: Vec::new(),
                    ink_textured: 0,
                    ..ExportPage::default()
                }],
                ..ExportSection::default()
            },
            &media,
            &mut rep,
        );
        let w = write_section(&s, &WriteOptions::default()).unwrap();
        let back = read_section(&w.bytes, &NoFiles, &ReadOptions::default())
            .unwrap()
            .value;
        let found = format!("{:?}", back.pages[0].content).contains("Png");
        assert!(found);
        assert_eq!(rep.counts(), vec![(ReportKind::PictureMissing, 1)]);
    }

    #[test]
    fn a_stored_picture_is_named_without_its_hash_prefix() {
        let png = vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4];
        let mut rep = ExportReport::default();
        let media = |_: &str, t: &str| (t == "attachments/df83eb-pic.png").then(|| png.clone());
        let s = export_section(
            &ExportSection {
                name: "S".into(),
                pages: vec![ExportPage {
                    title: "P".into(),
                    level: 1,
                    source: "![alt](attachments/df83eb-pic.png)\n".into(),
                    ..ExportPage::default()
                }],
                ..ExportSection::default()
            },
            &media,
            &mut rep,
        );
        let shown = format!("{s:?}");
        assert!(shown.contains("file_name: Some(\"pic.png\")"), "{shown}");
        assert!(!shown.contains("df83eb"), "{shown}");
    }

    #[test]
    fn a_hidden_empty_table_header_is_not_written_as_a_row() {
        let (s, _) = export("|  |  |\n|---|---|\n| a | b |\n| c | d |\n");
        let shown = format!("{:?}", s.pages[0]);
        assert!(shown.contains("rows: 2,"), "{shown}");
        // A header with text is a real (bold) row.
        let (s, _) = export("| H | I |\n|---|---|\n| a | b |\n");
        let shown = format!("{:?}", s.pages[0]);
        assert!(
            shown.contains("rows: 2,") && shown.contains("bold: true"),
            "{shown}"
        );
        // A table that is only an empty header keeps its one row.
        let (s, _) = export("|  |  |\n|---|---|\n");
        let shown = format!("{:?}", s.pages[0]);
        assert!(shown.contains("rows: 1,"), "{shown}");
    }

    #[test]
    fn a_task_item_has_the_to_do_tag_and_no_bullet() {
        let (s, _) = export("- [ ] buy milk\n- [x] done\n- plain\n\n1. [ ] numbered\n");
        let page = &s.pages[0];
        let mut found = Vec::new();
        fn walk(children: &[OutlineChild], found: &mut Vec<(String, usize, usize)>) {
            for c in children {
                match c {
                    OutlineChild::Group(g) => walk(g, found),
                    OutlineChild::Element(e) => {
                        for content in &e.content {
                            if let ElementContent::Text(rt) = content {
                                found.push((rt.text.clone(), e.lists.len(), rt.tags.len()));
                            }
                        }
                        walk(&e.children, found);
                    }
                }
            }
        }
        for c in &page.content {
            if let PageContent::Outline(o) = c {
                walk(&o.children, &mut found);
            }
        }
        let item = |t: &str| found.iter().find(|f| f.0 == t).cloned();
        assert_eq!(
            item("buy milk"),
            Some(("buy milk".into(), 0, 1)),
            "{found:?}"
        );
        assert_eq!(item("done"), Some(("done".into(), 0, 1)), "{found:?}");
        assert_eq!(item("plain"), Some(("plain".into(), 1, 0)), "{found:?}");
        // The parser makes any list of task items a task list, numbered or not.
        assert_eq!(
            item("numbered"),
            Some(("numbered".into(), 0, 1)),
            "{found:?}"
        );
    }

    #[test]
    fn package_of_a_notebook() {
        let nb = ExportNotebook {
            name: "N".into(),
            color: None,
            sections: vec![ExportSection {
                name: "One".into(),
                scope: String::new(),
                color: Some((1, 2, 3)),
                pages: vec![ExportPage {
                    title: "P".into(),
                    level: 1,
                    created: None,
                    modified: None,
                    source: "hello\n".into(),
                    ink: Vec::new(),
                    ink_textured: 0,
                    ..ExportPage::default()
                }],
                ..ExportSection::default()
            }],
            groups: vec![],
        };
        let (w, _rep) =
            export_package(&nb, &NoMedia, &WriteOptions::default(), Pack::Mszip).unwrap();
        let r = notecraft_onenote::read_package(&w.bytes, &ReadOptions::default()).unwrap();
        assert_eq!(r.value.entries.len(), 1);
    }

    #[test]
    fn links_round_trip_and_ink_is_reported() {
        let mut rep = ExportReport::default();
        let s = export_section(
            &ExportSection {
                name: "S".into(),
                scope: String::new(),
                color: None,
                pages: vec![ExportPage {
                    title: "P".into(),
                    level: 1,
                    created: None,
                    modified: None,
                    source: "See [the **site**](https://example.org/a?x=1) and [local](notes/a.md) now.\n"
                        .into(),
                    ink: Vec::new(),
                    ink_textured: 3,
                    ..ExportPage::default()
                }],
                ..ExportSection::default()
            },
            &NoMedia,
            &mut rep,
        );
        let w = write_section(&s, &WriteOptions::default()).unwrap();
        assert!(strict::check(&w.bytes).is_empty());
        let read = read_section(&w.bytes, &NoFiles, &ReadOptions::default()).unwrap();
        assert!(read.warnings.is_empty(), "{:?}", read.warnings);
        let back = read.value;
        let mut targets: Vec<String> = Vec::new();
        let mut text = String::new();
        collect_runs(&back.pages[0].content, &mut targets, &mut text);
        assert_eq!(
            targets,
            vec!["https://example.org/a?x=1", "https://example.org/a?x=1"]
        );
        assert!(text.contains("See the site and local now."), "{text}");
        let kinds: Vec<ReportKind> = rep.counts().iter().map(|(k, _)| *k).collect();
        assert!(kinds.contains(&ReportKind::InkApproximated));
        assert!(kinds.contains(&ReportKind::LinkTargetNotWritten));
    }

    fn collect_runs(content: &[PageContent], targets: &mut Vec<String>, text: &mut String) {
        for c in content {
            if let PageContent::Outline(o) = c {
                for ch in &o.children {
                    if let OutlineChild::Element(e) = ch {
                        for ec in &e.content {
                            if let ElementContent::Text(rt) = ec {
                                for r in &rt.runs {
                                    text.push_str(&r.text);
                                    if let Some(l) = &r.format.link {
                                        targets.push(l.clone());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn report_lines_name_each_item_and_what_it_is() {
        let mut rep = ExportReport::default();
        rep.push(
            ReportKind::Dropped,
            "Work",
            "the section color is stored in the table of contents",
        );
        rep.push(ReportKind::Dropped, "", "an outline nested too deep");
        rep.push(ReportKind::Dropped, "", "an outline nested too deep");
        rep.push(ReportKind::Approximated, "Work/Plan", "");
        let lines = rep.lines();
        assert_eq!(
            lines,
            [
                "Approximated: 1",
                "  Work/Plan",
                "Not written: 3",
                "  (notebook): an outline nested too deep",
                "  Work: the section color is stored in the table of contents",
            ]
        );
    }
}
