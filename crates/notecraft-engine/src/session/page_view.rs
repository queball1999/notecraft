//! A page read from file text alone, for showing it read-only without opening it: an earlier
//! version in the Page Versions pane (ST-10) and a template in the Templates pane (ST-11).
//!
//! The view holds what the canvas needs to draw the page as it was: the visible text, the page
//! style, the container places, the placed pictures and files, the ink, and the shapes. It is
//! built from the whole file text with the same lenient, bounded readers the session uses to
//! open a page, so a hostile or damaged file gives a plain page, never a panic. Nothing here
//! can be edited or saved.

use std::collections::BTreeMap;
use std::sync::Arc;

use notecraft_canvas::ink::InkLayer;
use notecraft_canvas::shape::ShapeLayer;
use notecraft_core::Vec2;
use notecraft_model::{Container, ObjectKind, PlacedObject};
use notecraft_storage::{find_canvas_block, read_canvas};

use super::page_style::style_from_text;
use crate::view::PageStyle;

/// A page as its file text describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageView {
    /// The page text, without the canvas block (which holds positions and ink, never text).
    pub text: String,
    pub style: PageStyle,
    /// The containers that have a place of their own, by id.
    pub containers: BTreeMap<String, Container>,
    /// Pictures and files with a place of their own.
    pub objects: Vec<PlacedObject>,
    /// The strokes, back to front; `None` when the page has none.
    pub ink: Option<Arc<InkLayer>>,
    /// The shapes, back to front; `None` when the page has none.
    pub shapes: Option<Arc<ShapeLayer>>,
    /// The `z` list as stored: ids in paint order across kinds (empty for the default order).
    pub z: Vec<String>,
    /// The canvas block could not be read cleanly (a plain line for the user).
    pub problem: Option<String>,
}

impl PageView {
    /// Read the whole file text of a page (frontmatter, text, and canvas block).
    pub fn from_text(text: &str) -> Self {
        let read = read_canvas(text);
        let visible = match find_canvas_block(text) {
            Some(block) => text.get(..block.block.start).unwrap_or(text),
            None => text,
        };
        let containers = read
            .containers
            .iter()
            .map(|c| {
                let width = c.w.unwrap_or(notecraft_model::container::DEFAULT_WIDTH);
                let at = Vec2::new(c.x, c.y);
                (c.id.clone(), Container::at(&c.id, at, width))
            })
            .collect();
        let objects = read
            .objects
            .iter()
            .map(|o| {
                PlacedObject {
                    id: o.id.clone(),
                    kind: if o.file {
                        ObjectKind::File
                    } else {
                        ObjectKind::Picture
                    },
                    src: o.src.clone(),
                    nth: o.nth,
                    pos: Vec2::new(o.x, o.y),
                }
                .clamped()
            })
            .collect();
        let ink =
            (!read.strokes.is_empty()).then(|| Arc::new(InkLayer::from_strokes(read.strokes)));
        let shapes = Some(ShapeLayer::from_shapes(read.shapes))
            .filter(|layer| !layer.is_empty())
            .map(Arc::new);
        Self {
            text: visible.to_owned(),
            style: style_from_text(text),
            containers,
            objects,
            ink,
            shapes,
            z: read.z,
            problem: read.problem.map(|p| p.message()),
        }
    }

    /// The objects that have a place in the paint order, back to front, as the canvas and the
    /// exports order them (docs/markdown.md section 3.4).
    pub fn paint_order(&self) -> Vec<crate::selection::ObjectRef> {
        let containers: Vec<Container> = self.containers.values().cloned().collect();
        let strokes = self.ink.as_deref().map_or(&[][..], |l| l.strokes());
        let shapes = self.shapes.as_deref().map_or(&[][..], |l| l.shapes());
        let items = crate::zorder::items(&containers, &self.objects, shapes, strokes);
        crate::zorder::order(&self.z, &items)
            .into_iter()
            .filter_map(|i| items.get(i).map(|item| item.object.clone()))
            .collect()
    }

    /// The geometry of container `id`: its own place, or the flow layout at the default width.
    pub fn container(&self, id: &str) -> Container {
        self.containers
            .get(id)
            .cloned()
            .unwrap_or_else(|| Container::flow(id))
    }

    /// True when the page holds more than text and a style: ink, shapes, placed objects, or
    /// positioned containers.
    pub fn has_canvas_content(&self) -> bool {
        self.ink.is_some()
            || self.shapes.is_some()
            || !self.objects.is_empty()
            || !self.containers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_page_has_text_and_a_style_only() {
        let view = PageView::from_text("---\nnotecraft:\n  paper: grid\n---\nHello\n");
        assert!(view.text.contains("Hello"));
        assert_eq!(
            view.style.rule_lines,
            notecraft_canvas::RuleLines::GridMedium
        );
        assert!(!view.has_canvas_content());
        assert_eq!(view.container("c1"), Container::flow("c1"));
    }

    #[test]
    fn the_z_list_orders_the_paint_order() {
        use crate::selection::ObjectRef;
        let block = |z: &str| {
            format!("Hi\n\n```notecraft-canvas\n{{\"format\":1,\"containers\":{{\"c1\":{{\"x\":10,\"y\":20,\"w\":300}}}},\"ink\":[{{\"id\":\"s1\",\"tool\":\"pen\",\"color\":\"#112233\",\"width\":2,\"points\":[[1,1,0.5],[5,5,0.5]]}}],{z}\"shapes\":[]}}\n```\n")
        };
        let default = PageView::from_text(&block(""));
        assert_eq!(
            default.paint_order(),
            [
                ObjectRef::Container("c1".into()),
                ObjectRef::Stroke("s1".into())
            ]
        );
        let listed = PageView::from_text(&block("\"z\":[\"s1\",\"c1\"],"));
        assert_eq!(
            listed.paint_order(),
            [
                ObjectRef::Stroke("s1".into()),
                ObjectRef::Container("c1".into())
            ]
        );
    }

    #[test]
    fn the_canvas_block_gives_places_ink_shapes_and_objects() {
        let text = "Hello\n\n![a](attachments/a.png)\n\n```notecraft-canvas\n{\"format\":1,\
            \"containers\":{\"c1\":{\"x\":10,\"y\":20,\"w\":300}},\
            \"ink\":[{\"id\":\"s1\",\"tool\":\"pen\",\"color\":\"#112233\",\"width\":2,\
            \"points\":[[1,1,0.5],[5,5,0.5]]}],\
            \"shapes\":[{\"id\":\"sh1\",\"kind\":\"rectangle\",\"x\":1,\"y\":2,\"w\":30,\"h\":40,\
            \"stroke\":\"#000000\",\"width\":1}],\
            \"images\":[{\"id\":\"i1\",\"src\":\"attachments/a.png\",\"x\":50,\"y\":60}]}\n```\n";
        let view = PageView::from_text(text);
        assert!(view.text.contains("Hello") && !view.text.contains("notecraft-canvas"));
        assert_eq!(view.container("c1").pos, Some(Vec2::new(10.0, 20.0)));
        assert_eq!(view.container("c1").width, 300.0);
        assert_eq!(view.ink.as_ref().map(|l| l.strokes().len()), Some(1));
        assert_eq!(view.shapes.as_ref().map(|l| l.shapes().len()), Some(1));
        assert_eq!(view.objects.len(), 1);
        assert_eq!(view.objects[0].pos, Vec2::new(50.0, 60.0));
        assert!(view.has_canvas_content() && view.problem.is_none());
    }

    #[test]
    fn a_damaged_canvas_block_gives_a_plain_page_and_a_problem() {
        let view = PageView::from_text("Hello\n\n```notecraft-canvas\n{not json\n```\n");
        assert!(view.text.contains("Hello"));
        assert!(!view.has_canvas_content());
        assert!(view.problem.is_some());
        let empty = PageView::from_text("");
        assert!(empty.text.is_empty() && empty.problem.is_none());
    }
}
