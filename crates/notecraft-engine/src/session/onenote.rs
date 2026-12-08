//! Notebooks stored in OneNote format (PR 3.20, docs/onenote-write.md section 3): the session
//! side of the OneNote store. The pages are in memory like any page; a save writes the section
//! file through [`crate::onenote_store`].
//!
//! For path arithmetic the notebook's pages live under the media cache folder
//! (`<root>/.notecraft/media`), which is what `notebook_roots` holds; `onenote` holds the real
//! folder. No file of a page exists there: only pictures and files.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use notecraft_storage::{PageEncoding, PageText};

use super::saving::SaveOutcome;
use super::Session;
use crate::onenote_store::{
    hash_bytes, ink_baselines, write_section_plan, InkSnapshot, Loaded, OneNoteBook, SaveError,
    SavePage, WriteOutcome, WritePlan,
};

/// Said when a structure change is asked of a notebook stored in OneNote format.
pub const NOT_YET: &str = "This change is not available in a notebook stored in OneNote format yet. Switch the notebook to Markdown in Notebook Properties to make it.";

impl Session {
    /// Whether notebook `id` is stored in OneNote format.
    pub fn is_onenote_notebook(&self, id: &str) -> bool {
        self.onenote.contains_key(id)
    }

    /// Whether the notebook shown is stored in OneNote format.
    pub fn current_is_onenote(&self) -> bool {
        self.selection
            .notebook
            .as_deref()
            .is_some_and(|id| self.onenote.contains_key(id))
    }

    /// The id of the notebook that holds page `page_id`, when it is stored in OneNote format.
    pub(crate) fn onenote_owner(&self, page_id: &str) -> Option<&str> {
        self.onenote
            .keys()
            .filter(|id| {
                page_id
                    .strip_prefix(id.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
            })
            .max_by_key(|id| id.len())
            .map(String::as_str)
    }

    /// The folders of the notebooks stored in OneNote format (what the file watcher watches).
    pub fn onenote_folders(&self) -> impl Iterator<Item = &Path> {
        self.onenote.values().map(|book| book.root.as_path())
    }

    /// Whether `folder` is the folder of a notebook stored in OneNote format.
    pub fn is_onenote_folder(&self, folder: &Path) -> bool {
        self.onenote.values().any(|book| book.root == folder)
    }

    /// Bring the search index of OneNote notebook `id` in line with the tree in memory (the
    /// folder scan cannot see its pages). Cheap when nothing changed since the last call.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn onenote_sync_index(&mut self, id: &str) {
        let Some(book) = self.onenote.get(id) else {
            return;
        };
        let Some(notebook) = self.notebooks.iter().find(|nb| nb.id == id) else {
            return;
        };
        let last = book.indexed;
        let outcome = crate::onenote_search::sync_index(&book.root, notebook, last, &|page| {
            self.page_text(page)
        });
        match outcome {
            Ok(done) => {
                if let Some(book) = self.onenote.get_mut(id) {
                    book.indexed = Some(done.fingerprint);
                }
            }
            Err(err) => tracing::warn!("cannot index the notebook for search: {err}"),
        }
    }

    /// The store state of notebook `id`.
    pub fn onenote_book(&self, id: &str) -> Option<&OneNoteBook> {
        self.onenote.get(id)
    }

    /// Show a notebook that was opened from OneNote files. Replaces the notebook with the
    /// same id.
    pub fn adopt_onenote(&mut self, mut loaded: Loaded) {
        let id = loaded.notebook.id.clone();
        // The custom tags the files carry join the gallery (with their icon and colors), so a
        // page that is written again names them as they were (docs/onenote-write.md 19.3).
        for def in loaded.tags.custom() {
            if self.tags.get(&def.slug).is_none() {
                let _ = self
                    .tags
                    .add_custom(&def.name, def.icon, def.font_color, def.highlight);
            }
        }
        let texts = std::mem::take(&mut loaded.book.texts);
        let media = loaded.book.media_root();
        if let Err(err) = std::fs::create_dir_all(&media) {
            tracing::warn!("cannot make the media folder: {err}");
        }
        self.onenote.insert(id.clone(), loaded.book);
        self.open_notebook(loaded.notebook);
        self.notebook_roots.insert(id.clone(), media);
        for (page, text) in texts {
            self.load_onenote_page(&page, text);
        }
        self.bump_tree_generation(&id);
        self.mark_changed();
    }

    /// Show a OneNote page's text as a page just read.
    pub(crate) fn load_onenote_page(&mut self, page_id: &str, text: String) {
        let page = PageText {
            text,
            encoding: PageEncoding::Utf8,
            truncated: false,
        };
        self.apply_load_result(page_id, Ok(page));
    }

    /// What the page shown needs the person to answer before it can be saved in OneNote
    /// format: the lines that say what would be lost.
    pub fn onenote_pending(&self, page_id: &str) -> Option<&[String]> {
        let owner = self.onenote_owner(page_id)?;
        let book = self.onenote.get(owner)?;
        if book.dismissed.contains(page_id) {
            return None;
        }
        book.pending.get(page_id).map(Vec::as_slice)
    }

    /// The person agreed to save `page_id` although OneNote format loses something on it.
    pub fn confirm_onenote_save(&mut self, page_id: &str) -> SaveOutcome {
        let Some(owner) = self.onenote_owner(page_id).map(str::to_owned) else {
            return SaveOutcome::NoFile;
        };
        if let Some(book) = self.onenote.get_mut(&owner) {
            book.confirmed.insert(page_id.to_owned());
            book.pending.remove(page_id);
            book.dismissed.remove(page_id);
        }
        self.save_page(page_id)
    }

    /// Keep editing: hide the question for `page_id` (the page stays unsaved).
    pub fn dismiss_onenote_save(&mut self, page_id: &str) -> bool {
        let Some(owner) = self.onenote_owner(page_id).map(str::to_owned) else {
            return false;
        };
        let Some(book) = self.onenote.get_mut(&owner) else {
            return false;
        };
        let known = book.pending.contains_key(page_id);
        book.dismissed.insert(page_id.to_owned());
        self.mark_changed();
        known
    }

    /// The reason the last write to a section file of notebook `id` failed, if one did.
    pub fn onenote_error(&self, notebook: &str) -> Option<&str> {
        self.onenote
            .get(notebook)?
            .errors
            .values()
            .next()
            .map(String::as_str)
    }

    /// Save one page of a notebook stored in OneNote format: the section file is written from
    /// the pages the session holds.
    pub(super) fn save_onenote_page(&mut self, page_id: &str) -> SaveOutcome {
        if !self.saving.dirty.contains(page_id) {
            return SaveOutcome::NotDirty;
        }
        if self.is_read_only(page_id) {
            return SaveOutcome::ReadOnly;
        }
        if self.saving.conflicts.contains_key(page_id) {
            return SaveOutcome::Conflict;
        }
        let Some(owner) = self.onenote_owner(page_id).map(str::to_owned) else {
            return SaveOutcome::NoFile;
        };
        let (root, section_id, sec_snapshot, confirmed) = {
            let Some(book) = self.onenote.get(&owner) else {
                return SaveOutcome::NoFile;
            };
            let Some(sec) = book.section_of_page(page_id) else {
                return SaveOutcome::NoFile;
            };
            (
                book.root.clone(),
                sec.id.clone(),
                sec.clone(),
                book.confirmed.clone(),
            )
        };
        let Some(model) = self.notebooks.iter().find_map(|nb| nb.section(&section_id)) else {
            return SaveOutcome::NoFile;
        };
        let mut pages: Vec<SavePage> = Vec::new();
        for p in &model.pages {
            let text = match self.file_text(&p.id) {
                Some(Ok(text)) => text,
                Some(Err(())) => return SaveOutcome::ReadOnly,
                // A page never shown has no text in the session: read it from the file.
                None => String::new(),
            };
            pages.push(SavePage {
                id: p.id.clone(),
                title: p.title.clone(),
                level: p.level,
                text,
            });
        }
        // Pages the session has not shown are not in `page_sources`: they are copied.
        let regenerate: BTreeSet<String> = std::iter::once(page_id.to_owned()).collect();
        // Strokes and shapes the person drew, erased, or moved are written from the page; ink
        // that is as the file has it stays as the file has it (docs/onenote-write.md 19.1).
        let now = InkSnapshot::of_text(
            &self
                .file_text(page_id)
                .and_then(Result::ok)
                .unwrap_or_default(),
        );
        let mut ink_changed: BTreeSet<String> = BTreeSet::new();
        if self.onenote_ink_changed(&owner, &sec_snapshot, page_id, &now) {
            ink_changed.insert(page_id.to_owned());
        }
        let plan = WritePlan {
            regenerate,
            confirmed,
            ink_changed,
            tags: self.tags().clone(),
            ..WritePlan::default()
        };
        let plan = self.onenote_plan_with_links(&owner, &plan);
        let outcome = write_section_plan(&root, &sec_snapshot, &pages, &plan);
        match outcome {
            Ok(WriteOutcome::NeedsConfirm(needs)) => {
                if let Some(book) = self.onenote.get_mut(&owner) {
                    for (id, lines) in needs {
                        book.pending.insert(id, lines);
                    }
                }
                self.mark_changed();
                SaveOutcome::NeedsConfirm
            }
            Ok(WriteOutcome::Written(done)) => {
                if let Some(book) = self.onenote.get_mut(&owner) {
                    book.errors.remove(&section_id);
                    book.pending.remove(page_id);
                    if let Some(sec) = book.section_mut(&section_id) {
                        sec.hash = done.hash;
                        sec.ours = true;
                        for (slot, guid) in sec.pages.iter_mut().zip(done.guids.iter()) {
                            if slot.guid.is_none() {
                                slot.guid.clone_from(guid);
                            }
                        }
                    }
                }
                if let Some(book) = self.onenote.get_mut(&owner) {
                    book.ink_base.insert(page_id.to_owned(), now);
                }
                self.saving.dirty.remove(page_id);
                if let Some(Ok(text)) = self.file_text(page_id) {
                    self.saving
                        .disk_hash
                        .insert(page_id.to_owned(), super::saving::hash_text(&text));
                }
                *self.saving.save_seq.entry(page_id.to_owned()).or_insert(0) += 1;
                self.note_clean(page_id);
                self.mark_changed();
                SaveOutcome::Saved
            }
            Err(SaveError::Conflict) => {
                // The section changed outside NoteCraft: the existing conflict bar decides.
                let theirs = self.outside_page_text(&root, &sec_snapshot, page_id);
                self.saving.conflicts.insert(page_id.to_owned(), theirs);
                self.mark_changed();
                SaveOutcome::Conflict
            }
            Err(SaveError::Failed(why)) => {
                if let Some(book) = self.onenote.get_mut(&owner) {
                    book.errors.insert(section_id, why.clone());
                }
                tracing::warn!(page = %page_id, "cannot save to OneNote format: {why}");
                SaveOutcome::Failed(why)
            }
        }
    }

    /// Whether the strokes or shapes of `page_id` differ from what its file has (so the ink of
    /// the page is written again and the file's ink containers are dropped).
    fn onenote_ink_changed(
        &mut self,
        owner: &str,
        sec: &crate::onenote_store::OneSection,
        page_id: &str,
        now: &InkSnapshot,
    ) -> bool {
        let Some(book) = self.onenote.get_mut(owner) else {
            return false;
        };
        if !book.ink_base.contains_key(page_id) {
            // No baseline (a page that moved in, or an outside change cleared it): read it
            // from the file, which is the file the page was read from.
            if let Some(found) = ink_baselines(&book.root, sec) {
                for (id, snap) in found {
                    book.ink_base.entry(id).or_insert(snap);
                }
            }
        }
        match book.ink_base.get(page_id) {
            Some(base) => base != now,
            None => !now.is_empty(),
        }
    }

    /// The text `page_id` has in the section file as it is on disk now (for the conflict bar).
    /// An empty text when the page cannot be found there.
    fn outside_page_text(
        &self,
        root: &Path,
        sec: &crate::onenote_store::OneSection,
        page_id: &str,
    ) -> String {
        crate::onenote_store::outside_text(root, sec, page_id).unwrap_or_default()
    }

    /// The text `page_id` has on disk, for comparing with a recovery entry: the page as it was
    /// read (a OneNote page has no file of its own).
    pub(crate) fn onenote_disk_page(&mut self, page_id: &str) -> Option<PageText> {
        let owner = self.onenote_owner(page_id)?.to_owned();
        let text = match self.onenote.get(&owner)?.texts.get(page_id) {
            Some(text) => text.clone(),
            None => self.file_text(page_id).and_then(Result::ok)?,
        };
        Some(PageText {
            text,
            encoding: PageEncoding::Utf8,
            truncated: false,
        })
    }

    /// The person chose a version in the conflict bar: the section file on disk is the one the
    /// session has seen now.
    pub(crate) fn accept_onenote_disk(&mut self, page_id: &str) {
        let Some(owner) = self.onenote_owner(page_id).map(str::to_owned) else {
            return;
        };
        let Some(book) = self.onenote.get(&owner) else {
            return;
        };
        let Some(sec) = book.section_of_page(page_id).cloned() else {
            return;
        };
        let Some(again) = crate::onenote_store::reread_section(&book.root, &sec) else {
            return;
        };
        if let Some(book) = self.onenote.get_mut(&owner) {
            for page in &sec.pages {
                book.ink_base.remove(&page.id);
            }
            if let Some(slot) = book.section_mut(&sec.id) {
                slot.hash = again.hash;
                slot.ours = false;
            }
        }
    }

    /// A section file changed outside NoteCraft: show the page `page_id` as the file has it.
    fn apply_outside_onenote(&mut self, page_id: &str, path: &Path) {
        let Some(owner) = self.onenote_owner(page_id).map(str::to_owned) else {
            return;
        };
        let Some(book) = self.onenote.get(&owner) else {
            return;
        };
        let Some(sec) = book
            .sections
            .iter()
            .find(|s| book.root.join(&s.file) == path)
            .cloned()
        else {
            return;
        };
        let text = crate::onenote_store::outside_text(&book.root, &sec, page_id);
        let result = match text {
            Some(text) => Ok(PageText {
                text,
                encoding: PageEncoding::Utf8,
                truncated: false,
            }),
            None => Err(notecraft_storage::PageReadError::NotFound),
        };
        self.apply_outside_result(page_id, result);
    }

    /// The paths of the section files of the notebooks stored in OneNote format, with the
    /// notebook id and the hash they had when last read or written (for the file watcher).
    pub fn onenote_files(&self) -> Vec<(String, PathBuf, u64)> {
        let mut out = Vec::new();
        for (id, book) in &self.onenote {
            for sec in &book.sections {
                out.push((id.clone(), book.root.join(&sec.file), sec.hash));
            }
        }
        out
    }

    /// A section file of a OneNote notebook changed on disk. Returns whether anything needs
    /// the person's attention (the file differs from the last read or write).
    pub fn note_onenote_file_change(&mut self, path: &Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        let now = hash_bytes(&bytes);
        let mut changed = false;
        let mut pages: Vec<String> = Vec::new();
        for book in self.onenote.values() {
            for sec in &book.sections {
                if book.root.join(&sec.file) == path && sec.hash != now {
                    changed = true;
                    pages.extend(sec.pages.iter().map(|p| p.id.clone()));
                }
            }
        }
        if !changed {
            return false;
        }
        for id in pages {
            for book in self.onenote.values_mut() {
                book.ink_base.remove(&id);
            }
            self.apply_outside_onenote(&id, path);
        }
        true
    }
}
