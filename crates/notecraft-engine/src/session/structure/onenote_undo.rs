//! Undo and redo of structure changes in a notebook stored in OneNote format
//! (docs/onenote-write.md section 23).
//!
//! The public structure calls of the session (`structure.rs`) send a notebook of this kind to
//! the `*_undoable` functions here. Each makes the change with the engine call of
//! `onenote_ops.rs`, then records one notebook-level step: an [`Op::OneNote`] holding the
//! [`Action`] that redoes the change and the one that undoes it. Undo and Redo run the same
//! engine calls again (`run_onenote_action`), so the `.one` and `.onetoc2` files are rewritten
//! exactly as the change itself did. A delete goes to the NoteCraft Recycle Bin, and the action
//! that undoes it takes the newest matching item back out of it (so a step whose item was
//! emptied from the bin is dropped, as any step that no longer fits is).

use notecraft_model::SectionNode;
use notecraft_storage::trash::{list_trash, TrashItem, TrashKind};

use super::{block_len, fail, find_node, listings, EditError};
use crate::onenote_ops::trash_title;
use crate::session::Session;
use crate::undo::{Action, BinKey, FileColor, Op, Scope, Transaction};

/// Follow `old` to `new` in `id` (the id itself, or a path below it).
fn rebase(id: &str, old: &str, new: &str) -> Option<String> {
    if id == old {
        return Some(new.to_owned());
    }
    let rest = id.strip_prefix(old)?.strip_prefix('/')?;
    Some(format!("{new}/{rest}"))
}

impl Session {
    /// Record `run` (redo) and `back` (undo) as one undo step. The change has been made.
    pub(super) fn record_onenote(&mut self, label: &str, run: Action, back: Action) {
        let tx = Transaction::new(Scope::Notebook, label).with(Op::OneNote { run, back });
        self.history.record(tx);
        self.mark_changed();
    }

    /// An id an undo step expected was `expected` and is now `actual` (a name was taken, so
    /// the file got another). The history and the step being run follow.
    fn follow_onenote_id(&mut self, expected: &str, actual: &str) {
        if expected == actual {
            return;
        }
        let (old, new) = (expected.to_owned(), actual.to_owned());
        self.history.rekey(&move |id| rebase(id, &old, &new));
        self.onenote_followed
            .push((expected.to_owned(), actual.to_owned()));
    }

    /// The Recycle Bin of OneNote notebook `notebook`, newest first.
    fn onenote_bin(&self, notebook: &str) -> Vec<TrashItem> {
        self.onenote
            .get(notebook)
            .map(|book| list_trash(&book.root))
            .unwrap_or_default()
    }

    /// The Recycle Bin key a deleted page `page` (or a section) is filed under.
    fn page_bin_key(&self, page: &str) -> Option<BinKey> {
        let owner = self.onenote_owner(page)?;
        let book = self.notebooks.iter().find(|nb| nb.id == owner)?;
        let section = book.section_of_page(page)?;
        let title = &section.page(page)?.title;
        let rel = section.id.strip_prefix(owner)?.strip_prefix('/')?;
        Some(BinKey {
            kind: TrashKind::Page,
            original: format!("{rel}/{}.md", trash_title(title)),
        })
    }

    /// The tab colors of the sections at and under node `id`.
    fn node_colors(&self, id: &str) -> Vec<(String, u32)> {
        fn walk(node: &SectionNode, out: &mut Vec<(String, u32)>, depth: usize) {
            if depth > 16 {
                return;
            }
            match node {
                SectionNode::Section(s) => out.push((s.id.clone(), s.color)),
                SectionNode::Group(g) => g.children.iter().for_each(|c| walk(c, out, depth + 1)),
            }
        }
        let mut out = Vec::new();
        if let Some(book) = self
            .onenote_owner(id)
            .and_then(|o| self.notebooks.iter().find(|nb| nb.id == o))
        {
            if let Some(found) = find_node(&book.sections, None, id, 0) {
                walk(found.node, &mut out, 0);
            }
        }
        out
    }

    /// The bytes of the file of section `id`, when it is small enough to keep in a step.
    fn kept_section_file(&self, id: &str) -> Option<Vec<u8>> {
        let book = self.onenote.get(self.onenote_owner(id)?)?;
        let path = book.root.join(&book.section(id)?.file);
        let meta = std::fs::metadata(&path).ok()?;
        if meta.len() > crate::undo::MAX_KEPT_FILE {
            return None;
        }
        std::fs::read(path).ok()
    }

    fn node_bin_key(&self, id: &str) -> Option<BinKey> {
        let owner = self.onenote_owner(id)?;
        let book = self.notebooks.iter().find(|nb| nb.id == owner)?;
        let kind = match find_node(&book.sections, None, id, 0)?.node {
            SectionNode::Section(_) => TrashKind::Section,
            SectionNode::Group(_) => TrashKind::Group,
        };
        Some(BinKey {
            kind,
            original: id.strip_prefix(owner)?.strip_prefix('/')?.to_owned(),
        })
    }

    /// The pages `page` takes along when deleted (itself, and its subpages when they are
    /// folded away): their ids and bin keys.
    fn page_block(&self, page: &str) -> Option<(Vec<String>, Vec<BinKey>)> {
        let section = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page))?;
        let index = section.pages.iter().position(|p| p.id == page)?;
        let count = if section.pages.get(index).is_some_and(|p| p.collapsed) {
            block_len(&listings(section), index)
        } else {
            1
        };
        let ids: Vec<String> = section
            .pages
            .get(index..index + count)?
            .iter()
            .map(|p| p.id.clone())
            .collect();
        let keys = ids
            .iter()
            .map(|id| self.page_bin_key(id))
            .collect::<Option<Vec<_>>>()?;
        Some((ids, keys))
    }

    // ---- the recorded changes ---------------------------------------------------------------

    pub(super) fn onenote_create_page_undoable(
        &mut self,
        section: &str,
        title: Option<&str>,
        body: &dyn Fn(&str) -> String,
        files: &[(String, std::path::PathBuf)],
    ) -> Result<String, EditError> {
        let id = self.onenote_create_page(section, title, body, files)?;
        if let Some(key) = self.page_bin_key(&id) {
            self.record_onenote(
                "New page",
                Action::RestorePages {
                    items: vec![key],
                    ids: vec![id.clone()],
                },
                Action::DeletePage {
                    page: id.clone(),
                    block: 1,
                },
            );
        }
        Ok(id)
    }

    pub(super) fn onenote_rename_page_undoable(
        &mut self,
        page: &str,
        title: &str,
    ) -> Result<String, EditError> {
        let old = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page))
            .and_then(|s| s.page(page))
            .map(|p| p.title.clone());
        // The links that point to the page are rewritten with the rename, in the same undo step
        // (docs/onenote-write.md section 24.5): planned from the titles as they are now.
        let fix = self.onenote_rename_link_plan(page, title.trim());
        let id = self.onenote_rename_page(page, title)?;
        let new = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(&id))
            .and_then(|s| s.page(&id))
            .map(|p| p.title.clone());
        if let (Some(old), Some(new)) = (old, new) {
            if old != new {
                let mut tx = Transaction::new(Scope::Notebook, "Rename page").with(Op::OneNote {
                    run: Action::RenamePage {
                        page: id.clone(),
                        title: new,
                    },
                    back: Action::RenamePage {
                        page: id.clone(),
                        title: old,
                    },
                });
                if let (Some(found), Some(owner)) =
                    (fix, self.onenote_owner(&id).map(str::to_owned))
                {
                    let (ops, report) = self.onenote_apply_link_plan(&owner, &found);
                    for op in ops {
                        tx = tx.with(op);
                    }
                    self.link_update_report = Some(report);
                }
                self.history.record(tx);
                self.mark_changed();
            }
        }
        Ok(page.to_owned())
    }

    pub(super) fn onenote_delete_page_undoable(&mut self, page: &str) -> Result<(), EditError> {
        let block = self.page_block(page);
        self.onenote_delete_page(page)?;
        if let Some((ids, items)) = block {
            self.record_onenote(
                "Delete page",
                Action::DeletePage {
                    page: page.to_owned(),
                    block: ids.len(),
                },
                Action::RestorePages { items, ids },
            );
        }
        Ok(())
    }

    fn level_of(&self, page: &str) -> u8 {
        self.notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page))
            .and_then(|s| s.page(page))
            .map_or(0, |p| p.level)
    }

    pub(super) fn onenote_move_page_undoable(
        &mut self,
        page: &str,
        section: &str,
        index: usize,
    ) -> Result<String, EditError> {
        let from = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page))
            .and_then(|s| {
                s.pages
                    .iter()
                    .position(|p| p.id == page)
                    .map(|at| (s.id.clone(), at))
            });
        let level_before = self.level_of(page);
        let new = self.onenote_move_page(page, section, index)?;
        let level_after = self.level_of(&new);
        if let Some((from_section, from_index)) = from {
            let after = self
                .notebooks
                .iter()
                .find_map(|nb| nb.section_of_page(&new))
                .and_then(|s| {
                    s.pages
                        .iter()
                        .position(|p| p.id == new)
                        .map(|at| (s.id.clone(), at))
                });
            if after != Some((from_section.clone(), from_index)) {
                self.record_onenote(
                    "Move page",
                    Action::MovePage {
                        page: page.to_owned(),
                        section: section.to_owned(),
                        index,
                        becomes: new.clone(),
                        level: level_after,
                    },
                    Action::MovePage {
                        page: new.clone(),
                        section: from_section,
                        index: from_index,
                        becomes: page.to_owned(),
                        level: level_before,
                    },
                );
            }
        }
        Ok(new)
    }

    pub(super) fn onenote_set_page_level_undoable(
        &mut self,
        page: &str,
        level: u8,
    ) -> Result<u8, EditError> {
        let before: Vec<(String, u8)> = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page))
            .map(|s| s.pages.iter().map(|p| (p.id.clone(), p.level)).collect())
            .unwrap_or_default();
        let applied = self.onenote_set_page_level(page, level)?;
        let after: Vec<(String, u8)> = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page))
            .map(|s| s.pages.iter().map(|p| (p.id.clone(), p.level)).collect())
            .unwrap_or_default();
        if before != after {
            self.record_onenote(
                "Change page level",
                Action::SetLevels { levels: after },
                Action::SetLevels { levels: before },
            );
        }
        Ok(applied)
    }

    pub(super) fn onenote_create_node_undoable(
        &mut self,
        notebook: &str,
        parent: Option<&str>,
        name: Option<&str>,
        group: bool,
    ) -> Result<String, EditError> {
        let id = self.onenote_create_node(notebook, parent, name, group)?;
        let colors = self.node_colors(&id);
        if let Some(item) = self.node_bin_key(&id) {
            self.record_onenote(
                if group {
                    "New section group"
                } else {
                    "New section"
                },
                Action::RestoreNode {
                    item,
                    id: id.clone(),
                    colors,
                },
                Action::DeleteNode { id: id.clone() },
            );
        }
        Ok(id)
    }

    fn node_name(&self, id: &str) -> Option<String> {
        let owner = self.onenote_owner(id)?;
        let book = self.notebooks.iter().find(|nb| nb.id == owner)?;
        Some(match find_node(&book.sections, None, id, 0)?.node {
            SectionNode::Section(s) => s.name.clone(),
            SectionNode::Group(g) => g.name.clone(),
        })
    }

    pub(super) fn onenote_rename_node_undoable(
        &mut self,
        id: &str,
        name: &str,
    ) -> Result<String, EditError> {
        let old_name = self.node_name(id);
        let new_id = self.onenote_rename_node(id, name)?;
        let new_name = self.node_name(&new_id);
        if let (Some(old_name), Some(new_name)) = (old_name, new_name) {
            if old_name != new_name || new_id != id {
                self.record_onenote(
                    "Rename section",
                    Action::RenameNode {
                        id: id.to_owned(),
                        name: new_name,
                        becomes: new_id.clone(),
                    },
                    Action::RenameNode {
                        id: new_id.clone(),
                        name: old_name,
                        becomes: id.to_owned(),
                    },
                );
            }
        }
        Ok(new_id)
    }

    pub(super) fn onenote_set_color_undoable(
        &mut self,
        id: &str,
        color: u32,
    ) -> Result<(), EditError> {
        let owner = self.onenote_owner(id).map(str::to_owned);
        let old = owner
            .and_then(|o| self.notebooks.iter().find(|nb| nb.id == o))
            .and_then(|nb| match find_node(&nb.sections, None, id, 0)?.node {
                SectionNode::Section(s) => Some(s.color),
                SectionNode::Group(_) => None,
            });
        let color = color & 0x00FF_FFFF;
        let kept_before = self.kept_section_file(id);
        let before = self.onenote_set_color_in(id, color, FileColor::Set(Some(color)))?;
        if let Some(old) = old.filter(|old| *old != color) {
            let kept_after = self.kept_section_file(id);
            let run_file = kept_after.map_or(FileColor::Set(Some(color)), FileColor::Bytes);
            let back_file = kept_before.map_or(FileColor::Set(before.flatten()), FileColor::Bytes);
            self.record_onenote(
                "Section color",
                Action::SetColor {
                    id: id.to_owned(),
                    color,
                    file: run_file,
                },
                Action::SetColor {
                    id: id.to_owned(),
                    color: old,
                    file: back_file,
                },
            );
        }
        Ok(())
    }

    pub(super) fn onenote_delete_node_undoable(&mut self, id: &str) -> Result<(), EditError> {
        let key = self.node_bin_key(id);
        let colors = self.node_colors(id);
        self.onenote_delete_node(id)?;
        if let Some(item) = key {
            self.record_onenote(
                "Delete section",
                Action::DeleteNode { id: id.to_owned() },
                Action::RestoreNode {
                    item,
                    id: id.to_owned(),
                    colors,
                },
            );
        }
        Ok(())
    }

    pub(super) fn onenote_move_node_undoable(
        &mut self,
        id: &str,
        parent: Option<&str>,
        index: usize,
    ) -> Result<String, EditError> {
        let from = self
            .onenote_owner(id)
            .map(str::to_owned)
            .and_then(|o| self.notebooks.iter().find(|nb| nb.id == o))
            .and_then(|nb| {
                find_node(&nb.sections, None, id, 0)
                    .map(|f| (f.parent.map(|g| g.id.clone()), f.index))
            });
        let new_id = self.onenote_move_node(id, parent, index)?;
        let after = self
            .onenote_owner(&new_id)
            .map(str::to_owned)
            .and_then(|o| self.notebooks.iter().find(|nb| nb.id == o))
            .and_then(|nb| {
                find_node(&nb.sections, None, &new_id, 0)
                    .map(|f| (f.parent.map(|g| g.id.clone()), f.index))
            });
        if let Some((from_parent, from_index)) = from {
            if after.as_ref() != Some(&(from_parent.clone(), from_index)) {
                self.record_onenote(
                    "Move section",
                    Action::MoveNode {
                        id: id.to_owned(),
                        parent: parent.map(str::to_owned),
                        index,
                        becomes: new_id.clone(),
                    },
                    Action::MoveNode {
                        id: new_id.clone(),
                        parent: from_parent,
                        index: from_index,
                        becomes: id.to_owned(),
                    },
                );
            }
        }
        Ok(new_id)
    }

    /// Record that the item restored from the Recycle Bin can be put back there.
    pub(super) fn record_onenote_restore(
        &mut self,
        kind: TrashKind,
        restored_id: &str,
        key: BinKey,
    ) {
        let (run, back) = match kind {
            TrashKind::Page => (
                Action::RestorePages {
                    items: vec![key],
                    ids: vec![restored_id.to_owned()],
                },
                Action::DeletePage {
                    page: restored_id.to_owned(),
                    block: 1,
                },
            ),
            _ => (
                Action::RestoreNode {
                    item: key,
                    id: restored_id.to_owned(),
                    colors: self.node_colors(restored_id),
                },
                Action::DeleteNode {
                    id: restored_id.to_owned(),
                },
            ),
        };
        self.record_onenote("Restore from Recycle Bin", run, back);
    }

    // ---- running a step -----------------------------------------------------------------------

    /// Do `action` (the redo or undo half of a step). False, changing nothing the step could
    /// rely on, when it no longer fits (the page is gone, the bin item was emptied, a file
    /// changed outside NoteCraft).
    pub(crate) fn run_onenote_action(&mut self, action: &Action) -> bool {
        match self.do_onenote_action(action) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!("a OneNote structure step could not be run: {err}");
                false
            }
        }
    }

    fn do_onenote_action(&mut self, action: &Action) -> Result<(), EditError> {
        match action {
            Action::DeletePage { page, block } => {
                if *block > 1 {
                    // The subpages go along only when they are folded away, as in the change.
                    self.onenote_set_collapsed(page, true)?;
                }
                self.onenote_delete_page(page)
            }
            Action::RestorePages { items, ids } => {
                let Some(first) = ids.first() else {
                    return Ok(());
                };
                let Some(notebook) = self.onenote_owner(first).map(str::to_owned) else {
                    return fail("That notebook is not open.");
                };
                let bin = self.onenote_bin(&notebook);
                let mut picked: Vec<(TrashItem, String)> = Vec::new();
                for (key, id) in items.iter().zip(ids) {
                    let Some(item) = bin
                        .iter()
                        .find(|i| i.kind == key.kind && i.original == key.original)
                    else {
                        return fail("The page is no longer in the Recycle Bin.");
                    };
                    picked.push((item.clone(), id.clone()));
                }
                picked.sort_by_key(|(item, _)| item.index);
                for (item, id) in picked {
                    let restored = self.onenote_restore(&notebook, &item)?;
                    self.follow_onenote_id(&id, &restored.id);
                }
                Ok(())
            }
            Action::RenamePage { page, title } => self.onenote_rename_page(page, title).map(|_| ()),
            Action::MovePage {
                page,
                section,
                index,
                becomes,
                level,
            } => {
                let now = self.onenote_move_page(page, section, *index)?;
                self.follow_onenote_id(becomes, &now);
                if self.level_of(&now) != *level {
                    self.onenote_set_page_level(&now, *level)?;
                }
                Ok(())
            }
            Action::SetLevels { levels } => {
                for (page, level) in levels {
                    let current = self
                        .notebooks
                        .iter()
                        .find_map(|nb| nb.section_of_page(page))
                        .and_then(|s| s.page(page))
                        .map(|p| p.level);
                    match current {
                        Some(now) if now != *level => {
                            self.onenote_set_page_level(page, *level)?;
                        }
                        Some(_) => {}
                        None => return fail("No page with that id is open."),
                    }
                }
                Ok(())
            }
            Action::DeleteNode { id } => self.onenote_delete_node(id),
            Action::RestoreNode { item, id, colors } => {
                let Some(notebook) = self.onenote_owner(id).map(str::to_owned) else {
                    return fail("That notebook is not open.");
                };
                let Some(found) = self
                    .onenote_bin(&notebook)
                    .into_iter()
                    .find(|i| i.kind == item.kind && i.original == item.original)
                else {
                    return fail("The section is no longer in the Recycle Bin.");
                };
                let restored = self.onenote_restore(&notebook, &found)?;
                self.follow_onenote_id(id, &restored.id);
                // The bin keeps the file but not the tab color the table of contents held.
                for (section, color) in colors {
                    let now = rebase(section, id, &restored.id).unwrap_or_else(|| section.clone());
                    let shown = self
                        .notebooks
                        .iter()
                        .find_map(|nb| nb.section(&now))
                        .map(|s| s.color);
                    if shown.is_some_and(|shown| shown != *color) {
                        self.onenote_set_color_in(&now, *color, FileColor::Leave)?;
                    }
                }
                Ok(())
            }
            Action::RenameNode { id, name, becomes } => {
                let now = self.onenote_rename_node(id, name)?;
                self.follow_onenote_id(becomes, &now);
                Ok(())
            }
            Action::SetColor { id, color, file } => self
                .onenote_set_color_in(id, *color, file.clone())
                .map(|_| ()),
            Action::MoveNode {
                id,
                parent,
                index,
                becomes,
            } => {
                let now = self.onenote_move_node(id, parent.as_deref(), *index)?;
                self.follow_onenote_id(becomes, &now);
                Ok(())
            }
            Action::DefaultTemplate { section, template } => {
                self.write_onenote_default_template(section, template.as_deref())
            }
        }
    }

    /// After a step ran: the ids it found changed, as pairs (expected, actual), taken out of
    /// the session. The history follows them already; the step itself is rewritten by the
    /// caller.
    pub(crate) fn take_followed_ids(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.onenote_followed)
    }
}
