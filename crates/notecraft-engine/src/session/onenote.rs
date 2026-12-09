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

use super::saving::{hash_text, Gone, SaveOutcome};
use super::Session;
use crate::onenote_store::{
    hash_bytes, ink_baselines, read_outside, write_section_plan, InkSnapshot, Loaded, OneNoteBook,
    OneSection, Outside, OutsidePage, Reread, SaveError, SavePage, WriteOutcome, WritePlan,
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
        self.save_onenote_once(page_id, true)
    }

    /// [`Session::save_onenote_page`]. With `may_merge`, a section file that changed outside
    /// while this page stayed as it was there is taken as the new base and the page is
    /// written into it (once): only a change to this very page asks the person.
    fn save_onenote_once(&mut self, page_id: &str, may_merge: bool) -> SaveOutcome {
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
                self.onenote_save_conflict(&owner, &root, &sec_snapshot, page_id, may_merge)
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

    /// The section file changed outside NoteCraft (OneNote saved it) while `page_id` was being
    /// saved (docs/onenote-write.md section 32). When the page itself is as it was in the file,
    /// only other pages changed: the file as it is now becomes the base and the page is written
    /// into it, so OneNote's changes to the other pages are kept. Otherwise the conflict bar
    /// asks; a page OneNote no longer has, or a file that is gone, asks too; a file that cannot
    /// be read now is a failed save with the reason (tried again later).
    fn onenote_save_conflict(
        &mut self,
        owner: &str,
        root: &Path,
        sec: &OneSection,
        page_id: &str,
        may_merge: bool,
    ) -> SaveOutcome {
        let again = match read_outside(root, sec) {
            Outside::Read(again) => again,
            Outside::Missing => {
                self.mark_gone(page_id, Gone::File);
                return SaveOutcome::Conflict;
            }
            Outside::Unreadable(why) => {
                let why = format!(
                    "{why}. It changed outside NoteCraft (OneNote may still be writing it), so NoteCraft will try again"
                );
                if let Some(book) = self.onenote.get_mut(owner) {
                    book.errors.insert(sec.id.clone(), why.clone());
                }
                return SaveOutcome::Failed(why);
            }
        };
        let guid = sec
            .pages
            .iter()
            .find(|p| p.id == page_id)
            .and_then(|p| p.guid.clone());
        match again.page(guid.as_deref()) {
            OutsidePage::Text(theirs) => {
                let as_read = self.saving.disk_hash.get(page_id) == Some(&hash_text(&theirs));
                let same = self.file_text(page_id).and_then(Result::ok).as_deref() == Some(&theirs);
                if may_merge && (as_read || same) {
                    tracing::info!(page = %page_id, "section changed outside; this page did not: merging");
                    self.adopt_outside_section(owner, sec, &again, page_id);
                    return self.save_onenote_once(page_id, false);
                }
                self.saving.conflicts.insert(page_id.to_owned(), theirs);
                self.mark_changed();
                SaveOutcome::Conflict
            }
            OutsidePage::PageMissing => {
                self.mark_gone(page_id, Gone::OneNotePage);
                SaveOutcome::Conflict
            }
            OutsidePage::FileMissing | OutsidePage::Unreadable(_) => SaveOutcome::Conflict,
        }
    }

    /// Take the section file as `again` read it as the one the session has seen: its hash is
    /// the new base of the conflict check, and every page but `except` follows it (a clean
    /// page shows the file's text, a page with unsaved text that OneNote also changed asks).
    fn adopt_outside_section(
        &mut self,
        owner: &str,
        sec: &OneSection,
        again: &Reread,
        except: &str,
    ) {
        if let Some(book) = self.onenote.get_mut(owner) {
            for page in &sec.pages {
                book.ink_base.remove(&page.id);
            }
            if let Some(slot) = book.section_mut(&sec.id) {
                slot.hash = again.hash;
                slot.ours = false;
            }
            book.errors.remove(&sec.id);
        }
        for page in &sec.pages {
            if page.id != except {
                self.apply_outside_page(&page.id, again.page(page.guid.as_deref()));
            }
        }
    }

    /// Show what the section file now has for `page_id`: the text (through the outside edit
    /// flow), or the page gone. A file that cannot be read now changes nothing; the next
    /// change or save tries again.
    fn apply_outside_page(&mut self, page_id: &str, outside: OutsidePage) {
        match outside {
            OutsidePage::Text(text) => {
                // A page not shown yet is read from the text kept at open: keep it current.
                if let Some(owner) = self.onenote_owner(page_id).map(str::to_owned) {
                    if let Some(kept) = self
                        .onenote
                        .get_mut(&owner)
                        .and_then(|b| b.texts.get_mut(page_id))
                    {
                        kept.clone_from(&text);
                    }
                }
                self.apply_outside_result(
                    page_id,
                    Ok(PageText {
                        text,
                        encoding: PageEncoding::Utf8,
                        truncated: false,
                    }),
                );
            }
            OutsidePage::PageMissing => {
                if self.page_sources.contains_key(page_id) {
                    self.mark_gone(page_id, Gone::OneNotePage);
                }
            }
            OutsidePage::FileMissing => {
                if self.page_sources.contains_key(page_id) {
                    self.mark_gone(page_id, Gone::File);
                }
            }
            OutsidePage::Unreadable(why) => {
                tracing::info!(page = %page_id, "section file not readable after a change: {why}");
            }
        }
    }

    /// The person chose a version in the conflict bar: the section file on disk is the one the
    /// session has seen now, so the next save writes into it (merging with what OneNote
    /// changed on the other pages) instead of raising the conflict again.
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
        let root = book.root.clone();
        match read_outside(&root, &sec) {
            Outside::Read(again) => self.adopt_outside_section(&owner, &sec, &again, page_id),
            Outside::Unreadable(why) => {
                // Seen as it is: the next save reads it and says why it cannot, instead of
                // raising the same conflict again.
                tracing::info!(page = %page_id, "section file not readable: {why}");
                let Ok(bytes) = std::fs::read(root.join(&sec.file)) else {
                    return;
                };
                if let Some(book) = self.onenote.get_mut(&owner) {
                    for page in &sec.pages {
                        book.ink_base.remove(&page.id);
                    }
                    if let Some(slot) = book.section_mut(&sec.id) {
                        slot.hash = hash_bytes(&bytes);
                        slot.ours = false;
                    }
                }
            }
            Outside::Missing => {}
        }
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
    /// the person's attention (the file differs from the last read or write, or is gone).
    pub fn note_onenote_file_change(&mut self, path: &Path) -> bool {
        let now = match std::fs::read(path) {
            Ok(bytes) => Some(hash_bytes(&bytes)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return false,
        };
        let mut changed: Vec<(PathBuf, OneSection)> = Vec::new();
        for book in self.onenote.values() {
            for sec in &book.sections {
                if book.root.join(&sec.file) == path && now != Some(sec.hash) {
                    changed.push((book.root.clone(), sec.clone()));
                }
            }
        }
        if changed.is_empty() {
            return false;
        }
        for (root, sec) in changed {
            for book in self.onenote.values_mut() {
                for page in &sec.pages {
                    book.ink_base.remove(&page.id);
                }
            }
            // One read of the file for all its pages.
            let outside = read_outside(&root, &sec);
            for page in &sec.pages {
                let one = match &outside {
                    Outside::Missing => OutsidePage::FileMissing,
                    Outside::Unreadable(why) => OutsidePage::Unreadable(why.clone()),
                    Outside::Read(again) => again.page(page.guid.as_deref()),
                };
                self.apply_outside_page(&page.id, one);
            }
        }
        true
    }
}
