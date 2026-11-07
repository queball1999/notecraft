//! Note tags in the PDF (PR 2.5 shows them on the canvas): the `#name` text of a known tag is
//! taken out of the paragraph and drawn as an icon at its start; highlight-style tags and tags
//! with colors paint the text instead.
//!
//! `apply` follows the canvas's own rule (the egui front end keeps its copy in
//! `canvas/tag_view.rs`); both read the same `notecraft_markdown` tag model. The icons here are
//! small flat shapes in the tag's color, simpler than the drawings on the canvas.

use std::borrow::Cow;
use std::f32::consts::TAU;

use notecraft_markdown::tags::{strip_tags, TaggedItem};
use notecraft_markdown::{Run, Span, TagIcon, TagSet, TagStyle};

use super::display::{palette, rgb, Item, Rect, Rgb};

/// The tags of the page being laid out.
#[derive(Clone, Copy, Debug)]
pub struct TagInput<'a> {
    pub set: &'a TagSet,
    pub items: &'a [TaggedItem],
}

/// An icon to draw at the start of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub icon: TagIcon,
    /// 0xRRGGBB.
    pub color: u32,
}

/// The runs of the paragraph or heading at `holder` as they are shown, and its icons. With no
/// tags in it the runs come back as they are.
pub fn apply<'r>(
    input: Option<TagInput<'_>>,
    holder: Span,
    runs: &'r [Run],
) -> (Cow<'r, [Run]>, Vec<Mark>) {
    let Some(input) = input else {
        return (Cow::Borrowed(runs), Vec::new());
    };
    let Some(item) = input
        .items
        .iter()
        .find(|item| item.holder == holder && !item.tags.is_empty())
    else {
        return (Cow::Borrowed(runs), Vec::new());
    };
    let known = |name: &str| input.set.get(name).is_some();
    let Some((mut shown, removed)) = strip_tags(runs, &item.tags, &known) else {
        return (Cow::Borrowed(runs), Vec::new());
    };
    let mut marks: Vec<Mark> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    let (mut highlight, mut font) = (None, None);
    for name in &removed {
        if seen.contains(&name.as_str()) {
            continue;
        }
        seen.push(name);
        let Some(def) = input.set.get(name) else {
            continue;
        };
        if def.style != TagStyle::Highlight {
            marks.push(Mark {
                icon: def.icon,
                color: def.icon_color,
            });
        }
        highlight = highlight.or(def.highlight);
        font = font.or(def.font_color);
    }
    if shown.iter().all(|run| run.text.is_empty()) {
        // A tag alone on its line: keep a space so the line has a height.
        shown = vec![Run::plain(" ")];
    }
    for run in &mut shown {
        if run.image {
            continue;
        }
        if run.highlight.is_none() {
            run.highlight = highlight;
        }
        if run.color.is_none() && run.link.is_none() {
            run.color = font;
        }
    }
    (Cow::Owned(shown), marks)
}

/// Draw `icon` filling `rect` in `color` (0xRRGGBB).
pub fn icon_items(rect: Rect, icon: TagIcon, color: u32, out: &mut Vec<Item>) {
    let c = rgb(color);
    let (w, h) = (rect.width(), rect.height());
    let at = |x: f32, y: f32| (rect.x0 + x * w, rect.y0 + y * h);
    let stroke_w = (w * 0.1).max(0.8);
    let white: Rgb = palette::PAPER;
    match icon {
        TagIcon::Checkbox => {
            out.push(Item::Frame {
                rect: Rect::new(
                    rect.x0 + w * 0.1,
                    rect.y0 + h * 0.1,
                    rect.x1 - w * 0.1,
                    rect.y1 - h * 0.1,
                ),
                color: c,
                width: stroke_w,
                radius: w * 0.1,
            });
            out.push(Item::Poly {
                points: vec![at(0.3, 0.52), at(0.45, 0.68), at(0.72, 0.3)],
                closed: false,
                fill: None,
                stroke: Some((c, stroke_w)),
            });
        }
        TagIcon::Star => {
            let mut points = Vec::new();
            for i in 0..10 {
                let r = if i % 2 == 0 { 0.5 } else { 0.21 };
                let a = -TAU / 4.0 + TAU * (i as f32) / 10.0;
                points.push(at(0.5 + r * a.cos(), 0.54 + r * a.sin()));
            }
            out.push(Item::Poly {
                points,
                closed: true,
                fill: Some(c),
                stroke: None,
            });
        }
        TagIcon::Heart => {
            let mut points = Vec::new();
            for i in 0..32 {
                let t = TAU * (i as f32) / 32.0;
                let x = 16.0 * t.sin().powi(3);
                let y = 13.0 * t.cos()
                    - 5.0 * (2.0 * t).cos()
                    - 2.0 * (3.0 * t).cos()
                    - (4.0 * t).cos();
                points.push(at(0.5 + x / 36.0, 0.46 - y / 36.0));
            }
            out.push(Item::Poly {
                points,
                closed: true,
                fill: Some(c),
                stroke: None,
            });
        }
        TagIcon::Alert => {
            out.push(Item::Poly {
                points: vec![at(0.5, 0.08), at(0.94, 0.9), at(0.06, 0.9)],
                closed: true,
                fill: Some(c),
                stroke: None,
            });
            out.push(Item::Line {
                from: at(0.5, 0.36),
                to: at(0.5, 0.64),
                color: white,
                width: stroke_w,
            });
            let d = at(0.5, 0.78);
            out.push(Item::Disc {
                center: d,
                radius: stroke_w * 0.6,
                color: white,
            });
        }
        TagIcon::Flag => {
            out.push(Item::Line {
                from: at(0.22, 0.08),
                to: at(0.22, 0.94),
                color: c,
                width: stroke_w,
            });
            out.push(Item::Poly {
                points: vec![
                    at(0.22, 0.12),
                    at(0.86, 0.12),
                    at(0.68, 0.36),
                    at(0.86, 0.6),
                    at(0.22, 0.6),
                ],
                closed: true,
                fill: Some(c),
                stroke: None,
            });
        }
        TagIcon::Pin => {
            out.push(Item::Disc {
                center: at(0.5, 0.36),
                radius: w * 0.3,
                color: c,
            });
            out.push(Item::Poly {
                points: vec![at(0.26, 0.5), at(0.74, 0.5), at(0.5, 0.94)],
                closed: true,
                fill: Some(c),
                stroke: None,
            });
            out.push(Item::Disc {
                center: at(0.5, 0.36),
                radius: w * 0.11,
                color: white,
            });
        }
        TagIcon::Question => {
            out.push(Item::Disc {
                center: at(0.5, 0.5),
                radius: w * 0.46,
                color: c,
            });
            out.push(Item::Poly {
                points: vec![
                    at(0.36, 0.38),
                    at(0.42, 0.26),
                    at(0.58, 0.26),
                    at(0.64, 0.38),
                    at(0.5, 0.52),
                    at(0.5, 0.62),
                ],
                closed: false,
                fill: None,
                stroke: Some((white, stroke_w)),
            });
            out.push(Item::Disc {
                center: at(0.5, 0.76),
                radius: stroke_w * 0.6,
                color: white,
            });
        }
        TagIcon::Mail => {
            let frame = Rect::new(
                rect.x0 + w * 0.06,
                rect.y0 + h * 0.2,
                rect.x1 - w * 0.06,
                rect.y1 - h * 0.2,
            );
            out.push(Item::RoundFill {
                rect: frame,
                color: c,
                radius: w * 0.08,
            });
            out.push(Item::Poly {
                points: vec![at(0.1, 0.26), at(0.5, 0.58), at(0.9, 0.26)],
                closed: false,
                fill: None,
                stroke: Some((white, stroke_w * 0.8)),
            });
        }
        TagIcon::Calendar => {
            out.push(Item::RoundFill {
                rect: Rect::new(
                    rect.x0 + w * 0.08,
                    rect.y0 + h * 0.16,
                    rect.x1 - w * 0.08,
                    rect.y1 - h * 0.06,
                ),
                color: c,
                radius: w * 0.08,
            });
            out.push(Item::Fill {
                rect: Rect::new(
                    rect.x0 + w * 0.16,
                    rect.y0 + h * 0.44,
                    rect.x1 - w * 0.16,
                    rect.y1 - h * 0.14,
                ),
                color: white,
            });
        }
        TagIcon::Dot => out.push(Item::Disc {
            center: at(0.5, 0.5),
            radius: w * 0.26,
            color: c,
        }),
        // The rest are a rounded badge in the tag color with a small white mark, so a tag
        // still shows its color and that it is a tag.
        _ => {
            out.push(Item::RoundFill {
                rect: Rect::new(
                    rect.x0 + w * 0.06,
                    rect.y0 + h * 0.06,
                    rect.x1 - w * 0.06,
                    rect.y1 - h * 0.06,
                ),
                color: c,
                radius: w * 0.22,
            });
            out.push(Item::Disc {
                center: at(0.5, 0.5),
                radius: w * 0.14,
                color: white,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use notecraft_markdown::tags::tagged_items;

    use super::*;

    #[test]
    fn known_tags_become_icons_and_leave_the_text() {
        let set = TagSet::default();
        let text = "#important #question Call Ada\n";
        let doc = notecraft_markdown::parse(text);
        let items = tagged_items(text, &doc);
        let notecraft_markdown::BlockKind::Paragraph { runs } = &doc.blocks[0].kind else {
            return;
        };
        let input = TagInput {
            set: &set,
            items: &items,
        };
        let (shown, marks) = apply(Some(input), doc.blocks[0].span, runs);
        let text: Vec<&str> = shown.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(text, ["Call Ada"]);
        let icons: Vec<TagIcon> = marks.iter().map(|m| m.icon).collect();
        assert_eq!(icons, [TagIcon::Star, TagIcon::Question]);
    }

    #[test]
    fn every_icon_draws_something() {
        for icon in TagIcon::ALL {
            let mut out = Vec::new();
            icon_items(Rect::new(0.0, 0.0, 16.0, 16.0), icon, 0x3366CC, &mut out);
            assert!(!out.is_empty(), "{icon:?}");
        }
    }
}
