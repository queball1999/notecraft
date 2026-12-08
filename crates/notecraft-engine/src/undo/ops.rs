//! Reversible operations on the session. Each has an exact [`Op::inverse`], so undo applies
//! the inverses of a step in reverse order and redo applies the step again.

use std::sync::Arc;

use notecraft_core::{InkPoint, Shape, Stroke};
use notecraft_model::section::MAX_GROUP_DEPTH;
use notecraft_model::{Container, PlacedObject};
use notecraft_model::{Section, SectionNode};

use crate::session::Session;

use super::fsops::FsOp;
use super::onenote::Action;
use crate::view::PageStyle;

/// One reversible change to the document.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// Put a stroke into a page's ink at `index` in paint order.
    InsertStroke {
        page: String,
        index: usize,
        stroke: Stroke,
    },
    /// Take the stroke at `index` out of a page's ink. `stroke` is kept to put it back.
    DeleteStroke {
        page: String,
        index: usize,
        stroke: Stroke,
    },
    /// Change the shape at `index` in a page's paint order from `before` to `after`: `None`
    /// before is an insert, `None` after is a delete, both set is a change in place (same id).
    EditShape {
        page: String,
        index: usize,
        before: Option<Shape>,
        after: Option<Shape>,
    },
    /// Replace `removed` at byte offset `at` of a page's markdown source with `inserted`.
    /// Typing is an insertion (`removed` empty); deleting is a removal (`inserted` empty).
    /// Both texts are kept, so the inverse swaps them.
    ReplaceText {
        page: String,
        at: usize,
        removed: String,
        inserted: String,
    },
    /// Change a container's geometry from `before` to `after`; `None` means "in the flow
    /// layout with no geometry of its own".
    SetContainer {
        page: String,
        id: String,
        before: Option<Container>,
        after: Option<Container>,
    },
    /// Change the places of a page's pictures and file attachments from `before` to `after`
    /// (docs/markdown.md section 3.4). The text of the page is not touched.
    SetObjects {
        page: String,
        before: Vec<PlacedObject>,
        after: Vec<PlacedObject>,
    },
    /// Change a page's `z` list (the paint order across ink, shapes, pictures, files, and
    /// containers, docs/markdown.md section 3.4) from `before` to `after`.
    SetZ {
        page: String,
        before: Vec<String>,
        after: Vec<String>,
    },
    /// Change a page's style (rule lines, background color, paper size) from `before` to
    /// `after`.
    SetPageStyle {
        page: String,
        before: PageStyle,
        after: PageStyle,
    },
    /// Replace the whole page file as the session holds it (text, canvas block with its ink,
    /// container places, objects, and style) with `after`. `before` is the file text now. Page
    /// versions use it to restore an earlier version as one step (build_plan/05 PR 3.5); the
    /// inverse swaps the two.
    SetPageFile {
        page: String,
        before: String,
        after: String,
    },
    /// Move a page to another spot in a notebook: another section, or another place in the
    /// same one. A notebook-level change: it goes in a [`crate::undo::Scope::Notebook`]
    /// transaction. Structure editing (PR 1.13) builds on it.
    MovePage {
        notebook: String,
        page: String,
        /// Where the page is before the move.
        from: Place,
        /// Where it goes. `to.index` counts the section's pages with the page already taken
        /// out of `from`, and may be at most that count (the move is refused otherwise).
        to: Place,
    },
    /// A change to the files of a notebook: create, move, rewrite a settings file, or take a
    /// notebook out of the list. Structure editing (PR 1.13) builds on it; see
    /// [`FsOp`].
    Fs(FsOp),
    /// A change to the page and section tree of a notebook stored in OneNote format: `run` is
    /// what applying this operation does, `back` what its inverse does (docs/onenote-write.md
    /// section 23). Both rewrite the `.one` and `.onetoc2` files the way the change itself did.
    OneNote { run: Action, back: Action },
}

impl Op {
    /// The page whose content (text, ink, container places, objects, or style) this op
    /// changes, or `None` for a structure change (moving a page, notebook files).
    pub(crate) fn content_page(&self) -> Option<&str> {
        match self {
            Self::InsertStroke { page, .. }
            | Self::DeleteStroke { page, .. }
            | Self::EditShape { page, .. }
            | Self::ReplaceText { page, .. }
            | Self::SetContainer { page, .. }
            | Self::SetObjects { page, .. }
            | Self::SetZ { page, .. }
            | Self::SetPageFile { page, .. }
            | Self::SetPageStyle { page, .. } => Some(page),
            Self::MovePage { .. } | Self::Fs(_) | Self::OneNote { .. } => None,
        }
    }
}

/// A spot in a notebook's page lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub section: String,
    pub index: usize,
}

/// The section `id` in `nodes`, looking through section groups to a bounded depth.
fn section_mut<'a>(
    nodes: &'a mut [SectionNode],
    id: &str,
    depth: usize,
) -> Option<&'a mut Section> {
    if depth > MAX_GROUP_DEPTH {
        return None;
    }
    for node in nodes {
        match node {
            SectionNode::Section(section) if section.id == id => return Some(section),
            SectionNode::Section(_) => {}
            SectionNode::Group(group) => {
                if let Some(found) = section_mut(&mut group.children, id, depth + 1) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// Take page `page` out of `from` and put it at `to`. False, changing nothing, when the
/// notebook, either section, or the page is not where the move says.
fn move_page(session: &mut Session, notebook: &str, page: &str, from: &Place, to: &Place) -> bool {
    let Some(nb) = session
        .notebooks_mut()
        .iter_mut()
        .find(|nb| nb.id == notebook)
    else {
        return false;
    };
    if nb.section(&to.section).is_none() {
        return false;
    }
    let taken = {
        let Some(source) = section_mut(&mut nb.sections, &from.section, 0) else {
            return false;
        };
        if source.pages.get(from.index).map(|p| p.id.as_str()) != Some(page) {
            return false;
        }
        source.pages.remove(from.index)
    };
    let placed = section_mut(&mut nb.sections, &to.section, 0).is_some_and(|target| {
        // An index past the end is refused, not clamped: the inverse must land exactly where
        // the page came from.
        let fits = to.index <= target.pages.len();
        if fits {
            target.pages.insert(to.index, taken.clone());
        }
        fits
    });
    if placed {
        return true;
    }
    // Put the page back where it was rather than lose it.
    if let Some(source) = section_mut(&mut nb.sections, &from.section, 0) {
        let at = from.index.min(source.pages.len());
        source.pages.insert(at, taken);
    }
    false
}

impl Op {
    /// The operation that reverses this one.
    pub fn inverse(&self) -> Op {
        match self {
            Op::InsertStroke {
                page,
                index,
                stroke,
            } => Op::DeleteStroke {
                page: page.clone(),
                index: *index,
                stroke: stroke.clone(),
            },
            Op::DeleteStroke {
                page,
                index,
                stroke,
            } => Op::InsertStroke {
                page: page.clone(),
                index: *index,
                stroke: stroke.clone(),
            },
            Op::EditShape {
                page,
                index,
                before,
                after,
            } => Op::EditShape {
                page: page.clone(),
                index: *index,
                before: after.clone(),
                after: before.clone(),
            },
            Op::ReplaceText {
                page,
                at,
                removed,
                inserted,
            } => Op::ReplaceText {
                page: page.clone(),
                at: *at,
                removed: inserted.clone(),
                inserted: removed.clone(),
            },
            Op::SetContainer {
                page,
                id,
                before,
                after,
            } => Op::SetContainer {
                page: page.clone(),
                id: id.clone(),
                before: after.clone(),
                after: before.clone(),
            },
            Op::SetObjects {
                page,
                before,
                after,
            } => Op::SetObjects {
                page: page.clone(),
                before: after.clone(),
                after: before.clone(),
            },
            Op::SetZ {
                page,
                before,
                after,
            } => Op::SetZ {
                page: page.clone(),
                before: after.clone(),
                after: before.clone(),
            },
            Op::SetPageStyle {
                page,
                before,
                after,
            } => Op::SetPageStyle {
                page: page.clone(),
                before: *after,
                after: *before,
            },
            Op::SetPageFile {
                page,
                before,
                after,
            } => Op::SetPageFile {
                page: page.clone(),
                before: after.clone(),
                after: before.clone(),
            },
            Op::MovePage {
                notebook,
                page,
                from,
                to,
            } => Op::MovePage {
                notebook: notebook.clone(),
                page: page.clone(),
                from: to.clone(),
                to: from.clone(),
            },
            Op::Fs(op) => Op::Fs(op.inverse()),
            Op::OneNote { run, back } => Op::OneNote {
                run: back.clone(),
                back: run.clone(),
            },
        }
    }

    /// True for a text edit of page `page_id`.
    pub(crate) fn is_text_edit_of(&self, page_id: &str) -> bool {
        matches!(self, Op::ReplaceText { page, .. } if page == page_id)
    }

    /// Move the text offset of a [`Op::ReplaceText`] on page `page_id` with `shift`, after a
    /// save changed the page text around it.
    pub(crate) fn shift_text(&mut self, page_id: &str, shift: &dyn Fn(usize) -> usize) {
        if let Op::ReplaceText { page, at, .. } = self {
            if page == page_id {
                *at = shift(*at);
            }
        }
    }

    /// Point ids this operation names at their new values. `map` gives the new id for an old
    /// one, or `None` to keep it. Used when a rename or move changes the ids of pages.
    pub(crate) fn rekey(&mut self, map: &dyn Fn(&str) -> Option<String>) {
        let change = |id: &mut String| {
            if let Some(new) = map(id) {
                *id = new;
            }
        };
        match self {
            Op::InsertStroke { page, .. }
            | Op::DeleteStroke { page, .. }
            | Op::EditShape { page, .. }
            | Op::ReplaceText { page, .. }
            | Op::SetContainer { page, .. }
            | Op::SetObjects { page, .. }
            | Op::SetZ { page, .. }
            | Op::SetPageFile { page, .. }
            | Op::SetPageStyle { page, .. } => change(page),
            Op::MovePage { page, from, to, .. } => {
                change(page);
                change(&mut from.section);
                change(&mut to.section);
            }
            Op::Fs(_) => {}
            Op::OneNote { run, back } => {
                run.rekey(map);
                back.rekey(map);
            }
        }
    }

    /// A rough size in memory, for the history cap.
    pub fn bytes(&self) -> usize {
        const BASE: usize = 64;
        match self {
            Op::InsertStroke { page, stroke, .. } | Op::DeleteStroke { page, stroke, .. } => {
                BASE + page.len() + stroke.id.len() + stroke.points.len() * size_of::<InkPoint>()
            }
            Op::EditShape {
                page,
                before,
                after,
                ..
            } => {
                let one =
                    |s: &Option<Shape>| s.as_ref().map_or(0, |s| size_of::<Shape>() + s.id.len());
                BASE + page.len() + one(before) + one(after)
            }
            Op::ReplaceText {
                page,
                removed,
                inserted,
                ..
            } => BASE + page.len() + removed.len() + inserted.len(),
            Op::SetContainer { page, id, .. } => {
                BASE + page.len() + id.len() * 3 + size_of::<Container>() * 2
            }
            Op::SetObjects {
                page,
                before,
                after,
            } => {
                let list = |objects: &[PlacedObject]| {
                    objects
                        .iter()
                        .map(|o| size_of::<PlacedObject>() + o.id.len() + o.src.len())
                        .sum::<usize>()
                };
                BASE + page.len() + list(before) + list(after)
            }
            Op::SetZ {
                page,
                before,
                after,
            } => {
                let list = |z: &[String]| {
                    z.iter()
                        .map(|id| size_of::<String>() + id.len())
                        .sum::<usize>()
                };
                BASE + page.len() + list(before) + list(after)
            }
            Op::SetPageStyle { page, .. } => BASE + page.len() + size_of::<PageStyle>() * 2,
            Op::SetPageFile {
                page,
                before,
                after,
            } => BASE + page.len() + before.len() + after.len(),
            Op::MovePage {
                notebook,
                page,
                from,
                to,
            } => BASE + notebook.len() + page.len() + from.section.len() + to.section.len(),
            Op::Fs(op) => op.bytes(),
            Op::OneNote { run, back } => run.bytes() + back.bytes(),
        }
    }

    /// Apply the operation. Returns false, changing nothing, when it does not fit the
    /// document as it is now.
    pub(crate) fn apply(&self, session: &mut Session) -> bool {
        let applied = self.apply_to_document(session);
        if applied {
            // Page text, strokes, container positions, and the page style (frontmatter keys)
            // are saved with the page, so a change to any is an unsaved edit (PR 1.7).
            // Structure changes are not page text.
            if let Op::InsertStroke { page, .. }
            | Op::DeleteStroke { page, .. }
            | Op::EditShape { page, .. }
            | Op::ReplaceText { page, .. }
            | Op::SetContainer { page, .. }
            | Op::SetObjects { page, .. }
            | Op::SetZ { page, .. }
            | Op::SetPageFile { page, .. }
            | Op::SetPageStyle { page, .. } = self
            {
                session.mark_page_dirty(page);
            }
        }
        applied
    }

    fn apply_to_document(&self, session: &mut Session) -> bool {
        match self {
            Op::InsertStroke {
                page,
                index,
                stroke,
            } => {
                let layers = &mut session.ink_mut().layers;
                let mut layer = layers.remove(page).unwrap_or_default();
                let added = Arc::make_mut(&mut layer).insert(*index, stroke.clone());
                if !layer.is_empty() {
                    layers.insert(page.clone(), layer);
                }
                added
            }
            Op::DeleteStroke {
                page,
                index,
                stroke,
            } => {
                let layers = &mut session.ink_mut().layers;
                let Some(layer) = layers.get_mut(page) else {
                    return false;
                };
                let fits = layer
                    .strokes()
                    .get(*index)
                    .is_some_and(|s| s.id == stroke.id);
                if !fits {
                    return false;
                }
                Arc::make_mut(layer).remove(&stroke.id);
                if layer.is_empty() {
                    layers.remove(page);
                }
                true
            }
            Op::EditShape {
                page,
                index,
                before,
                after,
            } => session.apply_shape_edit(page, *index, before.as_ref(), after.as_ref()),
            Op::ReplaceText {
                page,
                at,
                removed,
                inserted,
            } => {
                let text = session.page_text(page).unwrap_or_default();
                let end = at.saturating_add(removed.len());
                // `get` is None past the end or off a character boundary, so a stale offset
                // is refused instead of panicking.
                if text.get(*at..end) != Some(removed.as_str()) {
                    return false;
                }
                let (Some(head), Some(tail)) = (text.get(..*at), text.get(end..)) else {
                    return false;
                };
                let mut next = String::with_capacity(head.len() + inserted.len() + tail.len());
                next.push_str(head);
                next.push_str(inserted);
                next.push_str(tail);
                session.replace_page_text(page, next);
                true
            }
            Op::SetContainer {
                page,
                id,
                before,
                after,
            } => {
                if session.stored_container(page, id) != *before {
                    return false;
                }
                session.put_container(page, id, after.clone());
                true
            }
            Op::SetObjects {
                page,
                before,
                after,
            } => {
                if session.page_objects(page) != before.as_slice() {
                    return false;
                }
                session.put_objects(page, after.clone());
                true
            }
            Op::SetZ {
                page,
                before,
                after,
            } => {
                if session.page_z(page) != before.as_slice() {
                    return false;
                }
                session.put_z(page, after.clone());
                true
            }
            Op::SetPageStyle {
                page,
                before,
                after,
            } => {
                if session.style_of(page) != *before {
                    return false;
                }
                session.set_style_of(page, *after);
                true
            }
            Op::SetPageFile { page, after, .. } => {
                // The page must be loaded. Its text may differ from `before` in the stamps a
                // save added meanwhile, so it is not compared.
                if session.page_text(page).is_none() {
                    return false;
                }
                session.load_page_file(page, after);
                true
            }
            Op::MovePage {
                notebook,
                page,
                from,
                to,
            } => move_page(session, notebook, page, from, to),
            Op::Fs(op) => op.apply(session),
            Op::OneNote { run, .. } => session.run_onenote_action(run),
        }
    }
}

/// The longest run of typing one step may grow to, in bytes.
const MAX_TYPING_RUN: usize = 512;

/// Extend the typing step `prev` with `next` when they run together: the same page, and
/// either the next characters typed right after the last ones, or deletes that continue the
/// last delete (Backspace or Delete). A word boundary starts a new step: text typed after
/// whitespace that was itself typed, so one step is a word and the space after it. Returns
/// false, changing nothing, when they do not run together; the caller then starts a new step.
pub(crate) fn coalesce_typing(prev: &mut [Op], next: &[Op]) -> bool {
    let (
        [Op::ReplaceText {
            page,
            at,
            removed,
            inserted,
        }],
        [Op::ReplaceText {
            page: next_page,
            at: next_at,
            removed: next_removed,
            inserted: next_inserted,
        }],
    ) = (&mut *prev, next)
    else {
        return false;
    };
    if page != next_page {
        return false;
    }
    let typed_on = removed.is_empty() && next_removed.is_empty();
    let deleted_on = inserted.is_empty() && next_inserted.is_empty();
    if typed_on {
        let continues = *next_at == at.saturating_add(inserted.len());
        let ends_word = inserted
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace);
        let starts_word = next_inserted
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace());
        let fits = inserted.len() + next_inserted.len() <= MAX_TYPING_RUN;
        if continues && !(ends_word && starts_word) && fits {
            inserted.push_str(next_inserted);
            return true;
        }
    } else if deleted_on && removed.len() + next_removed.len() <= MAX_TYPING_RUN {
        if next_at.saturating_add(next_removed.len()) == *at {
            // Backspace: the new deletion sits just before the last one.
            *at = *next_at;
            removed.insert_str(0, next_removed);
            return true;
        }
        if next_at == at {
            // Delete: the next characters after the same spot.
            removed.push_str(next_removed);
            return true;
        }
    }
    false
}

/// Apply `ops` in order. If one does not fit, reverse the ones already applied and return
/// false.
pub(crate) fn apply_all<'a>(session: &mut Session, ops: impl IntoIterator<Item = &'a Op>) -> bool {
    let mut applied: Vec<&Op> = Vec::new();
    for op in ops {
        if op.apply(session) {
            applied.push(op);
        } else {
            for done in applied.iter().rev() {
                // Reversing an operation that just applied cannot fail; if it somehow does,
                // there is nothing better to do.
                let _ = done.inverse().apply(session);
            }
            return false;
        }
    }
    true
}
