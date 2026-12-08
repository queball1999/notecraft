//! One page: frontmatter, note containers, and the canvas block (docs/markdown.md sections 2.5,
//! 3.1, 3.3, and 3.4).

use std::collections::BTreeMap;

use notecraft_core::{
    simplify, InkColor, InkPoint, InkTexture, InkTool, Shape, ShapeKind, Stroke, Vec2,
};
use notecraft_markdown::{
    blocks_to_markdown, marker_line, page_to_markdown, Block, BlockKind, LineEnding, Run, Value,
};
use notecraft_onenote::observed::shape::{InkShape, InkShapeKind};
use notecraft_onenote::tree::{ElementContent, InkPen, OutlineChild, Page, PageContent, PageRules};
use notecraft_onenote::WarnKind;
use notecraft_storage::{write_canvas_ordered, CanvasContainer, CanvasObject};

use crate::ctx::{PageCtx, Shared};
use crate::output::ImportPage;
use crate::report::{Kind, Scope};
use crate::text::blk;
use crate::util::{clip, px, rfc3339};

/// The planned name of a page.
pub(crate) struct Planned<'a> {
    pub page: &'a Page,
    /// The file name without its extension.
    pub stem: String,
    pub title: String,
    pub level: u8,
    pub scope: Scope,
}

/// Paper sizes by their size in half inches (OneNote's PageWidth and PageHeight, [MS-ONE]
/// 2.3.6 and 2.3.7), as the page style keys of docs/markdown.md section 2.5 name them.
fn paper_size(width: f32, height: f32) -> Option<&'static str> {
    const SIZES: [(&str, f32, f32); 4] = [
        ("letter", 17.0, 22.0),
        ("legal", 17.0, 28.0),
        ("a4", 16.54, 23.39),
        ("a5", 11.69, 16.54),
    ];
    SIZES
        .iter()
        .find(|(_, w, h)| (width - w).abs() < 0.2 && (height - h).abs() < 0.2)
        .map(|(name, _, _)| *name)
}

fn collect_texts<'t>(
    children: &'t [OutlineChild],
    out: &mut Vec<&'t notecraft_onenote::tree::RichText>,
    depth: usize,
) {
    if depth > 48 {
        return;
    }
    for child in children {
        match child {
            OutlineChild::Group(g) => collect_texts(g, out, depth + 1),
            OutlineChild::Element(e) => {
                for c in &e.content {
                    match c {
                        ElementContent::Text(rt) => out.push(rt),
                        ElementContent::Table(t) => {
                            for cell in t.cells.iter().flatten() {
                                collect_texts(&cell.content, out, depth + 1);
                            }
                        }
                        _ => {}
                    }
                }
                collect_texts(&e.children, out, depth + 1);
            }
        }
    }
}

fn pick<K: Clone>(m: &BTreeMap<K, usize>) -> Option<K> {
    m.iter().max_by_key(|(_, n)| **n).map(|(k, _)| k.clone())
}

/// The most common font and size of the page's text (by characters).
fn base_look(page: &Page) -> (Option<String>, Option<u16>) {
    let mut texts = Vec::new();
    for c in &page.content {
        if let PageContent::Outline(o) = c {
            collect_texts(&o.children, &mut texts, 0);
        }
    }
    let mut fonts: BTreeMap<String, usize> = BTreeMap::new();
    let mut sizes: BTreeMap<u16, usize> = BTreeMap::new();
    for rt in texts {
        let style = rt.style_format.as_ref();
        for run in &rt.runs {
            let n = run.text.chars().count();
            if let Some(f) = run
                .format
                .font
                .clone()
                .or_else(|| style.and_then(|s| s.font.clone()))
            {
                *fonts.entry(f).or_default() += n;
            }
            if let Some(s) = run.format.size.or_else(|| style.and_then(|s| s.size)) {
                *sizes.entry(s).or_default() += n;
            }
        }
    }
    (pick(&fonts), pick(&sizes))
}

/// Hundredths of a millimeter to page units (1/96 inch).
const INK_UNIT: f32 = 96.0 / 2540.0;
const MAX_PRESSURE: i32 = 32_767;
/// The pen size when the file gives none (observed: 1 mm, in hundredths of a millimeter).
const DEFAULT_PEN_SIZE: u32 = 100;

/// The tool, color, and width of a stroke from its pen (observed, docs/onenote-import.md 13.2).
/// The width is the pen width in page units; a highlighter's transparency becomes the alpha of
/// its color, and a pen's too when the file gives one.
fn pen_look(pen: &InkPen) -> (InkTool, InkColor, f32) {
    let (r, g, b) = pen.color.map_or((0x1F, 0x1F, 0x1F), |c| (c.0, c.1, c.2));
    let alpha = pen.transparency.map_or(u8::MAX, |t| u8::MAX - t);
    let tool = if pen.highlighter {
        InkTool::Highlighter
    } else {
        InkTool::Pen
    };
    let hmm = pen.width.unwrap_or(DEFAULT_PEN_SIZE) as f32;
    (tool, InkColor([r, g, b, alpha]), hmm * INK_UNIT)
}

/// The NoteCraft shape for a shape of the file: the kind, the box in page units, and the pen
/// color and width of its outline (observed: the pen is the only place a color or a weight
/// could be; every shape in the samples had the default pen). OneNote shapes have no fill.
fn shape_of(sh: &InkShape, pen: &InkPen, number: usize) -> Option<Shape> {
    let kind = match sh.kind {
        InkShapeKind::Line => ShapeKind::Line,
        InkShapeKind::Arrow => ShapeKind::Arrow,
        InkShapeKind::Rectangle => ShapeKind::Rectangle,
        InkShapeKind::Oval => ShapeKind::Ellipse,
        InkShapeKind::Triangle => ShapeKind::Triangle,
        InkShapeKind::Diamond => ShapeKind::Diamond,
        InkShapeKind::Axes => ShapeKind::Axes,
    };
    let (_, color, width) = pen_look(pen);
    let at = |x: i32, y: i32| Vec2::new(x as f32 * INK_UNIT, y as f32 * INK_UNIT);
    let (a, b) = (
        at(sh.x, sh.y),
        at(sh.x.saturating_add(sh.w), sh.y.saturating_add(sh.h)),
    );
    Some(Shape::from_corners(
        format!("sh{number}"),
        kind,
        a,
        b,
        InkColor([color.0[0], color.0[1], color.0[2], u8::MAX]),
        width,
    ))
}

/// The file keys for a rule line preset (observed ids: 1 lines, 2 college, 7 large grid).
fn rule_keys(r: &PageRules) -> Option<(&'static str, Option<&'static str>)> {
    match r.preset {
        1 => Some(("lined", Some("narrow"))),
        2 => Some(("lined", None)),
        7 => Some(("grid", Some("large"))),
        _ => None,
    }
}

fn rule_color(r: &PageRules) -> Option<String> {
    let [r, g, b, a] = r.sets.first()?.color?;
    Some(if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    })
}

/// The files of the page that have printout pages, by printout group: the file name without
/// its extension.
fn printout_files(page: &Page) -> BTreeMap<String, String> {
    fn walk(children: &[OutlineChild], depth: usize, found: &mut Vec<(String, String)>) {
        if depth > 48 {
            return;
        }
        for c in children {
            match c {
                OutlineChild::Element(e) => {
                    for content in &e.content {
                        if let ElementContent::File(f) = content {
                            if let (Some(group), Some(stem)) = (&f.printout_group, file_stem(f)) {
                                found.push((group.clone(), stem));
                            }
                        }
                    }
                    walk(&e.children, depth + 1, found);
                }
                OutlineChild::Group(g) => walk(g, depth + 1, found),
            }
        }
    }
    let mut found = Vec::new();
    for c in &page.content {
        match c {
            PageContent::Outline(o) => walk(&o.children, 0, &mut found),
            PageContent::File(f) => {
                if let (Some(group), Some(stem)) = (&f.printout_group, file_stem(f)) {
                    found.push((group.clone(), stem));
                }
            }
            _ => {}
        }
    }
    // Only a group that has page pictures on this page is a printout.
    found
        .into_iter()
        .filter(|(g, _)| page.printout_pages.iter().any(|p| &p.group == g))
        .collect()
}

fn file_stem(f: &notecraft_onenote::tree::EmbeddedFile) -> Option<String> {
    let name = f
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .or_else(|| {
            f.source_path
                .as_deref()
                .and_then(|p| p.rsplit(['/', '\\']).next())
                .filter(|n| !n.trim().is_empty())
        })?;
    let name = crate::util::clean_name(name)?;
    let stem = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= 5 => stem.to_owned(),
        _ => name,
    };
    Some(stem)
}

/// The indexes of `page.content` in the order the page is written: file order, except that
/// the page pictures of a printout come together, by page number, where the first of them was.
fn content_order(page: &Page, printouts: &BTreeMap<String, String>) -> Vec<usize> {
    let group_of = |index: usize| {
        page.printout_pages
            .iter()
            .find(|p| p.content_index == index && printouts.contains_key(&p.group))
    };
    let mut order = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for index in 0..page.content.len() {
        match group_of(index) {
            None => order.push(index),
            Some(first) => {
                if done.contains(&first.group.as_str()) {
                    continue;
                }
                done.push(first.group.as_str());
                let mut pages: Vec<_> = page
                    .printout_pages
                    .iter()
                    .filter(|p| p.group == first.group)
                    .collect();
                pages.sort_by_key(|p| (p.page, p.content_index));
                order.extend(pages.iter().map(|p| p.content_index));
            }
        }
    }
    order
}

fn is_markup_free(blocks: &[Block]) -> bool {
    blocks
        .iter()
        .all(|b| matches!(b.kind, BlockKind::Html { .. }))
}

pub(crate) fn map_page(shared: &mut Shared, input: Planned<'_>) -> ImportPage {
    let page = input.page;
    let mut ctx = PageCtx::new(shared, input.scope.clone());
    let (font, size) = base_look(page);
    ctx.base_font = font;
    ctx.base_size = size;

    // Containers: one per outline.
    let mut containers: Vec<CanvasContainer> = Vec::new();
    let mut parts: Vec<String> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for c in &page.content {
        let PageContent::Outline(outline) = c else {
            continue;
        };
        let blocks = ctx.outline_blocks(&outline.children);
        if blocks.is_empty() || is_markup_free(&blocks) {
            continue;
        }
        let id = format!("c{}", parts.len() + 1);
        if outline.x.is_some() || outline.y.is_some() {
            containers.push(CanvasContainer {
                id: id.clone(),
                x: px(outline.x).unwrap_or(0.0),
                y: px(outline.y).unwrap_or(0.0),
                w: px(outline.width).filter(|w| *w > 0.0),
            });
        }
        parts.push(format!(
            "{}\n{}",
            marker_line(&id),
            crate::native::unmark(blocks_to_markdown(&blocks, LineEnding::Lf))
        ));
        ids.push(id);
    }

    // Pictures and files that sit on the page itself.
    let mut objects: Vec<CanvasObject> = Vec::new();
    let mut tail: Vec<Block> = Vec::new();
    let mut backgrounds: Vec<String> = Vec::new();
    let printouts = printout_files(page);
    ctx.shared.summary.printouts += printouts.len();
    for index in content_order(page, &printouts) {
        let Some(c) = page.content.get(index) else {
            continue;
        };
        match c {
            PageContent::Image(img) => {
                // A page of a file printout is named like the NoteCraft printout names its
                // pages: "<file> page N" (docs/onenote-import.md section 13.10).
                let named;
                let img = match page
                    .printout_pages
                    .iter()
                    .find(|p| p.content_index == index)
                    .and_then(|p| printouts.get(&p.group).map(|stem| (p.page, stem)))
                {
                    Some((n, stem)) => {
                        let mut renamed = img.clone();
                        renamed.file_name = Some(format!("{stem} page {n}.png"));
                        renamed.alt_text = Some(format!("{stem} page {n}"));
                        named = renamed;
                        &named
                    }
                    None => img,
                };
                let Some(w) = ctx.image_run(img) else {
                    continue;
                };
                let nth = ctx.occurrence(&w.token, w.file);
                let id = ctx.object_id(w.file);
                if img.is_background {
                    backgrounds.push(id.clone());
                }
                objects.push(CanvasObject {
                    id,
                    file: w.file,
                    src: w.token,
                    nth,
                    x: px(img.x).unwrap_or(0.0),
                    y: px(img.y).unwrap_or(0.0),
                });
                tail.push(blk(BlockKind::Paragraph { runs: vec![w.run] }));
                if let Some(link) = ctx.picture_link(img) {
                    tail.push(blk(BlockKind::Paragraph { runs: vec![link] }));
                }
            }
            PageContent::File(f) => {
                let Some(w) = ctx.file_run(f) else {
                    continue;
                };
                let nth = ctx.occurrence(&w.token, true);
                let id = ctx.object_id(true);
                objects.push(CanvasObject {
                    id,
                    file: true,
                    src: w.token,
                    nth,
                    x: px(f.x).unwrap_or(0.0),
                    y: px(f.y).unwrap_or(0.0),
                });
                tail.push(blk(BlockKind::Paragraph {
                    runs: vec![Run {
                        text: w.run.text,
                        link: w.run.link,
                        ..Run::default()
                    }],
                }));
            }
            PageContent::Outline(_) | PageContent::Ink(_) => {}
        }
    }
    if !tail.is_empty() {
        let md = blocks_to_markdown(&tail, LineEnding::Lf);
        match parts.last_mut() {
            Some(last) => {
                last.push('\n');
                last.push_str(&md);
            }
            None => {
                let id = "c1".to_owned();
                parts.push(format!("{}\n{md}", marker_line(&id)));
                ids.push(id);
            }
        }
    }

    // Ink (observed): strokes in hundredths of a millimeter become page units (1/96 inch).
    let mut strokes: Vec<Stroke> = Vec::new();
    let mut shapes: Vec<Shape> = Vec::new();
    let mut ink_skipped = 0usize;
    for c in &page.content {
        let PageContent::Ink(g) = c else {
            continue;
        };
        ink_skipped += g.skipped;
        // A shape of the Shapes gallery becomes a NoteCraft shape (observed, docs/onenote-import.md
        // 13.5); its outline strokes are not imported as ink as well.
        if let Some(shape) = g.shape.as_ref().and_then(|sh| {
            let pen = g.strokes.first().map(|s| s.pen).unwrap_or_default();
            shape_of(sh, &pen, shapes.len() + 1)
        }) {
            shapes.push(shape);
            continue;
        }
        let (ox, oy) = (px(g.x).unwrap_or(0.0), px(g.y).unwrap_or(0.0));
        for s in &g.strokes {
            let points: Vec<InkPoint> = s
                .points
                .iter()
                .map(|p| {
                    InkPoint::new(
                        p.x as f32 * INK_UNIT + ox,
                        p.y as f32 * INK_UNIT + oy,
                        p.pressure
                            .map(|v| v as f32 / MAX_PRESSURE as f32)
                            .unwrap_or(1.0),
                    )
                })
                .collect();
            if points.is_empty() {
                continue;
            }
            let (tool, color, width) = pen_look(&s.pen);
            strokes.push(
                Stroke {
                    id: format!("s{}", strokes.len() + 1),
                    tool,
                    color,
                    width,
                    texture: InkTexture::Plain,
                    points: simplify(&points, 2_000),
                }
                .bounded(),
            );
        }
    }
    if ink_skipped > 0 {
        ctx.note(
            Kind::NotRead,
            format!("{ink_skipped} ink strokes whose points could not be decoded"),
        );
    }
    if !strokes.is_empty() {
        ctx.note(Kind::InkPen, format!("{} ink strokes", strokes.len()));
    }
    if !shapes.is_empty() {
        ctx.note(Kind::InkPen, format!("{} shapes", shapes.len()));
    }

    // Frontmatter.
    let mut entries: Vec<(String, Value)> = Vec::new();
    if input.stem != input.title {
        entries.push(("title".to_owned(), Value::Scalar(input.title.clone())));
    }
    if let Some(t) = page.created.and_then(rfc3339) {
        entries.push(("created".to_owned(), Value::Scalar(t)));
    }
    if let Some(t) = page.modified.and_then(rfc3339) {
        entries.push(("modified".to_owned(), Value::Scalar(t)));
    }
    let mut style: Vec<(String, String)> = Vec::new();
    if let Some((paper, spacing)) = page.rules.as_ref().and_then(rule_keys) {
        style.push(("paper".to_owned(), paper.to_owned()));
        if let Some(sp) = spacing {
            style.push(("paper_spacing".to_owned(), sp.to_owned()));
        }
        if let Some(c) = page.rules.as_ref().and_then(rule_color) {
            style.push(("rule_color".to_owned(), c));
        }
    } else if let Some(r) = &page.rules {
        ctx.note(
            Kind::Reader,
            format!(
                "rule lines preset {} is not decoded; the page has no rule lines",
                r.preset
            ),
        );
    }
    if let Some(c) = page.color {
        style.push((
            "color".to_owned(),
            format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2),
        ));
    }
    if let Some(size) = page
        .width
        .zip(page.height)
        .and_then(|(w, h)| paper_size(w, h).or_else(|| paper_size(h, w)))
    {
        style.push(("paper_size".to_owned(), size.to_owned()));
    }
    if !style.is_empty() {
        entries.push(("notecraft".to_owned(), Value::Map(style)));
    }
    let mut text = page_to_markdown(&entries, &[], LineEnding::Lf);
    if !text.is_empty() && !parts.is_empty() {
        text.push('\n');
    }
    text.push_str(&parts.join("\n"));
    let canvas =
        !containers.is_empty() || !objects.is_empty() || !strokes.is_empty() || !shapes.is_empty();
    if canvas {
        let z: Vec<String> = if backgrounds.is_empty() {
            Vec::new()
        } else {
            let mut z = backgrounds.clone();
            z.extend(
                ids.iter()
                    .filter(|id| containers.iter().any(|c| &c.id == *id))
                    .cloned(),
            );
            z.extend(
                objects
                    .iter()
                    .map(|o| o.id.clone())
                    .filter(|id| !backgrounds.contains(id)),
            );
            z
        };
        if let Ok(out) = write_canvas_ordered(&text, &strokes, &containers, &objects, &shapes, &z) {
            text = out;
        }
    }

    // What the reader said about this page.
    let mut readers: Vec<(Kind, String)> = Vec::new();
    for w in &page.warnings {
        match w.kind {
            WarnKind::NotReadable => {
                let d = w.detail.rsplit(": ").next().unwrap_or(&w.detail);
                readers.push((Kind::NotRead, clip(d, 160)));
            }
            WarnKind::UnknownObject
            | WarnKind::UnknownProperty
            | WarnKind::LinkTargetDropped
            | WarnKind::DeletedPage
            | WarnKind::ConflictPage
            | WarnKind::EncryptedSpace
            | WarnKind::UnreadablePage
            | WarnKind::TooManyWarnings => {}
            other => readers.push((Kind::Reader, format!("{other:?}: {}", clip(&w.detail, 160)))),
        }
    }
    for (kind, detail) in readers {
        ctx.note(kind, detail);
    }
    let attachments = std::mem::take(&mut ctx.attachments);
    let ext = if canvas { "notecraft" } else { "md" };
    if !text.ends_with('\n') && !text.is_empty() {
        text.push('\n');
    }
    ImportPage {
        file: format!("{}.{ext}", input.stem),
        title: input.title,
        level: input.level,
        text,
        attachments,
        guid: page.guid.clone(),
    }
}
