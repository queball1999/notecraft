//! One page: frontmatter, note containers, and the canvas block (docs/markdown.md sections 2.5,
//! 3.1, 3.3, and 3.4).

use std::collections::BTreeMap;

use notecraft_markdown::{
    blocks_to_markdown, marker_line, page_to_markdown, Block, BlockKind, LineEnding, Run, Value,
};
use notecraft_onenote::tree::{ElementContent, OutlineChild, Page, PageContent};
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
            blocks_to_markdown(&blocks, LineEnding::Lf)
        ));
        ids.push(id);
    }

    // Pictures and files that sit on the page itself.
    let mut objects: Vec<CanvasObject> = Vec::new();
    let mut tail: Vec<Block> = Vec::new();
    let mut backgrounds: Vec<String> = Vec::new();
    for c in &page.content {
        match c {
            PageContent::Image(img) => {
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
            PageContent::Outline(_) => {}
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
    if let Some(size) = page
        .width
        .zip(page.height)
        .and_then(|(w, h)| paper_size(w, h).or_else(|| paper_size(h, w)))
    {
        entries.push((
            "notecraft".to_owned(),
            Value::Map(vec![("paper_size".to_owned(), size.to_owned())]),
        ));
    }
    let mut text = page_to_markdown(&entries, &[], LineEnding::Lf);
    if !text.is_empty() && !parts.is_empty() {
        text.push('\n');
    }
    text.push_str(&parts.join("\n"));
    let canvas = !containers.is_empty() || !objects.is_empty();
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
        if let Ok(out) = write_canvas_ordered(&text, &[], &containers, &objects, &[], &z) {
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
    }
}
