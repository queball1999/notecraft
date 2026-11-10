//! Shapes in the session (PR 3.1, docs/markdown.md section 3.4).
//!
//! A page's shapes are a [`ShapeLayer`] kept in the ink state beside its strokes. Every change
//! is one [`Op::EditShape`] (insert, change in place, or delete at an index), so each is
//! undoable and marks the page unsaved; a `.md` page with a shape is promoted to `.notecraft`
//! on save, like one with ink. The selection is session state, not an undo step.

use std::sync::Arc;

use notecraft_canvas::shape::ShapeLayer;
use notecraft_core::Shape;

use super::Session;
use crate::undo::{Op, Scope, Transaction};

impl Session {
    /// Turn Ink to Shape on or off without a command (restoring the saved setting).
    pub fn set_ink_to_shape(&mut self, on: bool) {
        if self.ink.ink_to_shape != on {
            self.ink.ink_to_shape = on;
            self.mark_changed();
        }
    }

    /// Turn Draw with Touch on or off without a command (restoring the saved setting).
    pub fn set_draw_with_touch(&mut self, on: bool) {
        if self.ink.draw_with_touch != on {
            self.ink.draw_with_touch = on;
            self.mark_changed();
        }
    }

    /// The shapes of the page shown now, if it has any.
    pub fn current_shapes(&self) -> Option<&ShapeLayer> {
        self.ink.shape_layer(self.selection.page.as_deref()?)
    }

    /// The shapes of page `page`, if it has any.
    pub fn page_shapes(&self, page: &str) -> Option<&ShapeLayer> {
        self.ink.shape_layer(page)
    }

    /// The selected shape of the page shown now. `None` when nothing is selected or the
    /// selected shape is gone (deleted, or its insert undone).
    pub fn selected_shape(&self) -> Option<&Shape> {
        self.current_shapes()?.get(self.selected_shape_id()?)
    }

    /// The id of the selected shape when it is on the page shown now.
    pub fn selected_shape_id(&self) -> Option<&str> {
        let (page, id) = self.ink.selected_shape_ref()?;
        (self.selection.page.as_deref() == Some(page)).then_some(id)
    }

    /// What a new shape gets: the outline color, the outline width in page units, and the
    /// fill. The pen gives the color and width unless `shape.set_style` set its own for new
    /// shapes.
    pub fn new_shape_style(
        &self,
    ) -> (
        notecraft_core::InkColor,
        f32,
        Option<notecraft_core::InkColor>,
    ) {
        let defaults = self.ink.shape_style();
        let pen = self.ink.pen();
        (
            defaults.stroke.unwrap_or(pen.color),
            defaults
                .width_pt
                .map_or(pen.width_units(), |w| w * crate::ink::PAGE_UNITS_PER_POINT),
            defaults.fill,
        )
    }

    /// Replace the shapes of `page` (used when a page is loaded or converted). An empty list
    /// removes the entry.
    pub(super) fn put_shapes(&mut self, page: &str, shapes: Vec<Shape>) {
        let layer = ShapeLayer::from_shapes(shapes);
        if layer.is_empty() {
            self.ink.shapes.remove(page);
        } else {
            self.ink.shapes.insert(page.to_owned(), Arc::new(layer));
        }
    }

    /// Apply one shape edit to `page`: false, changing nothing, when the layer is not as the
    /// edit says (a stale undo), or the page cannot hold another shape.
    pub(crate) fn apply_shape_edit(
        &mut self,
        page: &str,
        index: usize,
        before: Option<&Shape>,
        after: Option<&Shape>,
    ) -> bool {
        let mut layer = self.ink.shapes.remove(page).unwrap_or_default();
        let done = {
            let layer = Arc::make_mut(&mut layer);
            match (before, after) {
                (None, Some(shape)) => index <= layer.len() && layer.insert(index, shape.clone()),
                (Some(old), None) => {
                    layer.shapes().get(index) == Some(old) && layer.remove(&old.id).is_some()
                }
                (Some(old), Some(new)) => {
                    layer.shapes().get(index) == Some(old) && layer.replace(index, new.clone())
                }
                (None, None) => false,
            }
        };
        if !layer.is_empty() {
            self.ink.shapes.insert(page.to_owned(), layer);
        }
        done
    }

    /// Record one shape edit as one undo step.
    pub(crate) fn commit_shape_edit(
        &mut self,
        page: &str,
        index: usize,
        before: Option<Shape>,
        after: Option<Shape>,
        label: &str,
    ) -> bool {
        let op = Op::EditShape {
            page: page.to_owned(),
            index,
            before,
            after,
        };
        self.commit(Transaction::new(Scope::Page(page.to_owned()), label).with(op))
    }
}
