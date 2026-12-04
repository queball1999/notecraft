#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The export follows the page's paint order (docs/markdown.md section 3.4, the `z` list): ink
//! under a note, a shape over a placed picture, and the default order when there is no list.

use lopdf::Document;
use notecraft_core::{InkColor, InkPoint, InkTexture, InkTool, Shape, ShapeKind, Stroke, Vec2};
use notecraft_markdown::TagSet;
use notecraft_model::Container;

use super::display::Slot;
use super::*;

const TEXT: &str = "<!-- notecraft:container id=c1 -->\nHello there.\n";

fn page(z: &[&str]) -> PdfPage {
    let boxed = Shape::from_corners(
        "sh1",
        ShapeKind::Rectangle,
        Vec2::new(100.0, 200.0),
        Vec2::new(300.0, 300.0),
        InkColor([0, 0, 255, 255]),
        4.0,
    );
    let mut boxed = boxed;
    boxed.fill = Some(InkColor([0, 0, 255, 255]));
    PdfPage {
        id: "nb/a.notecraft".to_owned(),
        path: "a.notecraft".to_owned(),
        title: "Order".to_owned(),
        text: TEXT.to_owned(),
        containers: vec![Container::at("c1", Vec2::new(60.0, 150.0), 300.0)],
        shapes: vec![boxed],
        strokes: vec![Stroke {
            id: "s1".into(),
            tool: InkTool::Pen,
            color: InkColor([255, 0, 255, 255]),
            width: 3.0,
            texture: InkTexture::Plain,
            points: vec![
                InkPoint::new(50.0, 250.0, 0.5),
                InkPoint::new(200.0, 260.0, 1.0),
            ],
        }],
        z: z.iter().map(|s| (*s).to_owned()).collect(),
        ..PdfPage::default()
    }
}

fn content(page: &PdfPage) -> String {
    let fonts = PdfFonts::builtin();
    let tags = TagSet::default();
    let options = PdfOptions::default();
    let pages = [page.clone()];
    let input = PdfInput {
        pages: &pages,
        tags: &tags,
        links: None,
        pictures: &NoPictures,
        fonts: &fonts,
        options: &options,
        title: "Test",
    };
    let out = export_pdf(&input).expect("export");
    let doc = Document::load_mem(&out.bytes).expect("a valid pdf");
    let id = *doc.get_pages().get(&1).expect("page");
    String::from_utf8_lossy(&doc.get_page_content(id)).into_owned()
}

fn laid(page: &PdfPage) -> display::Laid {
    let mut faces = fonts::FaceSet::new(&PdfFonts::builtin()).expect("faces");
    let tags = TagSet::default();
    let options = PdfOptions::default();
    let export_pages = std::collections::HashSet::new();
    let env = layout::Env {
        tags: &tags,
        links: None,
        pictures: &NoPictures,
        export_pages: &export_pages,
        options: &options,
        original_budget: std::cell::Cell::new(0),
        full_quality: false,
    };
    layout::lay_page(&env, &mut faces, page)
}

#[test]
fn the_default_order_draws_the_shape_then_the_ink() {
    let content = content(&page(&[]));
    let blue = content.find("0 0 1 rg").expect("blue fill");
    let magenta = content.find("1 0 1 rg").expect("ink");
    assert!(blue < magenta, "{content}");
}

#[test]
fn a_z_list_puts_the_ink_under_the_shape() {
    let content = content(&page(&["s1", "sh1", "c1"]));
    let blue = content.find("0 0 1 rg").expect("blue fill");
    let magenta = content.find("1 0 1 rg").expect("ink");
    assert!(magenta < blue, "{content}");
}

#[test]
fn slots_follow_the_layers_and_the_text_that_flows_comes_first() {
    // The default order is every item, the shape, then the ink.
    let default = laid(&page(&[])).slots();
    assert_eq!(default.len(), 3);
    assert!(matches!(default[0], Slot::Items(_)));
    assert_eq!(default[1], Slot::Shape(0));
    assert_eq!(default[2], Slot::Ink(0));
    // Ink first, then the container's text, then the shape. The title (it flows) is drawn
    // before any of them.
    let laid = laid(&page(&["s1", "c1", "sh1"]));
    let slots = laid.slots();
    assert!(matches!(slots[0], Slot::Items(_)), "{slots:?}");
    let ink = slots.iter().position(|s| *s == Slot::Ink(0)).unwrap();
    let shape = slots.iter().position(|s| *s == Slot::Shape(0)).unwrap();
    let text: Vec<usize> = slots
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s, Slot::Items(_)))
        .map(|(i, _)| i)
        .collect();
    assert!(text.len() >= 2, "{slots:?}");
    assert!(text[0] < ink, "the title is drawn first");
    assert!(ink < text[1] && text[1] < shape, "{slots:?}");
    // Every item is drawn once.
    let drawn: usize = slots
        .iter()
        .map(|s| match s {
            Slot::Items(r) => r.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(drawn, laid.items.len());
}

#[test]
fn a_hostile_list_changes_nothing_it_cannot_name() {
    let got = laid(&page(&["nope", "", "s1", "s1", "s1"])).slots();
    // s1 first, then everything else on top in default order; nothing is lost.
    let shapes = got.iter().filter(|s| matches!(s, Slot::Shape(_))).count();
    let ink = got.iter().filter(|s| matches!(s, Slot::Ink(_))).count();
    assert_eq!((shapes, ink), (1, 1));
}

struct NoAssets;

impl html::HtmlAssets for NoAssets {
    fn asset(&self, _page_id: &str, _link: &str) -> Result<html::HtmlAsset, String> {
        Err("none".to_owned())
    }
}

fn html_of(page: &PdfPage) -> String {
    let tags = TagSet::default();
    let options = html::HtmlOptions::default();
    let pages = [page.clone()];
    html::export_html(&html::HtmlInput {
        pages: &pages,
        tags: &tags,
        links: None,
        assets: &NoAssets,
        options: &options,
        title: "Test",
    })
    .expect("export")
    .html
}

#[test]
fn html_gives_each_placed_object_and_run_a_z_index_only_with_a_list() {
    let plain = html_of(&page(&[]));
    assert!(!plain.contains("z-index:"), "{plain}");
    // Ink under the container, the shape over it: the order the ranks give is the paint order.
    let html = html_of(&page(&["s1", "c1", "sh1"]));
    assert_eq!(html.matches("<svg class=\"ink\"").count(), 2, "{html}");
    assert!(html.contains("viewBox=\"0 0 "), "{html}");
    assert!(html.contains("style=\"z-index:1\" aria-label"), "{html}");
    assert!(html.contains("style=\"z-index:3\" aria-label"), "{html}");
    assert!(
        html.contains("data-id=\"c1\" style=\"left:60px;top:150px;width:300px;z-index:2\""),
        "{html}"
    );
}
