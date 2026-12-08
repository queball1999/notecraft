//! Export a notebook folder as OneNote files (PR 3.20, docs/onenote-write.md sections 1 and 4):
//! one section as a `.one`, the whole notebook as a `.onepkg` or as a folder of `.onetoc2` and
//! `.one` files, with the export report.
//!
//! The pages come from disk (the app saves open pages first, like the notebook zip). The
//! mapping and the byte writer are `notecraft-onenote-export` and `notecraft-onenote::write`;
//! this module is the I/O layer between them and the notebook folder: it scans the folder,
//! reads the pages and their pictures, and returns bytes. The caller writes them atomically.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use notecraft_core::{InkColor, InkTexture, InkTool, Shape, ShapeKind, Stroke};
use notecraft_markdown::{parse, parse_frontmatter, split_containers, TagSet};
use notecraft_onenote::observed::ink::Sample;
use notecraft_onenote::observed::shape::{InkShape, InkShapeKind};
use notecraft_onenote::tree::{InkPen, InkStroke, Rgb, UnixTime};
use notecraft_onenote::write::cabw::{write_cab, Pack, PackEntry};
use notecraft_onenote::write::emit::write_section;
use notecraft_onenote::write::notebook::notebook_files;
use notecraft_onenote::write::{strict, NoteKind, WriteError, WriteOptions};
use notecraft_onenote_export::{
    export_notebook, export_section, ExportGroup, ExportItem, ExportNotebook, ExportPage,
    ExportReport, ExportSection, ExportShape, LinkMap, LinkTarget, Media, ReportKind,
};
use notecraft_storage::{
    find_canvas_block, read_canvas, read_page_file, scan_notebook, CanvasContainer, GroupEntry,
    SectionEntry, TreeNode,
};

use crate::session::attachment_path_in;

/// Most bytes of one picture read for an export.
const MAX_PICTURE: u64 = 64 * 1024 * 1024;
/// Most sections and pages one export takes.
const MAX_SECTIONS: usize = 2_000;
const MAX_PAGES: usize = 50_000;

/// What an export covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportScope {
    /// One section, by its folder path from the notebook folder (`Work` or `Group/Work`).
    Section(String),
    /// Every section and group.
    Notebook,
}

/// Why an export did not produce bytes. The text is for the person.
#[derive(Debug)]
pub struct ExportError(pub String);

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ExportError {}

impl From<WriteError> for ExportError {
    fn from(err: WriteError) -> Self {
        Self(format!("The OneNote file could not be written: {err}"))
    }
}

fn fail<T>(text: impl Into<String>) -> Result<T, ExportError> {
    Err(ExportError(text.into()))
}

/// Pictures read from the notebook folder: a link is relative to the section folder in `scope`.
struct FolderMedia {
    root: PathBuf,
}

impl Media for FolderMedia {
    fn read(&self, scope: &str, target: &str) -> Option<Vec<u8>> {
        let folder = self.root.join(scope);
        let path = attachment_path_in(Some(&folder), target)?;
        let meta = fs::metadata(&path).ok()?;
        (meta.is_file() && meta.len() <= MAX_PICTURE)
            .then(|| fs::read(path).ok())
            .flatten()
    }
}

/// What was read from the folder, before any OneNote mapping.
pub struct Collected {
    pub notebook: ExportNotebook,
    /// The section, for [`ExportScope::Section`].
    pub section: Option<ExportSection>,
    pub sections: usize,
    pub pages: usize,
    /// Pages that could not be read (listed in the report as not written).
    pub unreadable: Vec<String>,
    root: PathBuf,
}

/// `2026-10-14T09:30:00-05:00` (seconds and offset optional) as Unix seconds.
pub fn parse_stamp(text: &str) -> Option<UnixTime> {
    let t = text.trim().trim_matches('"').trim_matches('\'');
    let (date, rest) = t.split_once(['T', ' ']).unwrap_or((t, "00:00"));
    let mut d = date.split('-');
    let y: i64 = d.next()?.parse().ok()?;
    let m: i64 = d.next()?.parse().ok()?;
    let day: i64 = d.next()?.parse().ok()?;
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    let (clock, offset) = match rest.find(['Z', '+']).or_else(|| rest.rfind('-')) {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "Z"),
    };
    let mut c = clock.split(':');
    let h: i64 = c.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mi: i64 = c.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let s: i64 = c
        .next()
        .and_then(|v| v.split('.').next()?.parse().ok())
        .unwrap_or(0);
    let off = if offset == "Z" || offset.is_empty() {
        0
    } else {
        let sign = if offset.starts_with('-') { -1 } else { 1 };
        let body = offset.get(1..)?;
        let mut o = body.split(':');
        let oh: i64 = o.next()?.parse().ok()?;
        let om: i64 = o.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        sign * (oh * 3600 + om * 60)
    };
    // Days from civil (proleptic Gregorian), the usual algorithm.
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + s - off)
}

fn page_of(root: &Path, entry: &notecraft_storage::PageEntry) -> Result<ExportPage, String> {
    let read = read_page_file(&root.join(&entry.rel_path)).map_err(|e| e.to_string())?;
    let text = read.text;
    let (title, created, modified) = match parse_frontmatter(&text) {
        Some(front) => (
            front
                .title()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned),
            front.scalar("created").and_then(parse_stamp),
            front.scalar("modified").and_then(parse_stamp),
        ),
        None => (None, None, None),
    };
    let canvas = read_canvas(&text);
    let CanvasInk {
        ink,
        ink_textured,
        shapes,
        shape_notes,
    } = canvas_ink(&canvas.strokes, &canvas.shapes);
    // The canvas block holds positions and ink, never text.
    let source = match find_canvas_block(&text) {
        Some(block) => text.get(..block.block.start).unwrap_or(&text).to_owned(),
        None => text,
    };
    let text_origin = text_origin(&source, &canvas.containers);
    Ok(ExportPage {
        path: entry.rel_path.clone(),
        title: title.unwrap_or_else(|| entry.title.clone()),
        level: entry.level.saturating_add(1).min(3),
        created,
        modified,
        source,
        ink,
        ink_textured,
        shapes,
        shape_notes,
        text_origin,
        guid: None,
        links: None,
    })
}

/// The strokes and shapes of a canvas block as the OneNote writer takes them.
#[derive(Debug, Default)]
pub(crate) struct CanvasInk {
    pub ink: Vec<InkStroke>,
    pub ink_textured: usize,
    pub shapes: Vec<ExportShape>,
    pub shape_notes: Vec<String>,
}

/// Convert the strokes and shapes of a page's canvas block (docs/onenote-write.md 17.2, 18.2).
pub(crate) fn canvas_ink(strokes: &[Stroke], shapes: &[Shape]) -> CanvasInk {
    let (mut ink, ink_textured) = onenote_ink(strokes);
    let (shapes, shape_ink, shape_notes) = onenote_shapes(shapes);
    // A shape OneNote has no kind for is its outline as ink, under the strokes drawn later.
    ink.splice(0..0, shape_ink);
    CanvasInk {
        ink,
        ink_textured,
        shapes,
        shape_notes,
    }
}

/// Where the text of a page starts, in page units: the place of its first container when the
/// canvas block gives one, else `None` (the flow origin). The first container is the first
/// marker of the page; a page whose text comes before any marker flows from the origin.
pub(crate) fn text_origin(source: &str, containers: &[CanvasContainer]) -> Option<(i32, i32)> {
    let doc = parse(source);
    let first = split_containers(source, &doc).into_iter().next()?;
    first.marker?;
    let at = containers.iter().find(|c| c.id == first.id)?;
    let r = |v: f32| v.round().clamp(-1.0e6, 1.0e6) as i32;
    Some((r(at.x), r(at.y)))
}

/// Page units (1/96 inch) in hundredths of a millimeter: 2540 per 96.
const HMM_PER_UNIT: f32 = 2540.0 / 96.0;
/// The pen size OneNote starts with, in hundredths of a millimeter (a stroke of this width is
/// written without a width property).
const DEFAULT_PEN_SIZE: u32 = 100;

/// The OneNote pen for a color and a width in page units. The default black is the default pen
/// (written with no color), and the default size is written with no size.
fn pen_of(color: InkColor, width: f32, highlighter: bool) -> InkPen {
    let [r, g, b, a] = color.0;
    let size = (width * HMM_PER_UNIT).round().clamp(1.0, 100_000.0) as u32;
    let plain_black = [r, g, b]
        == [
            InkColor::BLACK.0[0],
            InkColor::BLACK.0[1],
            InkColor::BLACK.0[2],
        ];
    InkPen {
        color: if plain_black && !highlighter {
            None
        } else {
            Some(Rgb(r, g, b))
        },
        width: (size != DEFAULT_PEN_SIZE).then_some(size),
        height: (size != DEFAULT_PEN_SIZE).then_some(size),
        highlighter,
        tip: None,
        raster_op: None,
        transparency: (a != u8::MAX).then_some(u8::MAX - a),
    }
}

fn hmm(v: f32) -> i32 {
    (v * HMM_PER_UNIT).round().clamp(-2.0e9, 2.0e9) as i32
}

/// NoteCraft shapes as OneNote shapes (docs/onenote-write.md section 18). A line, arrow,
/// rectangle, ellipse, triangle, diamond, or the axes that is not turned is a shape of OneNote's
/// gallery: its kind, box, and the pen of its outline (the fill is dropped: OneNote shapes have
/// none). Every other kind, and a turned shape, has no form there (the matrix of a turned
/// shape was not sampled) and is written as the ink outline it is drawn with. Returns the
/// shapes, the ink outlines, and one line for each approximation.
pub(crate) fn onenote_shapes(shapes: &[Shape]) -> (Vec<ExportShape>, Vec<InkStroke>, Vec<String>) {
    let (mut out, mut ink, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    for s in shapes {
        let pen = pen_of(s.stroke, s.width, false);
        if s.fill.is_some() {
            notes.push(format!("{}: the fill is not written", s.kind.name()));
        }
        let kind = match s.kind {
            ShapeKind::Line => Some(InkShapeKind::Line),
            ShapeKind::Arrow => Some(InkShapeKind::Arrow),
            ShapeKind::Rectangle => Some(InkShapeKind::Rectangle),
            ShapeKind::Ellipse => Some(InkShapeKind::Oval),
            ShapeKind::Triangle => Some(InkShapeKind::Triangle),
            ShapeKind::Diamond => Some(InkShapeKind::Diamond),
            ShapeKind::Axes => Some(InkShapeKind::Axes),
            _ => None,
        };
        match kind {
            Some(kind) if s.rot.abs() < 0.01 => out.push(ExportShape {
                shape: InkShape {
                    kind,
                    x: hmm(s.x),
                    y: hmm(s.y),
                    w: hmm(s.w),
                    h: hmm(s.h),
                },
                pen,
            }),
            _ => {
                notes.push(if kind.is_some() {
                    format!("{} turned {} degrees: written as ink", s.kind.name(), s.rot)
                } else {
                    format!("{}: written as ink", s.kind.name())
                });
                for path in notecraft_canvas::shape::paths(s) {
                    let mut points: Vec<Sample> = path
                        .points
                        .iter()
                        .map(|p| Sample {
                            x: hmm(p.x),
                            y: hmm(p.y),
                            pressure: None,
                        })
                        .collect();
                    if path.closed {
                        if let Some(first) = points.first().copied() {
                            points.push(first);
                        }
                    }
                    if points.len() >= 2 {
                        ink.push(InkStroke { points, pen });
                    }
                }
            }
        }
    }
    (out, ink, notes)
}

/// NoteCraft strokes as OneNote strokes (docs/onenote-write.md section 17): positions in
/// hundredths of a millimeter, pressure 0 to 32767, the pen color and width, a highlighter with
/// its observed tip, raster operation, and transparency. Returns the strokes and how many had a
/// texture, which OneNote has no pen for (they are written in their plain color).
pub(crate) fn onenote_ink(strokes: &[Stroke]) -> (Vec<InkStroke>, usize) {
    let mut out = Vec::new();
    let mut textured = 0usize;
    for s in strokes {
        if s.points.is_empty() {
            continue;
        }
        if s.texture != InkTexture::Plain {
            textured += 1;
        }
        let points: Vec<Sample> = s
            .points
            .iter()
            .map(|p| Sample {
                x: (p.x * HMM_PER_UNIT).round().clamp(-2.0e9, 2.0e9) as i32,
                y: (p.y * HMM_PER_UNIT).round().clamp(-2.0e9, 2.0e9) as i32,
                pressure: Some((p.pressure.clamp(0.0, 1.0) * 32_767.0).round() as i32),
            })
            .collect();
        let highlighter = s.tool == InkTool::Highlighter;
        let pen = pen_of(s.color, s.width, highlighter);
        // A highlighter has no pressure stream (observed).
        let points = if highlighter {
            points
                .into_iter()
                .map(|p| Sample {
                    pressure: None,
                    ..p
                })
                .collect()
        } else {
            points
        };
        out.push(InkStroke { points, pen });
    }
    (out, textured)
}

struct Walk<'a> {
    root: &'a Path,
    sections: usize,
    tags: Option<TagSet>,
    pages: usize,
    unreadable: Vec<String>,
}

impl Walk<'_> {
    fn section(&mut self, s: &SectionEntry) -> Result<ExportSection, ExportError> {
        self.sections += 1;
        if self.sections > MAX_SECTIONS {
            return fail("The notebook has too many sections to export.");
        }
        let mut pages = Vec::new();
        for entry in &s.pages {
            self.pages += 1;
            if self.pages > MAX_PAGES {
                return fail("The notebook has too many pages to export.");
            }
            match page_of(self.root, entry) {
                Ok(page) => pages.push(page),
                Err(why) => self.unreadable.push(format!("{}: {why}", entry.rel_path)),
            }
        }
        Ok(ExportSection {
            guid: None,
            name: s.name.clone(),
            scope: s.rel_path.clone(),
            color: s.color.map(rgb_of),
            pages,
            tags: self.tags.clone(),
        })
    }

    fn group(&mut self, g: &GroupEntry, depth: usize) -> Result<ExportGroup, ExportError> {
        let mut out = ExportGroup {
            name: g.name.clone(),
            color: g.color.map(rgb_of),
            ..ExportGroup::default()
        };
        if depth > 16 {
            return Ok(out);
        }
        for node in &g.children {
            match node {
                TreeNode::Section(s) => out.sections.push(self.section(s)?),
                TreeNode::Group(sub) => out.groups.push(self.group(sub, depth + 1)?),
            }
        }
        Ok(out)
    }
}

fn rgb_of(c: u32) -> (u8, u8, u8) {
    (
        ((c >> 16) & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        (c & 0xFF) as u8,
    )
}

/// Read the notebook folder `root` for an export of `scope`.
pub fn collect(root: &Path, scope: &ExportScope) -> Result<Collected, ExportError> {
    collect_with(root, scope, None)
}

/// [`collect`] with the tag gallery of the session: the custom tags a page uses are written
/// with their icon and colors (docs/onenote-write.md 19.3). `None` is the built-in gallery.
pub fn collect_with(
    root: &Path,
    scope: &ExportScope,
    tags: Option<&TagSet>,
) -> Result<Collected, ExportError> {
    let tree = scan_notebook(root)
        .map_err(|err| ExportError(format!("The notebook folder could not be read: {err}")))?;
    let mut walk = Walk {
        root,
        tags: tags.cloned(),
        sections: 0,
        pages: 0,
        unreadable: Vec::new(),
    };
    let mut notebook = ExportNotebook {
        name: tree.name.clone(),
        color: tree.color.map(rgb_of),
        ..ExportNotebook::default()
    };
    let mut chosen: Option<ExportSection> = None;
    fn find<'a>(nodes: &'a [TreeNode], rel: &str) -> Option<&'a SectionEntry> {
        nodes.iter().find_map(|n| match n {
            TreeNode::Section(s) if s.rel_path == rel => Some(s),
            TreeNode::Group(g) => find(&g.children, rel),
            TreeNode::Section(_) => None,
        })
    }
    match scope {
        ExportScope::Section(rel) => {
            let rel = rel.trim().trim_matches('/').replace('\\', "/");
            let Some(s) = find(&tree.nodes, &rel) else {
                return fail(format!("The section {rel} was not found in the notebook."));
            };
            chosen = Some(walk.section(s)?);
        }
        ExportScope::Notebook => {
            for node in &tree.nodes {
                match node {
                    TreeNode::Section(s) => notebook.sections.push(walk.section(s)?),
                    TreeNode::Group(g) => notebook.groups.push(walk.group(g, 0)?),
                }
            }
        }
    }
    link_pass(&mut notebook, &mut chosen, root);
    Ok(Collected {
        notebook,
        section: chosen,
        sections: walk.sections,
        pages: walk.pages,
        unreadable: walk.unreadable,
        root: root.to_path_buf(),
    })
}

/// A GUID for `seed`: the version 4 shape OneNote's own identifiers have, made from a hash so
/// the same seed gives the same GUID within one export.
fn guid_for(seed: &str) -> String {
    let mut g = notecraft_onenote::write::md5::md5(seed.as_bytes());
    g[7] = (g[7] & 0x0F) | 0x40;
    g[8] = (g[8] & 0x3F) | 0x80;
    notecraft_onenote::Guid(g).to_string()
}

fn link_folder(
    sections: &mut [ExportSection],
    groups: &mut [ExportGroup],
    nonce: &str,
    path: &str,
    targets: &mut Vec<LinkTarget>,
    depth: usize,
) {
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    let files = notecraft_onenote::write::notebook::section_file_names(&names);
    for (s, file) in sections.iter_mut().zip(files) {
        link_section(s, &file, nonce, path, targets);
    }
    if depth > 16 {
        return;
    }
    for g in groups.iter_mut() {
        let sub = format!("{path}{}/", g.name);
        link_folder(
            &mut g.sections,
            &mut g.groups,
            nonce,
            &sub,
            targets,
            depth + 1,
        );
    }
}

fn link_section(
    s: &mut ExportSection,
    file: &str,
    nonce: &str,
    path: &str,
    targets: &mut Vec<LinkTarget>,
) {
    let guid = guid_for(&format!("{nonce}|section|{path}{}", s.name));
    s.guid = Some(guid.clone());
    for (i, p) in s.pages.iter_mut().enumerate() {
        let page_guid = guid_for(&format!("{nonce}|page|{path}{}|{i}|{}", s.name, p.title));
        p.guid = Some(page_guid.clone());
        if p.path.is_empty() {
            continue;
        }
        targets.push(LinkTarget {
            id: p.path.clone(),
            path: p.path.clone(),
            title: p.title.clone(),
            section_file: file.to_owned(),
            section_guid: guid.clone(),
            page_guid: Some(page_guid),
        });
    }
}

fn link_set(
    sections: &mut [ExportSection],
    groups: &mut [ExportGroup],
    map: &std::sync::Arc<LinkMap>,
    depth: usize,
) {
    for s in sections.iter_mut() {
        for p in &mut s.pages {
            p.links = Some(map.clone());
        }
    }
    if depth > 16 {
        return;
    }
    for g in groups.iter_mut() {
        link_set(&mut g.sections, &mut g.groups, map, depth + 1);
    }
}

/// Give the sections and pages their GUIDs and every page the map of the pages a `[[link]]`
/// can point to, so a link between pages of the export is a OneNote page link
/// (docs/onenote-write.md section 24.2). The GUIDs are new for each export (a copy of a
/// notebook opened beside the first would otherwise be taken for the same notebook).
fn link_pass(nb: &mut ExportNotebook, chosen: &mut Option<ExportSection>, root: &Path) {
    let nonce = format!(
        "{}|{}",
        root.display(),
        crate::onenote_store::unix_seconds()
    );
    let mut targets: Vec<LinkTarget> = Vec::new();
    match chosen {
        Some(s) => {
            let file = notecraft_onenote::write::notebook::section_file_names(&[s.name.as_str()])
                .into_iter()
                .next()
                .unwrap_or_default();
            link_section(s, &file, &nonce, "", &mut targets);
            let map = LinkMap::shared(targets);
            for p in &mut s.pages {
                p.links = Some(map.clone());
            }
        }
        None => {
            link_folder(
                &mut nb.sections,
                &mut nb.groups,
                &nonce,
                "",
                &mut targets,
                0,
            );
            let map = LinkMap::shared(targets);
            link_set(&mut nb.sections, &mut nb.groups, &map, 0);
        }
    }
}

/// What an export wrote: the bytes and what could not be expressed.
pub struct Exported {
    /// The `.one` or `.onepkg` bytes; empty for a folder export (see `files`).
    pub bytes: Vec<u8>,
    /// For a folder export: the files, as paths with `/` separators.
    pub files: Vec<PackEntry>,
    pub report: ExportReport,
    pub sections: usize,
    pub pages: usize,
}

impl Exported {
    /// The report as plain text lines.
    pub fn report_lines(&self) -> Vec<String> {
        self.report.lines()
    }

    /// How many pages the report names as losing something.
    pub fn findings(&self) -> usize {
        self.report.items.len()
    }
}

fn add_notes(report: &mut ExportReport, notes: &[notecraft_onenote::write::WriteNote]) {
    for n in notes {
        let kind = match n.kind {
            // A link target that is not an address has been reported by the mapping already.
            NoteKind::LinkTarget => continue,
            NoteKind::MissingData => ReportKind::PictureMissing,
            NoteKind::Clamped => ReportKind::Approximated,
            NoteKind::Dropped => ReportKind::Dropped,
        };
        report.items.push(ExportItem {
            kind,
            page: n.where_.clone(),
            detail: n.detail.clone(),
        });
    }
}

fn unreadable_items(report: &mut ExportReport, unreadable: &[String]) {
    for u in unreadable {
        report.items.push(ExportItem {
            kind: ReportKind::Dropped,
            page: u.clone(),
            detail: "the page could not be read and was not written".to_owned(),
        });
    }
}

impl Collected {
    /// Add the conversion report page `source` (markdown text) to the notebook. A top-level
    /// "Conversion report" section of an earlier conversion is reused: the page replaces its
    /// page titled "Conversion report" (keeping that page's GUID), or goes first, so converting
    /// back and forth keeps one report section (hand check A.6, docs/onenote-write.md section
    /// 29). Otherwise a new section is added.
    pub fn add_report_section(&mut self, source: String) {
        use crate::convert_report::REPORT_TITLE;
        let existing = self
            .notebook
            .sections
            .iter_mut()
            .find(|s| s.name.trim().eq_ignore_ascii_case(REPORT_TITLE));
        if let Some(section) = existing {
            let fresh = |guid: Option<String>| ExportPage {
                title: REPORT_TITLE.to_owned(),
                level: 1,
                source: source.clone(),
                guid,
                ..ExportPage::default()
            };
            match section
                .pages
                .iter_mut()
                .find(|p| p.title.trim().eq_ignore_ascii_case(REPORT_TITLE))
            {
                Some(page) => *page = fresh(page.guid.take()),
                None => {
                    section.pages.insert(0, fresh(None));
                    self.pages += 1;
                }
            }
            return;
        }
        let name = crate::convert_report::unique_title(
            self.notebook.sections.iter().map(|s| s.name.as_str()),
        );
        self.notebook.sections.push(ExportSection {
            guid: None,
            name,
            scope: String::new(),
            color: None,
            pages: vec![ExportPage {
                title: crate::convert_report::REPORT_TITLE.to_owned(),
                level: 1,
                source,
                ..ExportPage::default()
            }],
            tags: None,
        });
        self.sections += 1;
        self.pages += 1;
    }

    /// The chosen section as `.one` bytes.
    pub fn section_bytes(&self, opts: &WriteOptions) -> Result<Exported, ExportError> {
        let Some(section) = &self.section else {
            return fail("No section was chosen.");
        };
        let media = FolderMedia {
            root: self.root.clone(),
        };
        let mut report = ExportReport::default();
        unreadable_items(&mut report, &self.unreadable);
        let tree = export_section(section, &media, &mut report);
        let written = write_section(&tree, opts)?;
        add_notes(&mut report, &written.notes);
        check(&written.bytes)?;
        Ok(Exported {
            bytes: written.bytes,
            files: Vec::new(),
            report,
            sections: 1,
            pages: self.pages,
        })
    }

    fn notebook_tree(&self, report: &mut ExportReport) -> notecraft_onenote::tree::Notebook {
        let media = FolderMedia {
            root: self.root.clone(),
        };
        unreadable_items(report, &self.unreadable);
        export_notebook(&self.notebook, &media, report)
    }

    /// The notebook as a `.onepkg` (stored, or MSZIP when `compress`).
    pub fn package_bytes(
        &self,
        opts: &WriteOptions,
        compress: bool,
    ) -> Result<Exported, ExportError> {
        let mut report = ExportReport::default();
        let tree = self.notebook_tree(&mut report);
        let (entries, notes) = notebook_files(&tree, opts)?;
        add_notes(&mut report, &notes);
        for e in &entries {
            if e.path.ends_with(".one") {
                check(&e.data)?;
            }
        }
        let pack = if compress { Pack::Mszip } else { Pack::None };
        let bytes = write_cab(&entries, pack)?;
        Ok(Exported {
            bytes,
            files: Vec::new(),
            report,
            sections: self.sections,
            pages: self.pages,
        })
    }

    /// The notebook as the files of a notebook folder.
    pub fn folder_files(&self, opts: &WriteOptions) -> Result<Exported, ExportError> {
        let mut report = ExportReport::default();
        let tree = self.notebook_tree(&mut report);
        let (files, notes) = notebook_files(&tree, opts)?;
        add_notes(&mut report, &notes);
        for e in &files {
            if e.path.ends_with(".one") {
                check(&e.data)?;
            }
        }
        Ok(Exported {
            bytes: Vec::new(),
            files,
            report,
            sections: self.sections,
            pages: self.pages,
        })
    }
}

/// The writer options of every export.
pub fn write_options() -> WriteOptions {
    WriteOptions::default()
}

/// One section of the notebook folder `root` (`rel` is its folder path) as `.one` bytes.
pub fn section_export(
    root: &Path,
    rel: &str,
    tags: Option<&TagSet>,
) -> Result<Exported, ExportError> {
    collect_with(root, &ExportScope::Section(rel.to_owned()), tags)?.section_bytes(&write_options())
}

/// The notebook folder `root` as `.onepkg` bytes.
pub fn package_export(
    root: &Path,
    compress: bool,
    tags: Option<&TagSet>,
) -> Result<Exported, ExportError> {
    collect_with(root, &ExportScope::Notebook, tags)?.package_bytes(&write_options(), compress)
}

/// The notebook folder `root` as the files of a OneNote notebook folder.
pub fn folder_export(root: &Path, tags: Option<&TagSet>) -> Result<Exported, ExportError> {
    collect_with(root, &ExportScope::Notebook, tags)?.folder_files(&write_options())
}

/// The strict check of the writer: a file that fails it is never handed out.
pub fn check(bytes: &[u8]) -> Result<(), ExportError> {
    let problems = strict::check(bytes);
    if problems.is_empty() {
        Ok(())
    } else {
        tracing::error!(?problems, "a OneNote file failed the strict self-check");
        fail("The OneNote file failed its own check and was not written. This is a bug; please report it.")
    }
}

/// Write the files of a folder export under `dir` (made when missing), each atomically. Existing
/// files with the same names are replaced.
pub fn write_folder(dir: &Path, files: &[PackEntry]) -> Result<(), ExportError> {
    for f in files {
        let rel = Path::new(&f.path);
        if !rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return fail("The notebook has a file name that cannot be written.");
        }
        let target = dir.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| ExportError(format!("A folder could not be made: {err}")))?;
        }
        craft_atomic::atomic_write(&target, &f.data).map_err(|err| {
            ExportError(format!("{} could not be written: {err}", target.display()))
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_onenote::error::ReadOptions;
    use notecraft_onenote::{read_package, read_section, NoFiles};

    fn notebook(dir: &Path) {
        fs::create_dir_all(dir.join("Work")).expect("section");
        fs::create_dir_all(dir.join("Group/Inner")).expect("group");
        fs::write(
            dir.join("Work/Plan.md"),
            "---\ntitle: The plan\ncreated: 2026-10-14T09:30:00-05:00\n---\nSee [site](https://example.org/x).\n",
        )
        .expect("page");
        fs::write(dir.join("Work/Notes.md"), "Plain note\n").expect("page");
        fs::write(dir.join("Group/Inner/Deep.md"), "Deep text\n").expect("page");
    }

    #[test]
    fn stamps_parse_with_offsets() {
        assert_eq!(parse_stamp("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(
            parse_stamp("2026-10-14T09:30:00-05:00"),
            parse_stamp("2026-10-14T14:30:00Z")
        );
        assert_eq!(parse_stamp("2026-11-05T15:07Z"), Some(1_793_891_220));
        assert_eq!(parse_stamp("nonsense"), None);
    }

    #[test]
    fn a_section_exports_and_reads_back() {
        let dir = tempfile::TempDir::new().expect("dir");
        notebook(dir.path());
        let got = collect(dir.path(), &ExportScope::Section("Work".into())).expect("collect");
        let out = got.section_bytes(&WriteOptions::default()).expect("write");
        let back = read_section(&out.bytes, &NoFiles, &ReadOptions::default())
            .expect("read")
            .value;
        assert_eq!(back.pages.len(), 2);
        assert!(back.pages.iter().any(|p| p.title == "The plan"));
        assert_eq!(out.sections, 1);
        assert_eq!(out.pages, 2);
        assert!(
            got.notebook.sections.is_empty(),
            "a section export does not map the notebook"
        );
    }

    #[test]
    fn a_notebook_exports_as_a_package_and_as_a_folder() {
        let dir = tempfile::TempDir::new().expect("dir");
        notebook(dir.path());
        let got = collect(dir.path(), &ExportScope::Notebook).expect("collect");
        let pkg = got
            .package_bytes(&WriteOptions::default(), true)
            .expect("package");
        let read = read_package(&pkg.bytes, &ReadOptions::default()).expect("read");
        assert_eq!(read.value.entries.len(), 1);
        assert_eq!(read.value.groups.len(), 1);
        let folder = got.folder_files(&WriteOptions::default()).expect("folder");
        let out = tempfile::TempDir::new().expect("out");
        write_folder(out.path(), &folder.files).expect("write");
        assert!(out.path().join("Open Notebook.onetoc2").is_file());
        assert!(out.path().join("Work.one").is_file());
        assert!(out.path().join("Group/Inner.one").is_file() || out.path().join("Group").is_dir());
    }

    #[test]
    fn a_page_with_ink_exports_its_strokes_with_their_pens() {
        use notecraft_core::InkPoint;
        use notecraft_onenote::tree::PageContent;
        let dir = tempfile::TempDir::new().expect("dir");
        fs::create_dir_all(dir.path().join("Work")).expect("section");
        let stroke = |id: &str, tool, color, width| Stroke {
            id: id.into(),
            tool,
            color,
            width,
            texture: InkTexture::Plain,
            points: vec![InkPoint::new(0.0, 0.0, 0.5), InkPoint::new(96.0, 48.0, 1.0)],
        };
        let strokes = vec![
            stroke(
                "a",
                InkTool::Pen,
                InkColor([231, 18, 37, 255]),
                96.0 / 25.4 / 4.0,
            ),
            stroke(
                "b",
                InkTool::Highlighter,
                InkColor([255, 252, 0, 128]),
                5.0 * 96.0 / 25.4,
            ),
            stroke("c", InkTool::Pen, InkColor::BLACK, 96.0 / 25.4),
        ];
        let text = notecraft_storage::write_canvas_ordered(
            "---\ntitle: Ink\n---\nbody\n",
            &strokes,
            &[],
            &[],
            &[],
            &[],
        )
        .expect("canvas");
        fs::write(dir.path().join("Work/Ink.notecraft"), text).expect("page");
        let got = collect(dir.path(), &ExportScope::Section("Work".into())).expect("collect");
        let out = got.section_bytes(&WriteOptions::default()).expect("write");
        assert!(strict::check(&out.bytes).is_empty());
        let back = read_section(&out.bytes, &NoFiles, &ReadOptions::default())
            .expect("read")
            .value;
        let got: Vec<_> = back.pages[0]
            .content
            .iter()
            .filter_map(|c| match c {
                PageContent::Ink(g) => g.strokes.first().cloned(),
                _ => None,
            })
            .collect();
        assert_eq!(got.len(), 3);
        // One inch is 2540 hundredths of a millimeter; half an inch down is 1270.
        assert_eq!((got[0].points[1].x, got[0].points[1].y), (2540, 1270));
        assert_eq!(got[0].points[0].pressure, Some(16_384));
        assert_eq!(got[0].pen.color, Some(Rgb(231, 18, 37)));
        assert_eq!(got[0].pen.width, Some(25));
        assert!(!got[0].pen.highlighter);
        assert!(got[1].pen.highlighter);
        assert_eq!(got[1].pen.width, Some(500));
        assert_eq!(got[1].pen.transparency, Some(127));
        assert_eq!(got[1].points[0].pressure, None);
        // The default pen is written without a color or size.
        assert_eq!(got[2].pen.color, None);
        assert_eq!(got[2].pen.width, None);
    }

    /// One text block and one stroke drawn over it, written through the export path and read
    /// back: the stroke's first point (hundredths of a millimeter) and the text outline's
    /// position (half inches) are the same place (docs/onenote-write.md section 18.4).
    fn aligned(
        text: &str,
        canvas_containers: &[notecraft_storage::CanvasContainer],
        at: (f32, f32),
    ) {
        use notecraft_core::InkPoint;
        use notecraft_onenote::tree::PageContent;
        let dir = tempfile::TempDir::new().expect("dir");
        fs::create_dir_all(dir.path().join("Work")).expect("section");
        let stroke = Stroke {
            id: "s1".into(),
            tool: InkTool::Highlighter,
            color: InkColor([255, 252, 0, 128]),
            width: 12.0,
            texture: InkTexture::Plain,
            points: vec![
                InkPoint::new(at.0, at.1, 1.0),
                InkPoint::new(at.0 + 300.0, at.1, 1.0),
            ],
        };
        let page = notecraft_storage::write_canvas_ordered(
            text,
            &[stroke],
            canvas_containers,
            &[],
            &[],
            &[],
        )
        .expect("canvas");
        fs::write(dir.path().join("Work/Over.notecraft"), page).expect("page");
        let got = collect(dir.path(), &ExportScope::Section("Work".into())).expect("collect");
        let out = got.section_bytes(&WriteOptions::default()).expect("write");
        let back = read_section(&out.bytes, &NoFiles, &ReadOptions::default())
            .expect("read")
            .value;
        let content = &back.pages[0].content;
        let outline = content
            .iter()
            .find_map(|c| match c {
                PageContent::Outline(o) => Some(o),
                _ => None,
            })
            .expect("the text outline");
        let ink = content
            .iter()
            .find_map(|c| match c {
                PageContent::Ink(g) => g.strokes.first(),
                _ => None,
            })
            .expect("the stroke");
        let (ox, oy) = (outline.x.expect("x"), outline.y.expect("y"));
        // The ink unit is a hundredth of a millimeter, 1270 to the half inch.
        let (ix, iy) = (
            ink.points[0].x as f32 / 1270.0,
            ink.points[0].y as f32 / 1270.0,
        );
        assert!(
            (ox - ix).abs() < 0.002,
            "x: outline {ox} half inches, ink {ix}"
        );
        assert!(
            (oy - iy).abs() < 0.002,
            "y: outline {oy} half inches, ink {iy}"
        );
    }

    #[test]
    fn ink_over_flowing_text_lands_on_the_text_outline() {
        // No container has a place: the text flows from the canvas's own origin (48, 124).
        aligned(
            "---\ntitle: Over\n---\nA line of text to strike through.\n",
            &[],
            (48.0, 124.0),
        );
    }

    #[test]
    fn ink_over_a_placed_container_lands_on_the_text_outline() {
        let text = "---\ntitle: Over\n---\n<!-- notecraft:container id=c1 -->\nA placed line.\n";
        let at = notecraft_storage::CanvasContainer {
            id: "c1".into(),
            x: 310.0,
            y: 205.0,
            w: Some(420.0),
        };
        aligned(text, &[at], (310.0, 205.0));
    }

    #[test]
    fn shapes_and_the_page_look_are_exported() {
        use notecraft_onenote::observed::shape::InkShapeKind;
        use notecraft_onenote::tree::PageContent;
        let dir = tempfile::TempDir::new().expect("dir");
        fs::create_dir_all(dir.path().join("Work")).expect("section");
        let mut rect = Shape::from_corners(
            "sh1",
            ShapeKind::Rectangle,
            notecraft_core::Vec2::new(96.0, 192.0),
            notecraft_core::Vec2::new(384.0, 288.0),
            InkColor([0, 79, 139, 255]),
            96.0 / 25.4,
        );
        rect.fill = Some(InkColor([255, 0, 0, 255]));
        let star = Shape::from_corners(
            "sh2",
            ShapeKind::Star,
            notecraft_core::Vec2::new(500.0, 200.0),
            notecraft_core::Vec2::new(600.0, 300.0),
            InkColor::BLACK,
            2.0,
        );
        let arrow = Shape::from_corners(
            "sh3",
            ShapeKind::Arrow,
            notecraft_core::Vec2::new(96.0, 400.0),
            notecraft_core::Vec2::new(300.0, 350.0),
            InkColor::BLACK,
            96.0 / 25.4,
        );
        let text = notecraft_storage::write_canvas_ordered(
            "---\ntitle: Look\nnotecraft:\n  paper: grid\n  paper_spacing: large\n  color: \"#FFC8C8\"\n---\nbody\n",
            &[],
            &[],
            &[],
            &[rect, star, arrow],
            &[],
        )
        .expect("canvas");
        fs::write(dir.path().join("Work/Look.notecraft"), text).expect("page");
        let got = collect(dir.path(), &ExportScope::Section("Work".into())).expect("collect");
        let out = got.section_bytes(&WriteOptions::default()).expect("write");
        assert!(strict::check(&out.bytes).is_empty());
        let back = read_section(&out.bytes, &NoFiles, &ReadOptions::default())
            .expect("read")
            .value;
        let page = &back.pages[0];
        assert_eq!(page.color, Some(Rgb(0xFF, 0xC8, 0xC8)));
        assert_eq!(page.rules.as_ref().map(|r| r.preset), Some(7));
        let shapes: Vec<_> = page
            .content
            .iter()
            .filter_map(|c| match c {
                PageContent::Ink(g) => g.shape.map(|s| (s, g.strokes.len())),
                _ => None,
            })
            .collect();
        assert_eq!(shapes.len(), 2, "{shapes:?}");
        assert_eq!(shapes[0].0.kind, InkShapeKind::Rectangle);
        // 96 page units are an inch: 2540 hundredths of a millimeter, to a unit.
        assert!((shapes[0].0.x - 2540).abs() <= 1 && (shapes[0].0.y - 5080).abs() <= 1);
        assert!((shapes[0].0.w - 7620).abs() <= 1 && (shapes[0].0.h - 2540).abs() <= 1);
        assert_eq!(shapes[1].0.kind, InkShapeKind::Arrow);
        assert_eq!(shapes[1].1, 2, "an arrow is a line and a head");
        // The pen of the rectangle outline carries its color and weight (1 mm is the default).
        let pen = page
            .content
            .iter()
            .find_map(|c| match c {
                PageContent::Ink(g) if g.shape.map(|s| s.kind) == Some(InkShapeKind::Rectangle) => {
                    g.strokes.first().map(|s| s.pen)
                }
                _ => None,
            })
            .expect("pen");
        assert_eq!(pen.color, Some(Rgb(0, 79, 139)));
        assert_eq!(pen.width, None);
        // The star has no OneNote kind: ink outline, reported. The fill is reported too.
        let lines = out.report_lines().join("\n");
        assert!(lines.contains("Shapes written as ink"), "{lines}");
        let items: Vec<&str> = out.report.items.iter().map(|i| i.detail.as_str()).collect();
        assert!(items.iter().any(|d| d.contains("Star")), "{items:?}");
        assert!(items.iter().any(|d| d.contains("fill")), "{items:?}");
        let ink_strokes: usize = page
            .content
            .iter()
            .map(|c| match c {
                PageContent::Ink(g) if g.shape.is_none() => g.strokes.len(),
                _ => 0,
            })
            .sum();
        assert!(ink_strokes >= 1);
    }

    #[test]
    fn a_missing_section_is_an_error() {
        let dir = tempfile::TempDir::new().expect("dir");
        notebook(dir.path());
        let err = collect(dir.path(), &ExportScope::Section("Nope".into()))
            .err()
            .expect("error");
        assert!(err.to_string().contains("Nope"));
    }
}
