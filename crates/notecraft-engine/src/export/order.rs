//! The paint order of a page for export (docs/markdown.md section 3.4, the `z` list): the same
//! order the canvas paints, so a PDF or an HTML file shows ink under a note, a shape over a
//! picture, and so on, as the page does.
//!
//! [`layers`] turns the page's stored `z` and its objects into back-to-front layers. A page
//! with no `z`, or one whose order is the default (text and pictures, then shapes, then ink),
//! gives `None`, and every consumer draws exactly as it did before `z` existed. Objects the
//! text flows (a container or picture with no place of its own) are not in any layer: they are
//! the page text and are drawn first.

use notecraft_canvas::zorder::{is_default, ZKind};

use super::model::PdfPage;
use crate::zorder;

/// Most separate layers drawn in order; the rest are merged by kind (layout, shapes, ink) so a
/// hostile `z` cannot make a page cost more than this many passes.
pub const MAX_LAYERS: usize = 256;

/// One run of objects of the same kind in the paint order.
#[derive(Clone, Debug, PartialEq)]
pub enum Layer {
    /// Containers and placed pictures and files, by the id the `z` list uses, back to front.
    Layout(Vec<String>),
    /// Shapes, as indexes into `PdfPage::shapes`, back to front.
    Shapes(Vec<usize>),
    /// Strokes, as indexes into `PdfPage::strokes`, back to front.
    Ink(Vec<usize>),
}

/// The layers of `page` back to front, or `None` when the order is the default.
pub fn layers(page: &PdfPage) -> Option<Vec<Layer>> {
    if page.z.is_empty() {
        return None;
    }
    let items = zorder::items(&page.containers, &page.objects, &page.shapes, &page.strokes);
    let order = zorder::order(&page.z, &items);
    if is_default(&order) {
        return None;
    }
    let first = |kind: ZKind| items.iter().position(|item| item.kind == kind).unwrap_or(0);
    let (first_shape, first_stroke) = (first(ZKind::Shape), first(ZKind::Stroke));
    let mut out: Vec<Layer> = Vec::new();
    let mut tail: (Vec<String>, Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new(), Vec::new());
    for index in order {
        let Some(item) = items.get(index) else {
            continue;
        };
        if out.len() >= MAX_LAYERS {
            match item.kind {
                ZKind::Layout => tail.0.push(item.id.clone()),
                ZKind::Shape => tail.1.push(index - first_shape),
                ZKind::Stroke => tail.2.push(index - first_stroke),
            }
            continue;
        }
        match (item.kind, out.last_mut()) {
            (ZKind::Layout, Some(Layer::Layout(ids))) => ids.push(item.id.clone()),
            (ZKind::Shape, Some(Layer::Shapes(list))) => list.push(index - first_shape),
            (ZKind::Stroke, Some(Layer::Ink(list))) => list.push(index - first_stroke),
            (ZKind::Layout, _) => out.push(Layer::Layout(vec![item.id.clone()])),
            (ZKind::Shape, _) => out.push(Layer::Shapes(vec![index - first_shape])),
            (ZKind::Stroke, _) => out.push(Layer::Ink(vec![index - first_stroke])),
        }
    }
    let (layout, shapes, ink) = tail;
    if !layout.is_empty() {
        out.push(Layer::Layout(layout));
    }
    if !shapes.is_empty() {
        out.push(Layer::Shapes(shapes));
    }
    if !ink.is_empty() {
        out.push(Layer::Ink(ink));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use notecraft_core::{Shape, ShapeKind, Stroke, Vec2};
    use notecraft_model::Container;

    use super::*;

    fn page(z: &[&str]) -> PdfPage {
        let shape = Shape::from_corners(
            "sh1",
            ShapeKind::Rectangle,
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 10.0),
            notecraft_core::InkColor([0, 0, 0, 255]),
            1.0,
        );
        let stroke = Stroke {
            id: "s1".to_owned(),
            tool: notecraft_core::InkTool::Pen,
            color: notecraft_core::InkColor([0, 0, 0, 255]),
            width: 2.0,
            texture: notecraft_core::InkTexture::Plain,
            points: vec![notecraft_core::InkPoint::new(1.0, 1.0, 1.0)],
        };
        PdfPage {
            containers: vec![Container::at("c1", Vec2::new(5.0, 5.0), 300.0)],
            shapes: vec![shape],
            strokes: vec![stroke],
            z: z.iter().map(|s| (*s).to_owned()).collect(),
            ..PdfPage::default()
        }
    }

    #[test]
    fn no_list_or_the_default_order_gives_no_layers() {
        assert_eq!(layers(&page(&[])), None);
        assert_eq!(layers(&page(&["c1", "sh1", "s1"])), None);
    }

    #[test]
    fn a_list_gives_runs_of_one_kind_back_to_front() {
        let got = layers(&page(&["s1", "c1", "sh1"])).unwrap();
        assert_eq!(
            got,
            [
                Layer::Ink(vec![0]),
                Layer::Layout(vec!["c1".to_owned()]),
                Layer::Shapes(vec![0]),
            ]
        );
    }
}
