//! One paint order for every kind of object on a page (docs/markdown.md section 3.4, the `z`
//! list of the canvas block).
//!
//! Ink strokes, shapes, pictures, file attachments, and note containers that have a place of
//! their own are painted back to front in one order. The canvas block stores that order as a
//! list of ids (`z`). This module turns the stored list and the objects the page has into the
//! order the canvas, hit testing, and export all use. It is pure data: no layout, no egui.
//!
//! Rules (all lenient, so a hand-edited or stale list never breaks a page):
//!
//! - Objects are given in their default order: the `Layout` kinds (containers, pictures, and
//!   files), then shapes in list order, then strokes in list order. With no `z` this is the
//!   paint order, which is how pages looked before `z` was written.
//! - An id in `z` gives its object that place. An id that no object has is ignored. When two
//!   objects share an id (a stroke and a shape, say), the list entries are given out in order.
//! - An object with no entry in `z` is painted above every object that has one, in default
//!   order (a new stroke lands on top).
//! - Shapes keep their list order among themselves, and so do strokes: the places `z` gives to
//!   the shapes are handed out in list order. The lists are what Arrange reorders, so this
//!   keeps a hand-edited `z` from turning a stroke inside out against the ink list.

use std::collections::HashMap;

/// The group an object belongs to for painting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ZKind {
    /// A note container, a picture, or a file attachment: drawn by the page layout.
    Layout,
    /// A shape.
    Shape,
    /// An ink stroke.
    Stroke,
}

/// One object to order: its kind and the id the `z` list names it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZEntry<'a> {
    pub kind: ZKind,
    pub id: &'a str,
}

/// The paint order, back to front, as indexes into `items`. `items` must be in default order
/// (see the module docs); `z` is the stored list. Every index appears exactly once.
pub fn paint_order(z: &[String], items: &[ZEntry<'_>]) -> Vec<usize> {
    // Where each id sits in the list; an id listed twice serves two objects with that id.
    let mut slots: HashMap<&str, std::collections::VecDeque<usize>> = HashMap::new();
    for (at, id) in z.iter().enumerate() {
        slots.entry(id.as_str()).or_default().push_back(at);
    }
    let mut keys: Vec<Option<usize>> = items
        .iter()
        .map(|item| slots.get_mut(item.id).and_then(|q| q.pop_front()))
        .collect();
    // Shapes and strokes take the places `z` gave their kind, in list order.
    for kind in [ZKind::Shape, ZKind::Stroke] {
        let own: Vec<usize> = (0..items.len())
            .filter(|i| items.get(*i).is_some_and(|e| e.kind == kind))
            .filter(|i| keys.get(*i).copied().flatten().is_some())
            .collect();
        let mut places: Vec<usize> = own
            .iter()
            .filter_map(|i| keys.get(*i).copied().flatten())
            .collect();
        places.sort_unstable();
        for (i, place) in own.iter().zip(places) {
            if let Some(slot) = keys.get_mut(*i) {
                *slot = Some(place);
            }
        }
    }
    let mut placed: Vec<(usize, usize)> = Vec::new();
    let mut loose: Vec<usize> = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        match key {
            Some(place) => placed.push((*place, index)),
            None => loose.push(index),
        }
    }
    placed.sort_unstable();
    placed
        .into_iter()
        .map(|(_, index)| index)
        .chain(loose)
        .collect()
}

/// True when `order` (indexes into `items`) is the default order, so no `z` needs saving.
pub fn is_default(order: &[usize]) -> bool {
    order.iter().enumerate().all(|(at, index)| at == *index)
}

/// A rough count of how many times the kinds change along `order`: the number of separate
/// paint runs a front end needs.
pub fn run_count(items: &[ZEntry<'_>], order: &[usize]) -> usize {
    let mut runs = 0;
    let mut last: Option<ZKind> = None;
    for index in order {
        let Some(kind) = items.get(*index).map(|e| e.kind) else {
            continue;
        };
        if last != Some(kind) {
            runs += 1;
            last = Some(kind);
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: ZKind, id: &str) -> ZEntry<'_> {
        ZEntry { kind, id }
    }

    fn z(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }

    fn page() -> Vec<ZEntry<'static>> {
        vec![
            entry(ZKind::Layout, "c1"),
            entry(ZKind::Layout, "i1"),
            entry(ZKind::Shape, "sh1"),
            entry(ZKind::Shape, "sh2"),
            entry(ZKind::Stroke, "s1"),
            entry(ZKind::Stroke, "s2"),
        ]
    }

    #[test]
    fn no_list_keeps_the_default_order() {
        let items = page();
        let order = paint_order(&[], &items);
        assert_eq!(order, [0, 1, 2, 3, 4, 5]);
        assert!(is_default(&order));
        assert_eq!(run_count(&items, &order), 3);
    }

    #[test]
    fn a_list_interleaves_the_kinds() {
        let items = page();
        let order = paint_order(&z(&["s1", "c1", "sh1", "i1", "sh2", "s2"]), &items);
        let ids: Vec<&str> = order.iter().map(|i| items[*i].id).collect();
        assert_eq!(ids, ["s1", "c1", "sh1", "i1", "sh2", "s2"]);
        assert_eq!(run_count(&items, &order), 6);
        assert!(!is_default(&order));
    }

    #[test]
    fn objects_missing_from_the_list_paint_on_top_in_default_order() {
        let items = page();
        let order = paint_order(&z(&["s1", "c1"]), &items);
        let ids: Vec<&str> = order.iter().map(|i| items[*i].id).collect();
        assert_eq!(ids, ["s1", "c1", "i1", "sh1", "sh2", "s2"]);
    }

    #[test]
    fn unknown_and_repeated_ids_are_ignored() {
        let items = page();
        let order = paint_order(&z(&["nope", "c1", "c1", "s2", "sh2"]), &items);
        let ids: Vec<&str> = order.iter().map(|i| items[*i].id).collect();
        // The second "c1" has no second object; the shapes and strokes that are listed keep
        // their list order among themselves (sh1 is missing, so it is on top).
        assert_eq!(ids, ["c1", "s2", "sh2", "i1", "sh1", "s1"]);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_list_cannot_reverse_strokes_against_the_ink_list() {
        // The list says s2 is under s1, but the ink list has s1 first: the places are handed
        // out in list order.
        let items = page();
        let order = paint_order(&z(&["s2", "c1", "s1"]), &items);
        let ids: Vec<&str> = order.iter().map(|i| items[*i].id).collect();
        let s1 = ids.iter().position(|id| *id == "s1");
        let s2 = ids.iter().position(|id| *id == "s2");
        assert!(s1 < s2, "{ids:?}");
        assert_eq!(ids.first(), Some(&"s1"));
    }

    #[test]
    fn ids_shared_by_two_kinds_are_given_out_in_order() {
        let items = vec![
            entry(ZKind::Shape, "x1"),
            entry(ZKind::Stroke, "x1"),
            entry(ZKind::Stroke, "x2"),
        ];
        let order = paint_order(&z(&["x2", "x1", "x1"]), &items);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [0, 1, 2]);
        // The stroke x2 was listed first, but it is the second stroke in the ink list, so the
        // first stroke (x1) takes the earlier place.
        assert_eq!(order.first(), Some(&1));
    }

    #[test]
    fn a_huge_list_is_bounded_work() {
        let items: Vec<ZEntry<'static>> = Vec::new();
        let big: Vec<String> = (0..50_000).map(|i| format!("s{i}")).collect();
        assert!(paint_order(&big, &items).is_empty());
    }
}
