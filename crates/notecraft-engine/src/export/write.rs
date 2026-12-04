//! Drawing laid-out pages into a PDF with `krilla` (docs/printing.md section 4).
//!
//! Each tile of a page becomes one PDF page. Page units are mapped to points with one
//! transform and the tile is clipped to its band, so an item that straddles a cut (an image,
//! ink) appears on both pages. Text is written as real text with embedded font subsets and a
//! `ToUnicode` map, so it can be selected, searched, and copied.

use std::collections::HashMap;
use std::sync::Arc;

use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::blend::BlendMode;
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::embed::{AssociationKind, EmbeddedFile, MimeType};
use krilla::geom::{PathBuilder, Point, Rect as KRect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::text::{GlyphId, KrillaGlyph};
use krilla::Document;
use notecraft_canvas::paper::{line_positions, RuleKind};

use super::display::{
    palette, Bitmap, InkShape, Item, Laid, LinkTarget, Rect, Rgb, ShapeDraw, Slot, TextRun,
};
use super::fonts::{FaceSet, Style};
use super::model::{
    PdfError, PdfOptions, PictureSource, MAX_ATTACHMENTS_TOTAL, MAX_ATTACHMENT_BYTES,
};
use super::paginate::{Geometry, FOOTER_PT, MARGIN_PT};
use crate::view::PageStyle;

/// Circle approximation constant for cubic curves.
const KAPPA: f32 = 0.552_284_8;

/// One source page, laid out and cut, ready to draw.
pub struct Planned {
    pub id: String,
    pub laid: Laid,
    pub geometry: Geometry,
    pub tiles: Vec<(f32, f32)>,
    pub style: PageStyle,
    /// Index of this page's first PDF page.
    pub first: usize,
}

fn paint(color: Rgb) -> krilla::paint::Paint {
    rgb::Color::new(color[0], color[1], color[2]).into()
}

fn fill(color: Rgb, opacity: f32) -> Fill {
    Fill {
        paint: paint(color),
        opacity: NormalizedF32::new(opacity.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }
}

fn stroke(color: Rgb, width: f32) -> Stroke {
    Stroke {
        paint: paint(color),
        width: width.max(0.05),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

fn krect(rect: Rect) -> Option<KRect> {
    KRect::from_ltrb(
        rect.x0,
        rect.y0,
        rect.x1.max(rect.x0 + 0.01),
        rect.y1.max(rect.y0 + 0.01),
    )
}

fn rounded(rect: Rect, radius: f32) -> Option<krilla::geom::Path> {
    let r = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    let mut b = PathBuilder::new();
    if r <= 0.01 {
        b.push_rect(krect(rect)?);
        return b.finish();
    }
    let k = r * (1.0 - KAPPA);
    b.move_to(rect.x0 + r, rect.y0);
    b.line_to(rect.x1 - r, rect.y0);
    b.cubic_to(
        rect.x1 - k,
        rect.y0,
        rect.x1,
        rect.y0 + k,
        rect.x1,
        rect.y0 + r,
    );
    b.line_to(rect.x1, rect.y1 - r);
    b.cubic_to(
        rect.x1,
        rect.y1 - k,
        rect.x1 - k,
        rect.y1,
        rect.x1 - r,
        rect.y1,
    );
    b.line_to(rect.x0 + r, rect.y1);
    b.cubic_to(
        rect.x0 + k,
        rect.y1,
        rect.x0,
        rect.y1 - k,
        rect.x0,
        rect.y1 - r,
    );
    b.line_to(rect.x0, rect.y0 + r);
    b.cubic_to(
        rect.x0,
        rect.y0 + k,
        rect.x0 + k,
        rect.y0,
        rect.x0 + r,
        rect.y0,
    );
    b.close();
    b.finish()
}

fn circle(center: (f32, f32), r: f32) -> Option<krilla::geom::Path> {
    let (cx, cy) = center;
    let c = r * KAPPA;
    let mut b = PathBuilder::new();
    b.move_to(cx + r, cy);
    b.cubic_to(cx + r, cy + c, cx + c, cy + r, cx, cy + r);
    b.cubic_to(cx - c, cy + r, cx - r, cy + c, cx - r, cy);
    b.cubic_to(cx - r, cy - c, cx - c, cy - r, cx, cy - r);
    b.cubic_to(cx + c, cy - r, cx + r, cy - c, cx + r, cy);
    b.close();
    b.finish()
}

/// Pictures already turned into PDF images, by the address of their pixels.
struct Images {
    cache: HashMap<usize, Image>,
}

impl Images {
    fn get(&mut self, bitmap: &Bitmap) -> Option<Image> {
        let key = Arc::as_ptr(&bitmap.rgba) as usize;
        if let Some(image) = self.cache.get(&key) {
            return Some(image.clone());
        }
        let expected = (bitmap.width as usize)
            .checked_mul(bitmap.height as usize)?
            .checked_mul(4)?;
        if bitmap.width == 0 || bitmap.height == 0 || bitmap.rgba.len() != expected {
            return None;
        }
        // The picture file as it is when the layout kept it (full resolution, no re-encoding),
        // else the decoded pixels.
        let original = bitmap.original.as_ref().and_then(|bytes| {
            let data = krilla::Data::from(Arc::clone(bytes));
            if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
                Image::from_png(data, true).ok()
            } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                Image::from_jpeg(data, true).ok()
            } else {
                Image::from_webp(data, true).ok()
            }
        });
        let image = original.unwrap_or_else(|| {
            Image::from_rgba8(bitmap.rgba.as_ref().clone(), bitmap.width, bitmap.height)
        });
        self.cache.insert(key, image.clone());
        Some(image)
    }
}

fn draw_text(s: &mut Surface, faces: &FaceSet, run: &TextRun) {
    let Some(face) = faces.face(run.face) else {
        return;
    };
    if run.glyphs.is_empty() {
        return;
    }
    s.set_fill(Some(fill(run.color, 1.0)));
    s.set_stroke(run.synth_bold.then(|| stroke(run.color, run.size * 0.035)));
    if run.synth_italic {
        let shear = 0.2;
        s.push_transform(&Transform::from_row(
            1.0,
            0.0,
            -shear,
            1.0,
            shear * run.baseline,
            0.0,
        ));
    }
    let glyphs: Vec<KrillaGlyph> = run
        .glyphs
        .iter()
        .map(|g| {
            KrillaGlyph::new(
                GlyphId::new(g.id),
                g.advance,
                0.0,
                0.0,
                0.0,
                g.range.clone(),
                None,
            )
        })
        .collect();
    s.draw_glyphs(
        Point::from_xy(run.x, run.baseline),
        &glyphs,
        face.krilla.clone(),
        &run.text,
        run.size,
        false,
    );
    if run.synth_italic {
        s.pop();
    }
    s.set_stroke(None);
}

fn draw_line(s: &mut Surface, from: (f32, f32), to: (f32, f32), color: Rgb, width: f32) {
    let mut b = PathBuilder::new();
    b.move_to(from.0, from.1);
    b.line_to(to.0, to.1);
    if let Some(path) = b.finish() {
        s.set_fill(None);
        s.set_stroke(Some(Stroke {
            line_cap: LineCap::Butt,
            ..stroke(color, width)
        }));
        s.draw_path(&path);
    }
}

fn draw_item(s: &mut Surface, faces: &FaceSet, images: &mut Images, item: &Item) {
    match item {
        Item::Text(run) => draw_text(s, faces, run),
        Item::Fill { rect, color } => {
            if let Some(path) = krect(*rect).and_then(|r| {
                let mut b = PathBuilder::new();
                b.push_rect(r);
                b.finish()
            }) {
                s.set_fill(Some(fill(*color, 1.0)));
                s.set_stroke(None);
                s.draw_path(&path);
            }
        }
        Item::RoundFill {
            rect,
            color,
            radius,
        } => {
            if let Some(path) = rounded(*rect, *radius) {
                s.set_fill(Some(fill(*color, 1.0)));
                s.set_stroke(None);
                s.draw_path(&path);
            }
        }
        Item::Frame {
            rect,
            color,
            width,
            radius,
        } => {
            let h = width / 2.0;
            let inset = Rect::new(rect.x0 + h, rect.y0 + h, rect.x1 - h, rect.y1 - h);
            if let Some(path) = rounded(inset, *radius) {
                s.set_fill(None);
                s.set_stroke(Some(stroke(*color, *width)));
                s.draw_path(&path);
            }
        }
        Item::Line {
            from,
            to,
            color,
            width,
        } => draw_line(s, *from, *to, *color, *width),
        Item::Disc {
            center,
            radius,
            color,
        } => {
            if let Some(path) = circle(*center, *radius) {
                s.set_fill(Some(fill(*color, 1.0)));
                s.set_stroke(None);
                s.draw_path(&path);
            }
        }
        Item::Poly {
            points,
            closed,
            fill: fill_color,
            stroke: stroke_color,
        } => {
            let mut it = points.iter();
            let Some(first) = it.next() else {
                return;
            };
            let mut b = PathBuilder::new();
            b.move_to(first.0, first.1);
            for p in it {
                b.line_to(p.0, p.1);
            }
            if *closed {
                b.close();
            }
            if let Some(path) = b.finish() {
                s.set_fill(fill_color.map(|c| fill(c, 1.0)));
                s.set_stroke(stroke_color.map(|(c, w)| stroke(c, w)));
                s.draw_path(&path);
            }
        }
        Item::Image { rect, bitmap } => {
            let (Some(image), Some(size)) = (
                images.get(bitmap),
                Size::from_wh(rect.width().max(0.01), rect.height().max(0.01)),
            ) else {
                return;
            };
            s.push_transform(&Transform::from_translate(rect.x0, rect.y0));
            s.draw_image(image, size);
            s.pop();
        }
        Item::Link { .. } => {}
    }
}

fn draw_shape(s: &mut Surface, shape: &ShapeDraw) {
    for part in &shape.parts {
        let mut it = part.points.iter();
        let Some(first) = it.next() else {
            continue;
        };
        let mut b = PathBuilder::new();
        b.move_to(first.0, first.1);
        for p in it {
            b.line_to(p.0, p.1);
        }
        if part.closed {
            b.close();
        }
        if let Some(path) = b.finish() {
            s.set_fill(part.fill.map(|(c, o)| fill(c, o)));
            s.set_stroke(part.stroke.map(|(c, w, o)| {
                let mut line = stroke(c, w);
                line.opacity = NormalizedF32::new(o.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE);
                line
            }));
            s.draw_path(&path);
        }
    }
}

fn draw_ink(s: &mut Surface, images: &mut Images, shape: &InkShape) {
    let mut b = PathBuilder::new();
    for [a, c, d] in &shape.triangles {
        b.move_to(a.0, a.1);
        b.line_to(c.0, c.1);
        b.line_to(d.0, d.1);
        b.close();
    }
    let Some(path) = b.finish() else {
        return;
    };
    // A textured pen: its pixels, clipped to the stroke shape.
    if let Some(texture) = &shape.texture {
        if let (Some(image), Some(size)) = (
            images.get(&texture.bitmap),
            Size::from_wh(texture.rect.width(), texture.rect.height()),
        ) {
            s.push_clip_path(&path, &FillRule::NonZero);
            s.push_transform(&Transform::from_translate(texture.rect.x0, texture.rect.y0));
            s.draw_image(image, size);
            s.pop();
            s.pop();
            return;
        }
    }
    s.set_fill(Some(fill(shape.color, shape.opacity)));
    s.set_stroke(None);
    if shape.highlighter {
        s.push_blend_mode(BlendMode::Multiply);
        s.draw_path(&path);
        s.pop();
    } else {
        s.draw_path(&path);
    }
}

/// The rule lines or grid behind the content, in page units.
fn draw_paper(s: &mut Surface, style: &PageStyle, x0: f32, x1: f32, top: f32, bottom: f32) {
    let rules = style.rule_lines;
    let color = style
        .rule_color
        .map_or(palette::RULE, |c| [c[0], c[1], c[2]]);
    let spacing = rules.spacing();
    match rules.kind() {
        RuleKind::None => {}
        RuleKind::Lines | RuleKind::Grid => {
            for y in line_positions(spacing, top, bottom) {
                draw_line(s, (x0, y), (x1, y), color, 0.75);
            }
            if rules.kind() == RuleKind::Grid {
                for x in line_positions(spacing, x0, x1) {
                    draw_line(s, (x, top), (x, bottom), color, 0.75);
                }
            }
        }
        RuleKind::Dots => {
            for y in line_positions(spacing, top, bottom) {
                for x in line_positions(spacing, x0, x1) {
                    if let Some(path) = circle((x, y), 0.9) {
                        s.set_fill(Some(fill(color, 1.0)));
                        s.set_stroke(None);
                        s.draw_path(&path);
                    }
                }
            }
        }
    }
    if let Some(margin) = rules.margin() {
        draw_line(
            s,
            (margin, top),
            (margin, bottom),
            palette::MARGIN_LINE,
            0.75,
        );
    }
}

/// "Page n of m" centered under the content.
fn draw_footer(
    s: &mut Surface,
    faces: &mut FaceSet,
    geometry: &Geometry,
    number: usize,
    total: usize,
) {
    let text = format!("Page {number} of {total}");
    let size = 9.0;
    let style = Style {
        bold: false,
        italic: false,
        mono: false,
    };
    let mut glyphs = Vec::new();
    let mut run_face = None;
    let mut width = 0.0;
    let mut pos = 0;
    for ch in text.chars() {
        let g = faces.glyph(ch, style);
        run_face.get_or_insert(g.face);
        width += g.advance * size;
        let end = pos + ch.len_utf8();
        glyphs.push(super::display::PlacedGlyph {
            id: g.id,
            advance: g.advance,
            range: pos..end,
        });
        pos = end;
    }
    let Some(face) = run_face else {
        return;
    };
    let run = TextRun {
        x: (geometry.width_pt - width) / 2.0,
        baseline: geometry.height_pt - MARGIN_PT + FOOTER_PT * 0.1,
        size,
        face,
        color: palette::MUTED,
        synth_bold: false,
        synth_italic: false,
        text,
        glyphs,
        top: 0.0,
        bottom: 0.0,
    };
    draw_text(s, faces, &run);
}

/// Whether something with box `r` appears in the tile `top..bottom`. Text (and links, which
/// sit in text) belongs to the tile that holds the middle of its line, so a line is never
/// written twice; everything else appears in every tile it overlaps and is clipped.
pub(super) fn shows_in(r: Rect, by_middle: bool, top: f32, bottom: f32) -> bool {
    if by_middle {
        let middle = (r.y0 + r.y1) / 2.0;
        middle >= top && middle < bottom
    } else {
        r.y1 > top && r.y0 < bottom
    }
}

/// A finished document.
pub struct Written {
    pub bytes: Vec<u8>,
    pub pages: usize,
    pub files_embedded: usize,
    pub files_left_out: usize,
}

/// The media type of a file from its extension, for the embedded file.
pub(super) fn mime_for(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// A file name safe to show in a viewer's attachment list: no path, no control characters.
fn attachment_name(name: &str, link: &str) -> String {
    let pick = |text: &str| -> String {
        text.rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect::<String>()
            .trim()
            .to_owned()
    };
    let mut clean = pick(name);
    if clean.is_empty() {
        clean = pick(&notecraft_storage::attachments::decode_link_path(link));
    }
    if clean.is_empty() {
        "attachment".to_owned()
    } else {
        clean
    }
}

/// Put the file attachments of the planned pages into the PDF's embedded files (the document's
/// name tree, which viewers list as the attachments), each distinct file once. Returns how many
/// were embedded and how many were left out (missing, over the per-file cap, or past the total).
fn embed_files(
    doc: &mut Document,
    planned: &[Planned],
    pictures: &dyn PictureSource,
) -> (usize, usize) {
    let mut seen: std::collections::HashSet<(&str, &str)> = std::collections::HashSet::new();
    let mut names: std::collections::HashSet<String> = std::collections::HashSet::new();
    let (mut embedded, mut left_out, mut total) = (0usize, 0usize, 0usize);
    for plan in planned {
        for file in &plan.laid.files {
            if !seen.insert((plan.id.as_str(), file.link.as_str())) {
                continue;
            }
            let Ok(bytes) = pictures.file(&plan.id, &file.link) else {
                left_out += 1;
                continue;
            };
            if bytes.len() > MAX_ATTACHMENT_BYTES || total + bytes.len() > MAX_ATTACHMENTS_TOTAL {
                left_out += 1;
                continue;
            }
            // Names in the list must be unique: "a.txt", "a (2).txt", ...
            let base = attachment_name(&file.name, &file.link);
            let mut name = base.clone();
            let mut n = 1;
            while !names.insert(name.clone()) {
                n += 1;
                name = match base.rsplit_once('.') {
                    Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
                    _ => format!("{base} ({n})"),
                };
            }
            let size = bytes.len();
            let done = doc.embed_file(EmbeddedFile {
                path: name.clone(),
                mime_type: MimeType::new(mime_for(&name)),
                description: Some(name),
                association_kind: AssociationKind::Supplement,
                data: krilla::Data::from(bytes),
                modification_date: None,
                compress: None,
                location: None,
            });
            if done.is_some() {
                total += size;
                embedded += 1;
            } else {
                left_out += 1;
            }
        }
    }
    (embedded, left_out)
}

/// Write every planned page into one PDF.
pub fn write_document(
    planned: &[Planned],
    faces: &mut FaceSet,
    options: &PdfOptions,
    title: &str,
    pictures: &dyn PictureSource,
) -> Result<Written, PdfError> {
    let total: usize = planned.iter().map(|p| p.tiles.len()).sum();
    let first_of: HashMap<&str, usize> = planned.iter().map(|p| (p.id.as_str(), p.first)).collect();
    let mut doc = Document::new();
    let mut metadata = Metadata::new()
        .creator("NoteCraft".to_owned())
        .producer("NoteCraft".to_owned());
    if !title.trim().is_empty() {
        metadata = metadata.title(title.trim().to_owned());
    }
    doc.set_metadata(metadata);
    let mut images = Images {
        cache: HashMap::new(),
    };
    let (files_embedded, files_left_out) = embed_files(&mut doc, planned, pictures);
    let mut number = 0usize;
    for plan in planned {
        let g = plan.geometry;
        let slots = plan.laid.slots();
        for &(top, bottom) in &plan.tiles {
            number += 1;
            let settings = PageSettings::from_wh(g.width_pt, g.height_pt)
                .ok_or_else(|| PdfError::Write("the paper size is not valid".to_owned()))?;
            let mut page = doc.start_page_with(settings);
            let tx = MARGIN_PT - g.origin_x * g.k;
            let ty = MARGIN_PT - top * g.k;
            let band = |y: f32| (y - top) * g.k + MARGIN_PT;
            let to_pt_x = |x: f32| (x - g.origin_x) * g.k + MARGIN_PT;
            {
                let mut s = page.surface();
                if options.page_color {
                    if let Some(c) = plan.style.color {
                        if let Some(r) = KRect::from_ltrb(0.0, 0.0, g.width_pt, g.height_pt) {
                            let mut b = PathBuilder::new();
                            b.push_rect(r);
                            if let Some(path) = b.finish() {
                                s.set_fill(Some(fill([c[0], c[1], c[2]], f32::from(c[3]) / 255.0)));
                                s.set_stroke(None);
                                s.draw_path(&path);
                            }
                        }
                    }
                }
                s.push_transform(&Transform::from_row(g.k, 0.0, 0.0, g.k, tx, ty));
                // Clip to this tile's band, wide enough for anything to the sides.
                let wide = 1.0e6;
                let mut clip = PathBuilder::new();
                if let Some(r) = KRect::from_ltrb(g.origin_x - wide, top, g.origin_x + wide, bottom)
                {
                    clip.push_rect(r);
                }
                let clip_path = clip.finish();
                if let Some(path) = &clip_path {
                    s.push_clip_path(path, &FillRule::NonZero);
                }
                if options.paper_lines {
                    let x1 = g.origin_x + (g.width_pt - 2.0 * MARGIN_PT) / g.k;
                    draw_paper(
                        &mut s,
                        &plan.style,
                        g.origin_x - MARGIN_PT / g.k,
                        x1 + MARGIN_PT / g.k,
                        top,
                        bottom,
                    );
                }
                for slot in &slots {
                    match slot {
                        Slot::Items(range) => {
                            for item in plan.laid.items.get(range.clone()).unwrap_or_default() {
                                if shows_in(
                                    item.bounds(),
                                    matches!(item, Item::Text(_)),
                                    top,
                                    bottom,
                                ) {
                                    draw_item(&mut s, faces, &mut images, item);
                                }
                            }
                        }
                        Slot::Shape(i) => {
                            if let Some(shape) = plan.laid.shapes.get(*i) {
                                if shows_in(shape.bounds, false, top, bottom) {
                                    draw_shape(&mut s, shape);
                                }
                            }
                        }
                        Slot::Ink(i) => {
                            if let Some(shape) = plan.laid.ink.get(*i) {
                                if shows_in(shape.bounds, false, top, bottom) {
                                    draw_ink(&mut s, &mut images, shape);
                                }
                            }
                        }
                    }
                }
                if clip_path.is_some() {
                    s.pop();
                }
                s.pop();
                if options.footer {
                    draw_footer(&mut s, faces, &g, number, total);
                }
                s.finish();
            }
            for item in &plan.laid.items {
                let Item::Link { rect, target } = item else {
                    continue;
                };
                if !shows_in(*rect, true, top, bottom) {
                    continue;
                }
                let (y0, y1) = (rect.y0.max(top), rect.y1.min(bottom));
                let Some(area) = KRect::from_ltrb(
                    to_pt_x(rect.x0),
                    band(y0),
                    to_pt_x(rect.x1),
                    band(y1).max(band(y0) + 0.5),
                ) else {
                    continue;
                };
                let target = match target {
                    LinkTarget::Uri(uri) => {
                        Target::Action(Action::Link(LinkAction::new(uri.clone())))
                    }
                    LinkTarget::Page(id) => {
                        let Some(index) = first_of.get(id.as_str()).copied().filter(|i| *i < total)
                        else {
                            continue;
                        };
                        Target::Destination(
                            XyzDestination::new(index, Point::from_xy(0.0, 0.0)).into(),
                        )
                    }
                };
                page.add_annotation(Annotation::new_link(
                    LinkAnnotation::new(area, target),
                    Some("Link".to_owned()),
                ));
            }
            page.finish();
        }
    }
    let bytes = doc
        .finish()
        .map_err(|err| PdfError::Write(format!("{err:?}")))?;
    Ok(Written {
        bytes,
        pages: total,
        files_embedded,
        files_left_out,
    })
}
