//! The Notebook Recycle Bin (ST-09, build_plan/05 PR 3.5): listing the deleted pages and
//! sections of a notebook, putting one back, deleting one for good, emptying the bin, and the
//! purge of items older than 60 days when a notebook opens.
//!
//! Deleting already moves an item to `.notecraft/trash/<seconds>-<n>/<name>` with an
//! `origin.toml` (PR 1.13, `Plan::trash`). Restore is the same kind of step run the other way:
//! a [`FsOp::Move`] out of the trash, a [`FsOp::WriteText`] that removes the `origin.toml`, and
//! a rewrite of the order file, in one transaction, so it is one undo step and Undo puts the
//! item back in the bin with its note. Delete permanently, Empty Recycle Bin, and the 60 day
//! purge remove files for good, so they are not undoable; a history step that needs a purged
//! item fails to apply and is dropped like any stale step.
//!
//! An item goes back to where it was: a page into its old section at its old position and
//! level, a section into its old group (or the notebook). If that place is gone, or the name is
//! taken, the page goes to the end of the section shown and the section to the top level, and
//! a taken name gets a number.

use notecraft_i18n::t as tr;
use notecraft_model::SectionNode;
use notecraft_storage::paths::unique_file_name;
use notecraft_storage::structure::{read_text, TRASH_DIR};
use notecraft_storage::trash::{
    empty_trash, list_trash, purge_older_than, purge_slot, TrashItem, TrashKind, KEEP_DAYS,
};

use super::{
    fail, find_node, insert_block, join, listings, names_of, names_on_disk, unique_dir_name,
    EditError, Plan,
};
use crate::panes::Pane;
use crate::session::Session;
use crate::undo::{Scope, Transaction};

/// What a restore did, for the message shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restored {
    /// Where the item is now, relative to the notebook.
    pub path: String,
    /// The id of the restored page or section.
    pub id: String,
    /// True when it went to its original place.
    pub in_place: bool,
}

impl Session {
    /// The Notebook Recycle Bin pane state.
    pub fn recycle(&self) -> &crate::panes::RecycleState {
        &self.recycle
    }

    /// `history.recycle_bin`: show the pane for the notebook shown.
    pub(crate) fn open_recycle(&mut self) {
        self.close_side_panes(Some(Pane::Recycle));
        self.recycle.open = true;
        self.recycle.stale = true;
        self.refresh_recycle();
        self.mark_changed();
    }

    /// Read the list again when the pane is open and it is out of date or for another notebook.
    pub(crate) fn refresh_recycle(&mut self) {
        if !self.recycle.open {
            return;
        }
        let notebook = self.selection.notebook.clone();
        if !self.recycle.stale && self.recycle.notebook == notebook {
            return;
        }
        self.recycle.items = notebook
            .as_deref()
            .and_then(|id| self.notebook_root(id))
            .map(list_trash)
            .unwrap_or_default();
        self.recycle.notebook = notebook;
        self.recycle.stale = false;
    }

    /// The notebook the Recycle Bin acts on: the one shown, from a folder, not a loose page.
    fn recycle_notebook(&self) -> Result<(String, std::path::PathBuf), EditError> {
        let Some(id) = self.selection.notebook.clone() else {
            return fail(tr("edit-no-notebook-is-shown"));
        };
        if self.loose.contains_key(&id) {
            return fail(tr("edit-a-page-opened-on-its-own"));
        }
        let Some(root) = self.notebook_root(&id) else {
            return fail(tr("edit-this-is-a-sample-notebook-it"));
        };
        Ok((id, root.to_path_buf()))
    }

    /// The deleted items of the notebook shown, newest first.
    pub fn recycle_items(&self) -> Vec<TrashItem> {
        match self.recycle_notebook() {
            Ok((_, root)) => list_trash(&root),
            Err(_) => Vec::new(),
        }
    }

    /// Put the deleted item in `slot` back. One undo step. Returns where it went.
    pub fn restore_trash_item(&mut self, slot: &str) -> Result<Restored, EditError> {
        let (notebook, root) = self.recycle_notebook()?;
        let Some(item) = list_trash(&root).into_iter().find(|item| item.slot == slot) else {
            return fail(tr("edit-that-item-is-not-in-the"));
        };
        if self.onenote.contains_key(&notebook) {
            let restored = self.onenote_restore(&notebook, &item)?;
            self.record_onenote_restore(
                item.kind,
                &restored.id,
                crate::undo::BinKey {
                    kind: item.kind,
                    original: item.original.clone(),
                },
            );
            return Ok(restored);
        }
        let mut plan = Plan::new(self, &notebook)?;
        let note_path = format!("{TRASH_DIR}/{}/origin.toml", item.slot);
        let note = read_text(&root.join(&note_path));
        let from = item.trash_path();
        let restored = match item.kind {
            TrashKind::Page => self.plan_page_restore(&mut plan, &item, &from)?,
            TrashKind::Section | TrashKind::Group => {
                self.plan_section_restore(&mut plan, &item, &from)?
            }
        };
        // The note goes after the item, so the slot folder is empty when it is removed.
        plan.write(note_path, note, None);
        let label = match item.kind {
            TrashKind::Page => "Restore page",
            _ => "Restore section",
        };
        let tx = plan
            .ops
            .into_iter()
            .fold(Transaction::new(Scope::Notebook, label), Transaction::with);
        if !self.commit(tx) {
            return fail(tr("edit-the-item-could-not-be-restored"));
        }
        self.recycle.stale = true;
        self.refresh_recycle();
        Ok(restored)
    }

    fn plan_page_restore(
        &self,
        plan: &mut Plan,
        item: &TrashItem,
        from: &str,
    ) -> Result<Restored, EditError> {
        let nb = plan.notebook.clone();
        let original = item.parent();
        let original_id = format!("{}/{original}", plan.id());
        let (section, in_place) = match nb.section(&original_id).filter(|_| !original.is_empty()) {
            Some(section) => (section.clone(), true),
            None => {
                let shown = self
                    .selection
                    .section
                    .as_deref()
                    .and_then(|id| nb.section(id))
                    .or_else(|| nb.first_section());
                match shown {
                    Some(section) => (section.clone(), false),
                    None => return fail(tr("edit-create-a-section-first-then-restore")),
                }
            }
        };
        let dir = plan.rel(&section.id).to_owned();
        let (stem, ext) = item
            .name
            .rsplit_once('.')
            .map_or((item.name.as_str(), "md"), |(s, e)| (s, e));
        let taken = names_on_disk(&plan.root.join(&dir));
        let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
        let file = unique_file_name(stem, ext, &taken);
        let rel = join(&dir, &file);
        plan.relocate(from, &rel);
        let mut pages = listings(&section);
        let at = if in_place { item.index } else { pages.len() };
        let level = if in_place { item.level } else { 0 };
        insert_block(
            &mut pages,
            at,
            vec![notecraft_storage::PageListing {
                file: file.clone(),
                level,
                collapsed: false,
            }],
        );
        plan.page_order(&dir, pages);
        Ok(Restored {
            id: format!("{}/{rel}", plan.id()),
            path: rel,
            in_place: in_place && file == item.name,
        })
    }

    fn plan_section_restore(
        &self,
        plan: &mut Plan,
        item: &TrashItem,
        from: &str,
    ) -> Result<Restored, EditError> {
        let nb = plan.notebook.clone();
        let original_parent = item.parent();
        // The old group, when it is still a group; else the top level.
        let group = (!original_parent.is_empty())
            .then(|| {
                let id = format!("{}/{original_parent}", plan.id());
                match find_node(&nb.sections, None, &id, 0).map(|f| f.node) {
                    Some(SectionNode::Group(group)) => Some(group.clone()),
                    _ => None,
                }
            })
            .flatten();
        let in_place = group.is_some() || original_parent.is_empty();
        let (children, parent_dir) = match &group {
            Some(group) => (group.children.clone(), plan.rel(&group.id).to_owned()),
            None => (nb.sections.clone(), String::new()),
        };
        let mut taken = names_on_disk(&if parent_dir.is_empty() {
            plan.root.clone()
        } else {
            plan.root.join(&parent_dir)
        });
        taken.extend(names_of(&children));
        let folder = unique_dir_name(&item.name, &taken);
        let rel = join(&parent_dir, &folder);
        plan.relocate(from, &rel);
        let mut names = names_of(&children);
        let at = if in_place {
            item.index.min(names.len())
        } else {
            names.len()
        };
        names.insert(at, folder.clone());
        let parent = (!parent_dir.is_empty()).then_some(parent_dir.as_str());
        plan.child_order(parent, names);
        Ok(Restored {
            id: format!("{}/{rel}", plan.id()),
            path: rel,
            in_place: in_place && folder == item.name,
        })
    }

    /// Permanently delete the item in `slot` from the Recycle Bin. Not undoable.
    pub fn purge_trash_item(&mut self, slot: &str) -> Result<(), EditError> {
        let (_, root) = self.recycle_notebook()?;
        if !list_trash(&root).iter().any(|item| item.slot == slot) {
            return fail(tr("edit-that-item-is-not-in-the"));
        }
        purge_slot(&root, slot)
            .map_err(|err| EditError(format!("cannot delete that item: {err}")))?;
        self.recycle.stale = true;
        self.refresh_recycle();
        self.mark_changed();
        Ok(())
    }

    /// Ask the user to confirm Empty Recycle Bin: the pane shows the question. False when
    /// there is nothing to empty.
    pub fn ask_to_empty_recycle_bin(&mut self) -> Result<bool, EditError> {
        // A sample notebook or a loose page has no bin: nothing to ask about.
        let Ok((_, root)) = self.recycle_notebook() else {
            return Ok(false);
        };
        let any = !list_trash(&root).is_empty();
        self.recycle.confirm_empty = any;
        self.mark_changed();
        Ok(any)
    }

    /// Drop the Empty Recycle Bin question.
    pub fn cancel_empty_recycle_bin(&mut self) {
        if self.recycle.confirm_empty {
            self.recycle.confirm_empty = false;
            self.mark_changed();
        }
    }

    /// Permanently delete everything in the Recycle Bin of the notebook shown. Not undoable.
    /// Returns how many items were deleted.
    pub fn empty_recycle_bin(&mut self) -> Result<usize, EditError> {
        let (_, root) = self.recycle_notebook()?;
        let count = empty_trash(&root);
        self.recycle.confirm_empty = false;
        self.recycle.stale = true;
        self.refresh_recycle();
        self.mark_changed();
        Ok(count)
    }

    /// Remove the items deleted more than 60 days ago from the Recycle Bin of notebook
    /// `notebook` (OneNote keeps deleted pages and sections for 60 days). Called when a
    /// notebook opens. Returns how many were removed.
    pub fn purge_old_trash(&mut self, notebook: &str) -> usize {
        if self.loose.contains_key(notebook) {
            return 0;
        }
        let Some(root) = self
            .notebook_root(notebook)
            .map(std::path::Path::to_path_buf)
        else {
            return 0;
        };
        let removed = purge_older_than(&root, self.unix_now(), KEEP_DAYS);
        if removed > 0 {
            tracing::info!(notebook, removed, "purged old items from the Recycle Bin");
            self.recycle.stale = true;
        }
        removed
    }
}

#[cfg(test)]
#[path = "recycle_tests.rs"]
mod tests;
