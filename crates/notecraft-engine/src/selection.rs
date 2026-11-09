//! The selection of page objects (PR 3.3, docs/architecture.md section 10.4): ink strokes,
//! shapes, pictures, file attachments, and note containers chosen with the lasso, a rectangle,
//! or a click. The selection is session state, not an undo step. The commands that act on it
//! (`select.move`, `select.delete`, the Draw tab's color and width, the Arrange commands)
//! each record one undo step.

use notecraft_core::Aabb;
use notecraft_model::ObjectKind;

/// Most objects one selection holds.
pub const MAX_SELECTED: usize = 20_000;

/// One selectable object, named the way the page names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ObjectRef {
    /// An ink stroke, by id.
    Stroke(String),
    /// A shape, by id.
    Shape(String),
    /// The `nth` picture with link `src` (docs/markdown.md section 3.4).
    Picture { src: String, nth: usize },
    /// The `nth` file attachment with link `src`.
    File { src: String, nth: usize },
    /// A note container, by id.
    Container(String),
}

impl ObjectRef {
    /// The object kind word used in command arguments and results.
    pub fn kind_word(&self) -> &'static str {
        match self {
            Self::Stroke(_) => "stroke",
            Self::Shape(_) => "shape",
            Self::Picture { .. } => "picture",
            Self::File { .. } => "file",
            Self::Container(_) => "container",
        }
    }

    /// The picture or file this names, as the model names it.
    pub fn placed(&self) -> Option<(ObjectKind, &str, usize)> {
        match self {
            Self::Picture { src, nth } => Some((ObjectKind::Picture, src, *nth)),
            Self::File { src, nth } => Some((ObjectKind::File, src, *nth)),
            _ => None,
        }
    }

    /// True for the kinds whose size only the layout knows (pictures, files, containers).
    pub fn is_layout(&self) -> bool {
        !matches!(self, Self::Stroke(_) | Self::Shape(_))
    }
}

/// An object whose box the front end measured from its layout.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutBox {
    pub object: ObjectRef,
    pub rect: Aabb,
}

/// The selected objects of one page, in the order they were picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectSelection {
    page: Option<String>,
    items: Vec<ObjectRef>,
}

impl ObjectSelection {
    /// The page the selection belongs to.
    pub fn page(&self) -> Option<&str> {
        self.page.as_deref()
    }

    /// The selected objects, whether or not they still exist.
    pub fn items(&self) -> &[ObjectRef] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Make `items` (without repeats, at most [`MAX_SELECTED`]) the selection of `page`. With
    /// `add`, they join what is selected on that page. Returns true when the selection changed.
    pub(crate) fn set(&mut self, page: &str, items: Vec<ObjectRef>, add: bool) -> bool {
        let before = self.clone();
        let mut next: Vec<ObjectRef> = if add && self.page.as_deref() == Some(page) {
            std::mem::take(&mut self.items)
        } else {
            Vec::new()
        };
        for item in items {
            if next.len() >= MAX_SELECTED {
                break;
            }
            if !next.contains(&item) {
                next.push(item);
            }
        }
        self.page = (!next.is_empty()).then(|| page.to_owned());
        self.items = next;
        *self != before
    }

    /// Select nothing. Returns true when something was selected.
    pub(crate) fn clear(&mut self) -> bool {
        let had = !self.items.is_empty();
        self.page = None;
        self.items.clear();
        had
    }
}

/// How the Arrange commands move the selected objects in paint order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    ToFront,
    Forward,
    Backward,
    ToBack,
}

/// The paint order after arranging: entry `k` of the result is the old index of the object
/// that ends up at position `k` (0 is the back). `selected[i]` says whether object `i` is
/// selected. Selected objects keep their order among themselves; Forward and Backward move
/// each selected object one place past a neighbor that is not selected.
pub fn arranged(selected: &[bool], how: Arrange) -> Vec<usize> {
    let n = selected.len();
    let mut order: Vec<usize> = (0..n).collect();
    let is_sel = |index: usize| selected.get(index).copied().unwrap_or(false);
    match how {
        Arrange::ToFront => {
            order = (0..n)
                .filter(|i| !is_sel(*i))
                .chain((0..n).filter(|i| is_sel(*i)))
                .collect();
        }
        Arrange::ToBack => {
            order = (0..n)
                .filter(|i| is_sel(*i))
                .chain((0..n).filter(|i| !is_sel(*i)))
                .collect();
        }
        Arrange::Forward => {
            for k in (0..n.saturating_sub(1)).rev() {
                if let (Some(&a), Some(&b)) = (order.get(k), order.get(k + 1)) {
                    if is_sel(a) && !is_sel(b) {
                        order.swap(k, k + 1);
                    }
                }
            }
        }
        Arrange::Backward => {
            for k in 1..n {
                if let (Some(&a), Some(&b)) = (order.get(k - 1), order.get(k)) {
                    if is_sel(b) && !is_sel(a) {
                        order.swap(k - 1, k);
                    }
                }
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(n: usize, picked: &[usize]) -> Vec<bool> {
        (0..n).map(|i| picked.contains(&i)).collect()
    }

    #[test]
    fn to_front_and_to_back_keep_the_order_of_the_selected() {
        let s = flags(6, &[1, 3]);
        assert_eq!(arranged(&s, Arrange::ToFront), [0, 2, 4, 5, 1, 3]);
        assert_eq!(arranged(&s, Arrange::ToBack), [1, 3, 0, 2, 4, 5]);
    }

    #[test]
    fn forward_and_backward_pass_one_neighbor() {
        let s = flags(5, &[1]);
        assert_eq!(arranged(&s, Arrange::Forward), [0, 2, 1, 3, 4]);
        assert_eq!(arranged(&s, Arrange::Backward), [1, 0, 2, 3, 4]);
        // Two selected objects side by side move together.
        let s = flags(5, &[1, 2]);
        assert_eq!(arranged(&s, Arrange::Forward), [0, 3, 1, 2, 4]);
        assert_eq!(arranged(&s, Arrange::Backward), [1, 2, 0, 3, 4]);
    }

    #[test]
    fn the_ends_do_not_move_further() {
        let top = flags(3, &[2]);
        assert_eq!(arranged(&top, Arrange::Forward), [0, 1, 2]);
        assert_eq!(arranged(&top, Arrange::ToFront), [0, 1, 2]);
        let bottom = flags(3, &[0]);
        assert_eq!(arranged(&bottom, Arrange::Backward), [0, 1, 2]);
        assert_eq!(arranged(&bottom, Arrange::ToBack), [0, 1, 2]);
        // Everything selected changes nothing; nothing selected changes nothing.
        assert_eq!(arranged(&flags(3, &[0, 1, 2]), Arrange::Forward), [0, 1, 2]);
        assert_eq!(arranged(&flags(3, &[]), Arrange::ToFront), [0, 1, 2]);
        assert!(arranged(&[], Arrange::Forward).is_empty());
    }

    #[test]
    fn a_selection_replaces_adds_and_clears() {
        let mut sel = ObjectSelection::default();
        let stroke = |id: &str| ObjectRef::Stroke(id.into());
        assert!(sel.set("p", vec![stroke("s1"), stroke("s2"), stroke("s1")], false));
        assert_eq!(sel.items().len(), 2, "repeats are dropped");
        assert!(sel.set("p", vec![stroke("s3")], true));
        assert_eq!(sel.items().len(), 3);
        assert!(!sel.set("p", vec![stroke("s3")], true), "no change");
        // Another page does not add to this one.
        assert!(sel.set("q", vec![stroke("s9")], true));
        assert_eq!(sel.items(), [stroke("s9")]);
        assert_eq!(sel.page(), Some("q"));
        assert!(sel.clear());
        assert!(!sel.clear());
        assert!(sel.page().is_none());
        assert!(!sel.set("p", vec![], false));
    }
}
