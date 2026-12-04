//! Selecting page objects and acting on the selection (PR 3.3, docs/architecture.md section
//! 10.4): pick with a lasso or rectangle, move, delete, recolor, arrange, and insert space.
//!
//! Every action that changes the page is one [`Transaction`], so one undo step reverses it
//! whatever mix of strokes, shapes, pictures, files, and containers it touched. Strokes and
//! shapes change in place (a delete and an insert at the same paint-order index, or
//! [`Op::EditShape`]); pictures and files change through [`Op::SetObjects`], containers
//! through [`Op::SetContainer`], and deleting a picture, file, or container removes its
//! markdown from the page text.

use notecraft_canvas::select::{union, Region};
use notecraft_core::{Aabb, InkColor, InkPoint, Shape, Stroke, Vec2};
use notecraft_markdown::containers::split_containers;
use notecraft_markdown::{image, objects, parse};
use notecraft_model::container::{clamp_pos, clamp_width, DEFAULT_WIDTH};
use notecraft_model::object::MAX_OBJECTS;
use notecraft_model::{Container, ObjectKind, PlacedObject};
use notecraft_storage::find_canvas_block;

use super::objects::{clamp, next_object_id};
use super::Session;
use crate::ink::DrawTool;
use crate::selection::{arranged, Arrange, LayoutBox, ObjectRef};
use crate::undo::{Op, Scope, Transaction};

/// A change of color, width, or fill for the selected strokes and shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Restyle {
    /// A new color: the stroke color of strokes and the outline color of shapes.
    pub color: Option<InkColor>,
    /// A new width in page units, for strokes and shape outlines.
    pub width: Option<f32>,
    /// A new fill (`Some(None)` clears it); shapes only.
    pub fill: Option<Option<InkColor>>,
    /// Whether strokes are restyled too. False for the shape commands.
    pub strokes: bool,
}

fn shifted(stroke: &Stroke, dx: f32, dy: f32) -> Stroke {
    let mut next = stroke.clone();
    next.points = stroke
        .points
        .iter()
        .map(|p| InkPoint::new(p.x + dx, p.y + dy, p.pressure))
        .collect();
    next
}

/// The move operations that turn a list of `len` items into the order `want` (entry `k` is the
/// old position of the item that ends at `k`): for each place that is not right yet, a delete
/// at the item's current position and an insert at its place. `make(old, from, to)` builds
/// that pair for the item first at `old`, now at `from`, going to `to`.
fn permute<T>(
    len: usize,
    want: &[usize],
    make: impl Fn(usize, usize, usize) -> Option<(T, T)>,
) -> Vec<(T, T)> {
    let mut current: Vec<usize> = (0..len).collect();
    let mut out = Vec::new();
    for (k, old) in want.iter().enumerate() {
        if current.get(k) == Some(old) {
            continue;
        }
        let Some(j) = current.iter().position(|c| c == old) else {
            continue;
        };
        if let Some(pair) = make(*old, j, k) {
            out.push(pair);
        }
        current.remove(j);
        current.insert(k, *old);
    }
    out
}

/// The box of a layout object, from the measured boxes.
fn layout_rect(boxes: &[LayoutBox], object: &ObjectRef) -> Option<Aabb> {
    boxes.iter().find(|b| &b.object == object).map(|b| b.rect)
}

impl Session {
    /// The selected objects of the page shown, while the Type or Lasso tool is in use.
    /// Strokes and shapes that are gone (deleted, or their insert undone) are left out;
    /// pictures, files, and containers are listed as selected and checked by the layout.
    pub fn selected_objects(&self) -> Vec<ObjectRef> {
        let Some(page) = self.selection.page.as_deref() else {
            return Vec::new();
        };
        if self.ink.objects.page() != Some(page)
            || !matches!(self.ink.tool, DrawTool::Type | DrawTool::Lasso)
        {
            return Vec::new();
        }
        let strokes = self.ink.layer(page);
        let shapes = self.ink.shape_layer(page);
        self.ink
            .objects
            .items()
            .iter()
            .filter(|item| match item {
                ObjectRef::Stroke(id) => strokes.is_some_and(|l| l.get(id).is_some()),
                ObjectRef::Shape(id) => shapes.is_some_and(|l| l.get(id).is_some()),
                _ => true,
            })
            .cloned()
            .collect()
    }

    /// What Arrange, Delete, and the Draw tab's colors act on: the selected objects, or the
    /// one shape selected with its handles.
    pub fn acted_on_objects(&self) -> Vec<ObjectRef> {
        let items = self.selected_objects();
        if !items.is_empty() {
            return items;
        }
        self.selected_shape_id()
            .map(|id| vec![ObjectRef::Shape(id.to_owned())])
            .unwrap_or_default()
    }

    /// The box of a selected stroke or shape, or of a picture, file, or container that has a
    /// place of its own (a point, as its size is the layout's). `None` for the rest.
    pub fn object_bounds(&self, object: &ObjectRef) -> Option<Aabb> {
        let page = self.selection.page.as_deref()?;
        match object {
            ObjectRef::Stroke(id) => self.ink.layer(page)?.get(id)?.bounds(),
            ObjectRef::Shape(id) => Some(notecraft_canvas::shape::bounds(
                self.ink.shape_layer(page)?.get(id)?,
            )),
            ObjectRef::Picture { src, nth } | ObjectRef::File { src, nth } => {
                let (kind, ..) = object.placed()?;
                let placed = self
                    .page_objects(page)
                    .iter()
                    .find(|o| o.is(kind, src, *nth))?;
                Some(Aabb::from_point(placed.pos))
            }
            ObjectRef::Container(id) => {
                let pos = self.stored_container(page, id)?.pos?;
                Some(Aabb::from_point(pos))
            }
        }
    }

    /// The box around `items`, using `boxes` for the objects only the layout can measure.
    pub fn bounds_of(&self, items: &[ObjectRef], boxes: &[LayoutBox]) -> Option<Aabb> {
        union(items.iter().filter_map(|item| {
            if item.is_layout() {
                layout_rect(boxes, item).or_else(|| self.object_bounds(item))
            } else {
                self.object_bounds(item)
            }
        }))
    }

    /// Make `items` the selection of the page shown (`add`: join the selection). Selecting
    /// objects ends text editing and drops the one-shape selection. Returns true when the
    /// selection changed.
    pub(crate) fn select_objects(&mut self, items: Vec<ObjectRef>, add: bool) -> bool {
        let Some(page) = self.selection.page.clone() else {
            return false;
        };
        let mut changed = self.ink.objects.set(&page, items, add);
        if !self.ink.objects.is_empty() {
            changed |= self.ink.selected_shape.take().is_some();
            self.clear_text_cursor();
        }
        if changed {
            self.mark_changed();
        }
        changed
    }

    /// Select nothing. Returns true when something was selected.
    pub(crate) fn clear_object_selection(&mut self) -> bool {
        let changed = self.ink.objects.clear();
        if changed {
            self.mark_changed();
        }
        changed
    }

    /// The objects of the page shown that `region` picks: strokes and shapes by the 60 percent
    /// rule, and the measured `boxes` (pictures, files, containers) by area. Strokes come
    /// first, then shapes, then the rest, each in paint or layout order.
    pub fn pick_in_region(&self, region: &Region, boxes: &[LayoutBox]) -> Vec<ObjectRef> {
        let Some(page) = self.selection.page.as_deref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(layer) = self.ink.layer(page) {
            out.extend(
                region
                    .pick_strokes(layer)
                    .into_iter()
                    .map(ObjectRef::Stroke),
            );
        }
        if let Some(layer) = self.ink.shape_layer(page) {
            out.extend(region.pick_shapes(layer).into_iter().map(ObjectRef::Shape));
        }
        out.extend(
            boxes
                .iter()
                .filter(|b| b.object.is_layout() && region.picks_box(b.rect))
                .map(|b| b.object.clone()),
        );
        out
    }

    /// Move `items` by their own displacement, as one undo step. A picture, file, or container
    /// that flows in the layout has no position of its own yet; its measured box in `boxes`
    /// gives where it is, and it leaves the flow when dropped. Returns how many objects moved.
    pub(crate) fn move_objects(
        &mut self,
        moves: &[(ObjectRef, Vec2)],
        boxes: &[LayoutBox],
        label: &str,
    ) -> Result<usize, String> {
        let page = self.editable_page()?;
        let (ops, count) = self.move_ops(&page, moves, boxes);
        if ops.is_empty() {
            return Ok(0);
        }
        let mut tx = Transaction::new(Scope::Page(page), label);
        for op in ops {
            tx = tx.with(op);
        }
        if !self.commit(tx) {
            return Err("the page could not be changed".to_owned());
        }
        Ok(count)
    }

    /// The page shown, when it can be changed.
    pub(crate) fn editable_page(&self) -> Result<String, String> {
        let page = self
            .selection
            .page
            .clone()
            .ok_or_else(|| "open a page first".to_owned())?;
        if !self.page_is_editable(&page) {
            return Err("the page cannot be changed".to_owned());
        }
        Ok(page)
    }

    /// The operations that move each object by its displacement, and how many objects they
    /// move.
    fn move_ops(
        &self,
        page: &str,
        moves: &[(ObjectRef, Vec2)],
        boxes: &[LayoutBox],
    ) -> (Vec<Op>, usize) {
        let mut ops = Vec::new();
        let mut count = 0;
        let strokes = self.ink.layer(page);
        let shapes = self.ink.shape_layer(page);
        let before_objects = self.page_objects(page).to_vec();
        let mut objects_after = before_objects.clone();
        for (object, d) in moves {
            if !d.is_finite() || (d.x == 0.0 && d.y == 0.0) {
                continue;
            }
            match object {
                ObjectRef::Stroke(id) => {
                    let Some((index, old)) =
                        strokes.and_then(|l| Some((l.position(id)?, l.get(id)?)))
                    else {
                        continue;
                    };
                    let new = shifted(old, d.x, d.y);
                    ops.push(Op::DeleteStroke {
                        page: page.to_owned(),
                        index,
                        stroke: old.clone(),
                    });
                    ops.push(Op::InsertStroke {
                        page: page.to_owned(),
                        index,
                        stroke: new,
                    });
                    count += 1;
                }
                ObjectRef::Shape(id) => {
                    let Some((index, old)) =
                        shapes.and_then(|l| Some((l.position(id)?, l.get(id)?)))
                    else {
                        continue;
                    };
                    let new = old.moved_by(d.x, d.y).bounded();
                    ops.push(Op::EditShape {
                        page: page.to_owned(),
                        index,
                        before: Some(old.clone()),
                        after: Some(new),
                    });
                    count += 1;
                }
                ObjectRef::Picture { src, nth } | ObjectRef::File { src, nth } => {
                    let Some((kind, ..)) = object.placed() else {
                        continue;
                    };
                    if let Some(existing) = objects_after.iter_mut().find(|o| o.is(kind, src, *nth))
                    {
                        existing.pos = clamp(existing.pos + *d);
                        count += 1;
                    } else if let Some(rect) = layout_rect(boxes, object) {
                        if objects_after.iter().filter(|o| o.kind == kind).count() >= MAX_OBJECTS {
                            continue;
                        }
                        let id = next_object_id(&objects_after, kind);
                        objects_after.push(PlacedObject {
                            id,
                            kind,
                            src: src.clone(),
                            nth: *nth,
                            pos: clamp(rect.min + *d),
                        });
                        count += 1;
                    }
                }
                ObjectRef::Container(id) => {
                    let stored = self.stored_container(page, id);
                    let current = self.container(page, id);
                    let from = current
                        .pos
                        .or_else(|| layout_rect(boxes, object).map(|r| r.min));
                    let Some(from) = from else {
                        continue;
                    };
                    let after = Container {
                        id: id.clone(),
                        pos: Some(clamp_pos(from + *d)),
                        width: if current.width.is_finite() {
                            clamp_width(current.width)
                        } else {
                            DEFAULT_WIDTH
                        },
                    };
                    ops.push(Op::SetContainer {
                        page: page.to_owned(),
                        id: id.clone(),
                        before: stored,
                        after: Some(after),
                    });
                    count += 1;
                }
            }
        }
        if objects_after != before_objects {
            ops.push(Op::SetObjects {
                page: page.to_owned(),
                before: before_objects,
                after: objects_after,
            });
        }
        (ops, count)
    }

    /// Delete `items` from the page shown, as one undo step. Strokes and shapes are removed;
    /// a picture, file, or note container is removed from the page text (with its position).
    /// Returns how many objects were deleted.
    pub(crate) fn delete_objects(&mut self, items: &[ObjectRef]) -> Result<usize, String> {
        let page = self.editable_page()?;
        let mut ops = Vec::new();
        let mut count = 0;

        // Strokes and shapes, from the topmost down so paint-order indexes stay right.
        if let Some(layer) = self.ink.layer(&page) {
            let mut at: Vec<(usize, &Stroke)> = items
                .iter()
                .filter_map(|item| match item {
                    ObjectRef::Stroke(id) => Some((layer.position(id)?, layer.get(id)?)),
                    _ => None,
                })
                .collect();
            at.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
            at.dedup_by_key(|(index, _)| *index);
            for (index, stroke) in at {
                ops.push(Op::DeleteStroke {
                    page: page.clone(),
                    index,
                    stroke: stroke.clone(),
                });
                count += 1;
            }
        }
        if let Some(layer) = self.ink.shape_layer(&page) {
            let mut at: Vec<(usize, &Shape)> = items
                .iter()
                .filter_map(|item| match item {
                    ObjectRef::Shape(id) => Some((layer.position(id)?, layer.get(id)?)),
                    _ => None,
                })
                .collect();
            at.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
            at.dedup_by_key(|(index, _)| *index);
            for (index, shape) in at {
                ops.push(Op::EditShape {
                    page: page.clone(),
                    index,
                    before: Some(shape.clone()),
                    after: None,
                });
                count += 1;
            }
        }

        // Pictures, files, and containers leave the page text.
        let layout: Vec<&ObjectRef> = items.iter().filter(|i| i.is_layout()).collect();
        if !layout.is_empty() {
            let (text_ops, container_ops, text_count) = self.layout_delete_ops(&page, &layout)?;
            ops.extend(text_ops);
            ops.extend(container_ops);
            count += text_count;
        }

        if ops.is_empty() {
            return Ok(0);
        }
        let mut tx = Transaction::new(Scope::Page(page.clone()), "Delete selection");
        for op in ops {
            tx = tx.with(op);
        }
        if !self.commit(tx) {
            return Err("the page could not be changed".to_owned());
        }
        self.clear_object_selection();
        Ok(count)
    }

    /// The operations that delete pictures, files, and containers: text removals (from the
    /// end of the page up), container geometry removals, and the matching changes to the
    /// placed objects. Also how many objects they delete.
    fn layout_delete_ops(
        &self,
        page: &str,
        items: &[&ObjectRef],
    ) -> Result<(Vec<Op>, Vec<Op>, usize), String> {
        let text = self
            .page_text(page)
            .ok_or_else(|| "this page cannot be changed yet".to_owned())?;
        let shown_end = find_canvas_block(text).map_or(text.len(), |b| b.block.start);
        let shown = text.get(..shown_end).unwrap_or(text);
        let doc = parse(shown);
        let runs = split_containers(shown, &doc);

        // (start, end) of each removal.
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut container_ops = Vec::new();
        let mut dropped_objects: Vec<(ObjectKind, String, usize)> = Vec::new();
        let mut count = 0;
        for item in items {
            match item {
                ObjectRef::Picture { src, nth } => {
                    if let Some(span) = image::image_span(shown, src, *nth) {
                        spans.push((span.start, span.end));
                        dropped_objects.push((ObjectKind::Picture, src.clone(), *nth));
                        count += 1;
                    }
                }
                ObjectRef::File { src, nth } => {
                    if let Some(span) = objects::file_span(&doc, src, *nth) {
                        // The paragraph and the line break after it.
                        let mut end = span.end;
                        if shown
                            .get(end..)
                            .is_some_and(|rest| rest.starts_with("\r\n"))
                        {
                            end += 2;
                        } else if shown.get(end..).is_some_and(|rest| rest.starts_with('\n')) {
                            end += 1;
                        }
                        spans.push((span.start, end));
                        dropped_objects.push((ObjectKind::File, src.clone(), *nth));
                        count += 1;
                    }
                }
                ObjectRef::Container(id) => {
                    let Some(run) = runs.iter().find(|r| &r.id == id) else {
                        continue;
                    };
                    let start = run.marker.map_or(run.content.start, |m| m.start);
                    spans.push((start, run.content.end));
                    if let Some(stored) = self.stored_container(page, id) {
                        container_ops.push(Op::SetContainer {
                            page: page.to_owned(),
                            id: id.clone(),
                            before: Some(stored),
                            after: None,
                        });
                    }
                    count += 1;
                }
                _ => {}
            }
        }

        // Highest first; a span inside another (a picture in a deleted container) is dropped.
        spans.sort_by_key(|(start, end)| (std::cmp::Reverse(*start), *end));
        spans.dedup();
        let mut kept: Vec<(usize, usize)> = Vec::new();
        for (start, end) in spans {
            if kept.iter().any(|(s, e)| start >= *s && end <= *e) {
                continue;
            }
            kept.retain(|(s, e)| !(*s >= start && *e <= end));
            kept.push((start, end));
        }
        kept.sort_by_key(|(start, _)| std::cmp::Reverse(*start));
        let mut ops = Vec::new();
        for (start, end) in kept {
            let removed = shown.get(start..end).unwrap_or_default().to_owned();
            if removed.is_empty() {
                continue;
            }
            ops.push(Op::ReplaceText {
                page: page.to_owned(),
                at: start,
                removed,
                inserted: String::new(),
            });
        }

        // The places of the removed pictures and files go with them, and the later ones of the
        // same link count one less.
        let before = self.page_objects(page).to_vec();
        if !before.is_empty() && !dropped_objects.is_empty() {
            let mut after: Vec<PlacedObject> = Vec::new();
            for placed in &before {
                if dropped_objects.iter().any(|(k, s, n)| placed.is(*k, s, *n)) {
                    continue;
                }
                let earlier = dropped_objects
                    .iter()
                    .filter(|(k, s, n)| *k == placed.kind && *s == placed.src && *n < placed.nth)
                    .count();
                let mut next = placed.clone();
                next.nth = placed.nth.saturating_sub(earlier);
                after.push(next);
            }
            if after != before {
                container_ops.push(Op::SetObjects {
                    page: page.to_owned(),
                    before,
                    after,
                });
            }
        }
        Ok((ops, container_ops, count))
    }

    /// Change the color, width, or fill of the selected strokes and shapes (the Draw tab's
    /// color and thickness, and Shape Fill), as one undo step. Returns how many changed.
    pub(crate) fn restyle_selection(&mut self, change: &Restyle) -> usize {
        let Ok(page) = self.editable_page() else {
            return 0;
        };
        let items = self.acted_on_objects();
        if items.is_empty() {
            return 0;
        }
        let mut ops = Vec::new();
        let mut count = 0;
        if change.strokes && (change.color.is_some() || change.width.is_some()) {
            if let Some(layer) = self.ink.layer(&page) {
                for item in &items {
                    let ObjectRef::Stroke(id) = item else {
                        continue;
                    };
                    let (Some(index), Some(old)) = (layer.position(id), layer.get(id)) else {
                        continue;
                    };
                    let mut new = old.clone();
                    if let Some(color) = change.color {
                        new.color = color;
                        // A texture with a look of its own gives way to the picked color.
                        if !new.texture.uses_color() {
                            new.texture = notecraft_core::InkTexture::Plain;
                        }
                    }
                    if let Some(width) = change.width {
                        new.width = width;
                    }
                    let new = new.bounded();
                    if new == *old {
                        continue;
                    }
                    ops.push(Op::DeleteStroke {
                        page: page.clone(),
                        index,
                        stroke: old.clone(),
                    });
                    ops.push(Op::InsertStroke {
                        page: page.clone(),
                        index,
                        stroke: new,
                    });
                    count += 1;
                }
            }
        }
        if let Some(layer) = self.ink.shape_layer(&page) {
            for item in &items {
                let ObjectRef::Shape(id) = item else {
                    continue;
                };
                let (Some(index), Some(old)) = (layer.position(id), layer.get(id)) else {
                    continue;
                };
                let mut new = old.clone();
                if let Some(color) = change.color {
                    new.stroke = color;
                }
                if let Some(width) = change.width {
                    new.width = width;
                }
                if let Some(fill) = change.fill {
                    new.fill = fill;
                }
                let new = new.bounded();
                if new == *old {
                    continue;
                }
                ops.push(Op::EditShape {
                    page: page.clone(),
                    index,
                    before: Some(old.clone()),
                    after: Some(new),
                });
                count += 1;
            }
        }
        if ops.is_empty() {
            return 0;
        }
        let label = if change.fill.is_some() && change.color.is_none() && change.width.is_none() {
            "Fill selection"
        } else if change.width.is_some() && change.color.is_none() {
            "Change width of selection"
        } else {
            "Recolor selection"
        };
        let mut tx = Transaction::new(Scope::Page(page), label);
        for op in ops {
            tx = tx.with(op);
        }
        if self.commit(tx) {
            count
        } else {
            0
        }
    }

    /// Move the selected objects in the paint order of the page, as one undo step: strokes,
    /// shapes, and the pictures, files, and containers that have a place of their own share
    /// one order (docs/markdown.md section 3.4). Forward and Backward move each selected
    /// object one place past a neighbor that is not selected, whatever its kind. Objects the
    /// text flows (a container or picture with no place of its own) are not in the order and
    /// are left where they are. The ink and shape lists are reordered to match, and the `z`
    /// list is written only when the order is not the default. Returns how many objects
    /// changed place.
    pub(crate) fn arrange_selection(&mut self, how: Arrange) -> usize {
        use notecraft_canvas::zorder::ZKind;
        let Ok(page) = self.editable_page() else {
            return 0;
        };
        let wanted_list = self.acted_on_objects();
        let wanted: std::collections::HashSet<&ObjectRef> = wanted_list.iter().collect();
        let all = self.z_items(&page);
        let order = crate::zorder::order(self.page_z(&page), &all);
        let flags: Vec<bool> = order
            .iter()
            .map(|i| {
                all.get(*i)
                    .is_some_and(|item| wanted.contains(&item.object))
            })
            .collect();
        if !flags.iter().any(|f| *f) {
            return 0;
        }
        let target = arranged(&flags, how);
        let new_order: Vec<usize> = target
            .iter()
            .filter_map(|k| order.get(*k).copied())
            .collect();
        if new_order == order {
            return 0;
        }
        let moved = target
            .iter()
            .enumerate()
            .filter(|(k, from)| k != *from && flags.get(**from).copied().unwrap_or(false))
            .count();

        // The new order of each list, as old list positions.
        let kind_of = |i: usize| all.get(i).map(|item| item.kind);
        let first_of = |kind: ZKind| all.iter().position(|item| item.kind == kind).unwrap_or(0);
        let list_order = |kind: ZKind| -> Vec<usize> {
            let first = first_of(kind);
            new_order
                .iter()
                .filter(|i| kind_of(**i) == Some(kind))
                .map(|i| i - first)
                .collect()
        };
        let mut ops = Vec::new();
        if let Some(layer) = self.ink.layer(&page) {
            let want = list_order(ZKind::Stroke);
            permute(layer.len(), &want, |old, from, to| {
                let stroke = layer.strokes().get(old).cloned()?;
                Some((
                    Op::DeleteStroke {
                        page: page.clone(),
                        index: from,
                        stroke: stroke.clone(),
                    },
                    Op::InsertStroke {
                        page: page.clone(),
                        index: to,
                        stroke,
                    },
                ))
            })
            .into_iter()
            .for_each(|(a, b)| ops.extend([a, b]));
        }
        if let Some(layer) = self.ink.shape_layer(&page) {
            let want = list_order(ZKind::Shape);
            permute(layer.shapes().len(), &want, |old, from, to| {
                let shape = layer.shapes().get(old).cloned()?;
                Some((
                    Op::EditShape {
                        page: page.clone(),
                        index: from,
                        before: Some(shape.clone()),
                        after: None,
                    },
                    Op::EditShape {
                        page: page.clone(),
                        index: to,
                        before: None,
                        after: Some(shape),
                    },
                ))
            })
            .into_iter()
            .for_each(|(a, b)| ops.extend([a, b]));
        }

        // The default order once the lists are reordered: layout objects as they are, then the
        // shapes and strokes in their new list order. When the new order is that, no list.
        let first_shape = first_of(ZKind::Shape);
        let first_stroke = first_of(ZKind::Stroke);
        let layout_len = all
            .iter()
            .take_while(|item| item.kind == ZKind::Layout)
            .count();
        let default_after: Vec<usize> = (0..layout_len)
            .chain(
                list_order(ZKind::Shape)
                    .into_iter()
                    .map(|i| i + first_shape),
            )
            .chain(
                list_order(ZKind::Stroke)
                    .into_iter()
                    .map(|i| i + first_stroke),
            )
            .collect();
        let after: Vec<String> = if default_after == new_order {
            Vec::new()
        } else {
            new_order
                .iter()
                .filter_map(|i| all.get(*i).map(|item| item.id.clone()))
                .collect()
        };
        let before = self.page_z(&page).to_vec();
        if before != after {
            ops.push(Op::SetZ {
                page: page.clone(),
                before,
                after,
            });
        }
        if ops.is_empty() {
            return 0;
        }
        let label = match how {
            Arrange::ToFront => "Bring to front",
            Arrange::Forward => "Bring forward",
            Arrange::Backward => "Send backward",
            Arrange::ToBack => "Send to back",
        };
        let mut tx = Transaction::new(Scope::Page(page), label);
        for op in ops {
            tx = tx.with(op);
        }
        if self.commit(tx) {
            moved
        } else {
            0
        }
    }

    /// Insert Space: push everything beyond a line along `axis` by `amount`, or pull it back
    /// (negative), as one undo step (docs/architecture.md section 10.4). `at` is where the line
    /// is on that axis. The measured `boxes` give pictures, files, and containers their size
    /// and let those that flow in the layout move. Returns the distance moved (a pull is
    /// limited to the empty gap) and how many objects moved.
    pub(crate) fn insert_space(
        &mut self,
        axis: notecraft_canvas::snap::Axis,
        at: f32,
        amount: f32,
        boxes: &[LayoutBox],
    ) -> Result<(f32, usize), String> {
        let page = self.editable_page()?;
        let mut all: Vec<(ObjectRef, Aabb)> = Vec::new();
        if let Some(layer) = self.ink.layer(&page) {
            for stroke in layer.strokes() {
                if let Some(b) = stroke.bounds() {
                    all.push((ObjectRef::Stroke(stroke.id.clone()), b));
                }
            }
        }
        if let Some(layer) = self.ink.shape_layer(&page) {
            for shape in layer.shapes() {
                all.push((
                    ObjectRef::Shape(shape.id.clone()),
                    notecraft_canvas::shape::bounds(shape),
                ));
            }
        }
        for b in boxes.iter().filter(|b| b.object.is_layout()) {
            all.push((b.object.clone(), b.rect));
        }
        // Placed objects and positioned containers the layout did not measure: a point.
        for placed in self.page_objects(&page) {
            let object = match placed.kind {
                ObjectKind::Picture => ObjectRef::Picture {
                    src: placed.src.clone(),
                    nth: placed.nth,
                },
                ObjectKind::File => ObjectRef::File {
                    src: placed.src.clone(),
                    nth: placed.nth,
                },
            };
            if !all.iter().any(|(o, _)| *o == object) {
                all.push((object, Aabb::from_point(placed.pos)));
            }
        }
        for container in self.page_containers(&page) {
            let object = ObjectRef::Container(container.id.clone());
            if let (Some(pos), false) = (container.pos, all.iter().any(|(o, _)| *o == object)) {
                all.push((object, Aabb::from_point(pos)));
            }
        }
        let rects: Vec<Aabb> = all.iter().map(|(_, r)| *r).collect();
        let plan = notecraft_canvas::space::plan(axis, at, amount, &rects);
        if plan.amount == 0.0 {
            return Ok((0.0, 0));
        }
        let d = match axis {
            notecraft_canvas::snap::Axis::X => Vec2::new(plan.amount, 0.0),
            notecraft_canvas::snap::Axis::Y => Vec2::new(0.0, plan.amount),
        };
        let moves: Vec<(ObjectRef, Vec2)> = all
            .iter()
            .zip(&plan.moves)
            .filter(|(_, moves)| **moves)
            .map(|((object, _), _)| (object.clone(), d))
            .collect();
        let label = if plan.amount < 0.0 {
            "Remove space"
        } else {
            "Insert space"
        };
        let moved = self.move_objects(&moves, boxes, label)?;
        Ok((if moved == 0 { 0.0 } else { plan.amount }, moved))
    }
}
