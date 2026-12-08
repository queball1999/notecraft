//! Undo steps for structure changes in a notebook stored in OneNote format (docs/onenote-write.md
//! section 23).
//!
//! A change of the page or section tree in such a notebook is made by the engine writing the
//! section and table-of-contents files itself, so its step cannot be a list of small text
//! edits. A step is a pair of [`Action`]s instead: what to do to redo it and what to do to undo
//! it. Both are plain data (ids, names, and positions), and both are done by the same engine
//! calls the forward change was made with, so Undo and Redo rewrite the `.one` and `.onetoc2`
//! files exactly as the first change did. Deleting goes to the NoteCraft Recycle Bin and
//! restoring takes the newest matching item out of it, so undoing a delete (and redoing a
//! create) brings back the pages with their OneNote identity.

use notecraft_storage::trash::TrashKind;

/// An item in the Recycle Bin, by what it was (the newest one that matches is used).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinKey {
    pub kind: TrashKind,
    /// Where it was, relative to the notebook: `<section path>/<title>.md` for a page, the
    /// path of a section or group.
    pub original: String,
}

/// What a color change does to the section file itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileColor {
    /// Leave the file as it is, byte for byte (only the table of contents changes).
    Leave,
    /// Write the color (or, with `None`, none) into the file.
    Set(Option<u32>),
    /// Put exactly these bytes in the file (what it held before or after the change), so an undo
    /// gives back the same file.
    Bytes(Vec<u8>),
}

/// Largest section file kept in an undo step for a color change, in bytes.
pub const MAX_KEPT_FILE: u64 = 8 * 1024 * 1024;

/// One change to the tree of a notebook stored in OneNote format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Delete a page to the Recycle Bin. `block` is how many pages go (the page and its
    /// subpages when they are folded away).
    DeletePage {
        page: String,
        block: usize,
    },
    /// Put pages back from the Recycle Bin. `ids` are the ids they had (and get again).
    RestorePages {
        items: Vec<BinKey>,
        ids: Vec<String>,
    },
    RenamePage {
        page: String,
        title: String,
    },
    /// Move a page (with its subpages) to `index` of `section`. `becomes` is the id the page
    /// has afterwards, `level` the level it has there (a move can change it).
    MovePage {
        page: String,
        section: String,
        index: usize,
        becomes: String,
        level: u8,
    },
    /// Set the level of each page named (in this order, which keeps every level valid).
    SetLevels {
        levels: Vec<(String, u8)>,
    },
    /// Delete a section or group to the Recycle Bin.
    DeleteNode {
        id: String,
    },
    /// Put a section or group back from the Recycle Bin. `colors` are the tab colors of the
    /// sections in it (by id), which the bin does not keep and which are set again.
    RestoreNode {
        item: BinKey,
        id: String,
        colors: Vec<(String, u32)>,
    },
    RenameNode {
        id: String,
        name: String,
        becomes: String,
    },
    /// Set the tab color of a section. `file` is what the section file itself holds: `None`
    /// leaves the file alone, `Some(None)` takes the color out of it, `Some(Some(c))` writes it
    /// (so an undo puts the file back exactly).
    SetColor {
        id: String,
        color: u32,
        file: FileColor,
    },
    MoveNode {
        id: String,
        parent: Option<String>,
        index: usize,
        becomes: String,
    },
    /// Set (or, with `None`, clear) the default template of a section.
    DefaultTemplate {
        section: String,
        template: Option<String>,
    },
}

impl Action {
    /// Point the ids this action names at their new values (`map` gives the new id for an old
    /// one, or `None` to keep it).
    pub(crate) fn rekey(&mut self, map: &dyn Fn(&str) -> Option<String>) {
        let change = |id: &mut String| {
            if let Some(new) = map(id) {
                *id = new;
            }
        };
        match self {
            Action::DeletePage { page, .. } | Action::RenamePage { page, .. } => change(page),
            Action::SetLevels { levels } => levels.iter_mut().for_each(|(page, _)| change(page)),
            Action::RestorePages { ids, .. } => ids.iter_mut().for_each(change),
            Action::MovePage {
                page,
                section,
                becomes,
                ..
            } => {
                change(page);
                change(section);
                change(becomes);
            }
            Action::DeleteNode { id } | Action::SetColor { id, .. } => change(id),
            Action::RestoreNode { id, colors, .. } => {
                change(id);
                colors.iter_mut().for_each(|(id, _)| change(id));
            }
            Action::RenameNode { id, becomes, .. } => {
                change(id);
                change(becomes);
            }
            Action::MoveNode {
                id,
                parent,
                becomes,
                ..
            } => {
                change(id);
                change(becomes);
                if let Some(parent) = parent {
                    change(parent);
                }
            }
            Action::DefaultTemplate { section, .. } => change(section),
        }
    }

    /// A rough size in memory, for the history cap.
    pub(crate) fn bytes(&self) -> usize {
        const BASE: usize = 48;
        BASE + match self {
            Action::DeletePage { page, .. } | Action::RenamePage { page, .. } => page.len() + 16,
            Action::SetLevels { levels } => levels.iter().map(|(p, _)| p.len() + 8).sum(),
            Action::RestorePages { items, ids } => {
                items.iter().map(|i| i.original.len() + 16).sum::<usize>()
                    + ids.iter().map(String::len).sum::<usize>()
            }
            Action::MovePage {
                page,
                section,
                becomes,
                ..
            } => page.len() + section.len() + becomes.len(),
            Action::DeleteNode { id } => id.len(),
            Action::SetColor { id, file, .. } => {
                id.len()
                    + match file {
                        FileColor::Bytes(bytes) => bytes.len(),
                        _ => 0,
                    }
            }
            Action::RestoreNode { item, id, colors } => {
                item.original.len()
                    + id.len()
                    + colors.iter().map(|(i, _)| i.len() + 4).sum::<usize>()
            }
            Action::RenameNode { id, name, becomes } => id.len() + name.len() + becomes.len(),
            Action::MoveNode {
                id,
                parent,
                becomes,
                ..
            } => id.len() + becomes.len() + parent.as_ref().map_or(0, String::len),
            Action::DefaultTemplate { section, template } => {
                section.len() + template.as_ref().map_or(0, String::len)
            }
        }
    }
}
