//! The objects that take part in a page's paint order, and the order itself (docs/markdown.md
//! section 3.4, the `z` list). Pure functions over a page's data, shared by the session (which
//! paints and hit tests from it, and Arrange changes it) and the exports (PDF and HTML draw in
//! the same order).

use notecraft_canvas::zorder::{paint_order, ZEntry, ZKind};
use notecraft_core::{Shape, Stroke};
use notecraft_model::{Container, ObjectKind, PlacedObject};

use crate::selection::ObjectRef;

/// A container's sort key, so `c2` comes before `c10`.
fn container_key(id: &str) -> (usize, &str) {
    (id.len(), id)
}

/// One object in the paint order: how the page names it, the id the `z` list uses, and its
/// kind.
#[derive(Clone, Debug, PartialEq)]
pub struct ZItem {
    pub object: ObjectRef,
    pub id: String,
    pub kind: ZKind,
}

/// The objects that take part in the order, in default order: containers that have a place of
/// their own (by id), placed pictures, placed files, shapes, then strokes (each in list
/// order). A container or picture the text flows is not part of it.
pub fn items(
    containers: &[Container],
    objects: &[PlacedObject],
    shapes: &[Shape],
    strokes: &[Stroke],
) -> Vec<ZItem> {
    let mut out = Vec::new();
    let mut ids: Vec<&str> = containers
        .iter()
        .filter(|c| c.pos.is_some())
        .map(|c| c.id.as_str())
        .collect();
    ids.sort_by(|a, b| container_key(a).cmp(&container_key(b)));
    for id in ids {
        out.push(ZItem {
            object: ObjectRef::Container(id.to_owned()),
            id: id.to_owned(),
            kind: ZKind::Layout,
        });
    }
    for kind in [ObjectKind::Picture, ObjectKind::File] {
        for placed in objects.iter().filter(|o| o.kind == kind) {
            let object = match kind {
                ObjectKind::Picture => ObjectRef::Picture {
                    src: placed.src.clone(),
                    nth: placed.nth,
                },
                ObjectKind::File => ObjectRef::File {
                    src: placed.src.clone(),
                    nth: placed.nth,
                },
            };
            out.push(ZItem {
                object,
                id: placed.id.clone(),
                kind: ZKind::Layout,
            });
        }
    }
    for shape in shapes {
        out.push(ZItem {
            object: ObjectRef::Shape(shape.id.clone()),
            id: shape.id.clone(),
            kind: ZKind::Shape,
        });
    }
    for stroke in strokes {
        out.push(ZItem {
            object: ObjectRef::Stroke(stroke.id.clone()),
            id: stroke.id.clone(),
            kind: ZKind::Stroke,
        });
    }
    out
}

/// The paint order of `items` under the stored list `z`: indexes into `items`, back to front.
pub fn order(z: &[String], items: &[ZItem]) -> Vec<usize> {
    let entries: Vec<ZEntry<'_>> = items
        .iter()
        .map(|item| ZEntry {
            kind: item.kind,
            id: item.id.as_str(),
        })
        .collect();
    paint_order(z, &entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_core::Vec2;

    #[test]
    fn flowing_containers_are_left_out_and_ids_sort_by_number() {
        let containers = [
            Container::at("c10", Vec2::new(1.0, 1.0), 300.0),
            Container::flow("c1"),
            Container::at("c2", Vec2::new(1.0, 1.0), 300.0),
        ];
        let list = items(&containers, &[], &[], &[]);
        let ids: Vec<&str> = list.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["c2", "c10"]);
        assert_eq!(order(&[], &list), [0, 1]);
        assert_eq!(order(&["c10".to_owned()], &list), [1, 0]);
    }
}
