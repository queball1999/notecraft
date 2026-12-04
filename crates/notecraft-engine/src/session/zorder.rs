//! One paint order for every kind of page object (docs/markdown.md section 3.4, the `z` list).
//!
//! Ink strokes, shapes, and the objects that have a place of their own (pictures, file
//! attachments, and note containers) are painted back to front in one order. The page keeps
//! the stored list of ids (`z`); [`Session::paint_order`] turns it and the page's objects into
//! the order the canvas paints, hit testing picks from, and export draws. The Arrange commands
//! change the list with [`Op::SetZ`] (one undo step, together with the list reorders that keep
//! strokes and shapes in order among themselves).
//!
//! Objects that flow in the layout (a container or picture with no place of its own) are not
//! part of the order: they are the page text and paint first, under everything.

use notecraft_canvas::zorder::ZKind;

use super::Session;
use crate::selection::ObjectRef;
use crate::zorder::ZItem;

impl Session {
    /// The stored `z` list of `page`: ids in paint order, back to front. Empty when the page
    /// has no explicit order.
    pub fn page_z(&self, page: &str) -> &[String] {
        self.z.get(page).map_or(&[], Vec::as_slice)
    }

    /// Replace the stored `z` list of `page` (an empty list removes the entry).
    pub(crate) fn put_z(&mut self, page: &str, z: Vec<String>) {
        if z.is_empty() {
            self.z.remove(page);
        } else {
            self.z.insert(page.to_owned(), z);
        }
    }

    /// The objects of `page` that take part in the paint order, in default order (see
    /// [`crate::zorder::items`]).
    pub(crate) fn z_items(&self, page: &str) -> Vec<ZItem> {
        let no_shapes: &[notecraft_core::Shape] = &[];
        let no_strokes: &[notecraft_core::Stroke] = &[];
        crate::zorder::items(
            &self.page_containers(page),
            self.page_objects(page),
            self.ink.shape_layer(page).map_or(no_shapes, |l| l.shapes()),
            self.ink.layer(page).map_or(no_strokes, |l| l.strokes()),
        )
    }

    /// The objects of `page` that have a place in the paint order, back to front: ink strokes,
    /// shapes, and the pictures, files, and containers that have a place of their own. Objects
    /// the page text flows are not listed (they paint first, under all of these).
    pub fn paint_order_of(&self, page: &str) -> Vec<ObjectRef> {
        let items = self.z_items(page);
        crate::zorder::order(self.page_z(page), &items)
            .into_iter()
            .filter_map(|i| items.get(i).map(|item| item.object.clone()))
            .collect()
    }

    /// [`Self::paint_order_of`] for the page shown now.
    pub fn paint_order(&self) -> Vec<ObjectRef> {
        self.selection
            .page
            .as_deref()
            .map(|page| self.paint_order_of(page))
            .unwrap_or_default()
    }

    /// The `z` list to save for `page`: the stored list without the ids of objects that are
    /// gone (a deleted stroke, a picture whose markdown was removed), so an id that is reused
    /// later does not inherit an old place.
    pub(super) fn z_for_save(&self, page: &str, live_objects: &[String]) -> Vec<String> {
        let stored = self.page_z(page);
        if stored.is_empty() {
            return Vec::new();
        }
        let items = self.z_items(page);
        let placed = self.page_objects(page);
        let alive: std::collections::HashSet<&str> = items
            .iter()
            .filter(|item| {
                // A placed picture or file is alive only while its markdown is on the page.
                item.kind != ZKind::Layout
                    || !placed
                        .iter()
                        .any(|o| o.id == item.id && !live_objects.contains(&item.id))
            })
            .map(|item| item.id.as_str())
            .collect();
        stored
            .iter()
            .filter(|id| alive.contains(id.as_str()))
            .cloned()
            .collect()
    }
}
