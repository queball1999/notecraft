//! Page versions (ST-10, build_plan/05 PR 3.5): snapshots of a page file kept before the save
//! path overwrites it, and the Page Versions pane's list, preview, restore, and delete.
//!
//! The storage rules (file names, key, pruning) are in `notecraft_storage::versions`. Here:
//!
//! - [`Session::save_page`] calls [`Session::snapshot_before_overwrite`] with the text the file
//!   holds and the text about to replace it. A page is snapshotted at most once every ten
//!   minutes by the session clock, so a burst of auto-saves keeps one copy. The newest
//!   snapshot's time is read from disk the first time a page is saved in a session, so
//!   restarting the app does not add a snapshot each time. A failure is logged and never stops
//!   the save. Without a readable clock nothing is snapshotted.
//! - Restore replaces the whole page file as the session holds it ([`Op::SetPageFile`]) in one
//!   undo step, after the current text was snapshotted (whatever the ten minute rule says).
//!   The restored page is then an unsaved change like any edit, and saves through the normal
//!   path, with its outside-edit check.
//! - Nothing here writes a page file, so a read-only page, a page in conflict, and a file that
//!   changed outside are never overwritten by a restore.

use std::collections::BTreeMap;

use notecraft_markdown::parse_frontmatter;
use notecraft_storage::versions::{
    clean_author, delete_version, history_key, list_versions, read_version, saver, set_saver,
    write_version_by, Snapshot, Version, DEFAULT_KEEP, MAX_INTERVAL_SETTING_SECS, MAX_KEEP,
    MIN_INTERVAL_SECS, MIN_INTERVAL_SETTING_SECS,
};
use notecraft_storage::{find_canvas_block, read_canvas};

use super::structure::EditError;
use super::Session;
use crate::panes::{Pane, VersionsState};
use crate::stamp::Stamp;
use crate::undo::{Op, Scope, Transaction};

/// Longest preview text kept for the pane, in bytes.
const MAX_PREVIEW_BYTES: usize = 200_000;

/// When each page was last snapshotted in this session, and how many snapshots to keep.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SnapshotState {
    /// Seconds of the newest snapshot, by `<notebook id>/<history key>`.
    last: BTreeMap<String, i64>,
    keep: usize,
    /// Seconds between two snapshots of one page.
    interval: i64,
    /// Who is editing: recorded on the snapshots this session keeps.
    author: Option<String>,
}

impl Default for SnapshotState {
    fn default() -> Self {
        Self {
            last: BTreeMap::new(),
            keep: DEFAULT_KEEP,
            interval: MIN_INTERVAL_SECS,
            author: None,
        }
    }
}

fn extension(rel: &str) -> Option<&'static str> {
    let ext = rel.rsplit_once('.')?.1;
    if ext.eq_ignore_ascii_case("md") {
        Some("md")
    } else if ext.eq_ignore_ascii_case("notecraft") {
        Some("notecraft")
    } else {
        None
    }
}

/// True when `op` moves the history folder of `key` (so two pages cannot move one folder).
fn is_move_from(op: &Op, key: &str) -> bool {
    matches!(op, Op::Fs(crate::undo::FsOp::Move { from, .. }) if from.ends_with(&format!("/{key}")))
}

fn id_of(text: &str) -> Option<String> {
    parse_frontmatter(text)?.notecraft("id").map(str::to_owned)
}

/// The text of a version for the pane: no frontmatter, no canvas block.
fn preview_of(text: &str) -> String {
    let start = parse_frontmatter(text).map_or(0, |fm| fm.span.end.min(text.len()));
    let end = find_canvas_block(text).map_or(text.len(), |block| block.block.start);
    let body = text.get(start..end.max(start)).unwrap_or_default();
    let mut cut = body.len().min(MAX_PREVIEW_BYTES);
    while !body.is_char_boundary(cut) {
        cut -= 1;
    }
    body.get(..cut).unwrap_or_default().trim().to_owned()
}

impl Session {
    /// How many snapshots are kept per page.
    pub fn versions_keep(&self) -> usize {
        self.snapshots.keep
    }

    /// Keep this many snapshots per page (1 to 500; the default is 50).
    pub fn set_versions_keep(&mut self, keep: usize) {
        self.snapshots.keep = keep.clamp(1, MAX_KEEP);
    }

    /// Seconds between two snapshots of one page (the default is 600).
    pub fn versions_interval_secs(&self) -> i64 {
        self.snapshots.interval
    }

    /// Keep at most one snapshot per page in this many seconds (60 to 86,400; the default is
    /// 600).
    pub fn set_versions_interval_secs(&mut self, secs: i64) {
        self.snapshots.interval = secs.clamp(MIN_INTERVAL_SETTING_SECS, MAX_INTERVAL_SETTING_SECS);
    }

    /// The name recorded as the author of what this session saves (`[history] author`).
    pub fn author(&self) -> Option<&str> {
        self.snapshots.author.as_deref()
    }

    /// Set the author name (`None` or a blank name records none).
    pub fn set_author(&mut self, name: Option<&str>) {
        self.snapshots.author = name.and_then(clean_author);
    }

    /// The Page Versions pane state.
    pub fn versions(&self) -> &VersionsState {
        &self.versions
    }

    /// `secs` (seconds since the Unix epoch) as `11/5/2026 3:07 PM` in the clock's zone, for
    /// the lists of versions and deleted items.
    pub fn time_text(&self, secs: i64) -> String {
        let offset = self.clock.offset_minutes();
        Stamp::from_unix(secs.saturating_add(i64::from(offset) * 60))
            .map_or_else(String::new, |stamp| stamp.date_time())
    }

    /// Close the Page Versions, Recycle Bin, and Templates panes (the search and Tags Summary
    /// panes call this when they open).
    pub(crate) fn close_history_panes(&mut self) {
        self.close_other_panes(None);
    }

    /// Close the search, Tags Summary, and the panes of `panes.rs`, except `keep`.
    pub(crate) fn close_side_panes(&mut self, keep: Option<Pane>) {
        self.search.open = false;
        self.tag_summary.open = false;
        self.close_other_panes(keep);
    }

    fn close_other_panes(&mut self, keep: Option<Pane>) {
        if keep != Some(Pane::Versions) {
            self.versions.open = false;
        }
        if keep != Some(Pane::Recycle) {
            self.recycle.open = false;
            self.recycle.confirm_empty = false;
        }
        if keep != Some(Pane::Templates) {
            self.templates_pane.open = false;
        }
    }

    /// The folder, history key, and extension for the snapshots of `page_id`, from its text.
    fn version_target(&self, page_id: &str) -> Option<(std::path::PathBuf, String, &'static str)> {
        let (notebook, root, rel) = self.page_location(page_id)?;
        if self.loose.contains_key(&notebook) {
            return None;
        }
        let ext = extension(&rel)?;
        let id = self.page_text(page_id).and_then(id_of);
        Some((root, history_key(id.as_deref(), &rel), ext))
    }

    /// The save path is about to replace `old` (what the file holds) with `new`: keep `old` as
    /// a version unless one was kept in the last ten minutes. Never fails the save.
    ///
    /// The author of `old` is whoever saved the file last, which the history folder records
    /// (`saver.author`); a page with no record yet is taken to be the current author's. The
    /// current author then becomes the recorded saver of the file this save writes.
    pub(super) fn snapshot_before_overwrite(&mut self, page_id: &str, old: &str, new: &str) {
        let id = id_of(new).or_else(|| id_of(old));
        let place = self.history_place(page_id, id.as_deref());
        let by = place
            .as_ref()
            .and_then(|(root, key, _)| saver(root, key))
            .or_else(|| self.snapshots.author.clone());
        self.take_snapshot(page_id, old, id, false, by);
        if let (Some((root, key, _)), Some(me)) = (place, self.snapshots.author.as_deref()) {
            if let Err(err) = set_saver(&root, &key, me) {
                tracing::warn!(page = %page_id, "cannot record who saved the page: {err}");
            }
        }
    }

    /// The history folder moves that keep the versions of `.md` pages through a step that
    /// renames or moves files (`renames`: old path to new path, a file or a folder). A `.md`
    /// page has no `notecraft.id`, so its history key is a hash of its path; when the path
    /// changes, `.notecraft/history/<old key>` becomes `<new key>` in the same undo step. A
    /// folder already at the new key is left alone (it holds the history of another page).
    /// A `.notecraft` page is keyed by its id and needs nothing.
    pub(super) fn history_rekeys(
        &self,
        notebook: &str,
        root: &std::path::Path,
        renames: &[(String, String)],
    ) -> Vec<Op> {
        let mut ops = Vec::new();
        for page in self.plan_pages(notebook, renames, false) {
            if page.old == page.new || extension(&page.new) != Some("md") {
                continue;
            }
            let from = history_key(None, &page.old);
            let to = history_key(None, &page.new);
            if from == to || ops.iter().any(|op| is_move_from(op, &from)) {
                continue;
            }
            let dir = |key: &str| format!(".notecraft/history/{key}");
            if root.join(dir(&from)).is_dir() && !root.join(dir(&to)).exists() {
                ops.push(Op::Fs(crate::undo::FsOp::Move {
                    notebook: notebook.to_owned(),
                    from: dir(&from),
                    to: dir(&to),
                }));
            }
        }
        ops
    }

    /// The notebook folder, history key, and extension for page `page_id` whose `notecraft.id`
    /// is `id`, or `None` for a page that keeps no versions (opened on its own, or of a kind
    /// that is neither `.md` nor `.notecraft`).
    fn history_place(
        &self,
        page_id: &str,
        id: Option<&str>,
    ) -> Option<(std::path::PathBuf, String, &'static str)> {
        let (notebook, root, rel) = self.page_location(page_id)?;
        if self.loose.contains_key(&notebook) {
            return None;
        }
        Some((root, history_key(id, &rel), extension(&rel)?))
    }

    /// Keep `text` as a version of `page_id`. With `force`, the ten minute rule is skipped.
    /// Returns whether the text is kept now (a copy of it was written or already newest).
    fn take_snapshot(
        &mut self,
        page_id: &str,
        text: &str,
        id: Option<String>,
        force: bool,
        author: Option<String>,
    ) -> bool {
        let Some((notebook, root, rel)) = self.page_location(page_id) else {
            return false;
        };
        // A page opened on its own has no notebook folder to keep versions in.
        if self.loose.contains_key(&notebook) {
            return false;
        }
        let Some(ext) = extension(&rel) else {
            return false;
        };
        let Some(now) = self.clock.unix_now() else {
            return false;
        };
        let key = history_key(id.as_deref(), &rel);
        let slot = format!("{notebook}/{key}");
        if !force {
            let last = match self.snapshots.last.get(&slot) {
                Some(taken) => Some(*taken),
                None => list_versions(&root, &key, ext).first().map(|v| v.taken),
            };
            if last.is_some_and(|taken| now.saturating_sub(taken) < self.snapshots.interval) {
                self.snapshots.last.insert(slot, last.unwrap_or(now));
                return false;
            }
        }
        let keep = self.snapshots.keep;
        match write_version_by(&root, &key, ext, now, text, keep, author.as_deref()) {
            Ok(Snapshot::Written(_) | Snapshot::Duplicate) => {
                self.snapshots.last.insert(slot, now);
                self.versions.generation = self.versions.generation.wrapping_add(1);
                true
            }
            Ok(Snapshot::TooLarge) => {
                tracing::warn!(page = %page_id, "page is too large to keep a version");
                false
            }
            Err(err) => {
                tracing::warn!(page = %page_id, "cannot keep a version of the page: {err}");
                false
            }
        }
    }

    /// The versions of page `page_id`, newest first.
    pub fn page_versions(&self, page_id: &str) -> Vec<Version> {
        match self.version_target(page_id) {
            Some((root, key, ext)) => list_versions(&root, &key, ext),
            None => Vec::new(),
        }
    }

    /// Read the lists the open panes show again when what they depend on changed: the page
    /// shown, a save of it, a version added, restored, or deleted; the notebook shown and any
    /// change to its trash. Cheap when nothing changed. Called after every command and every
    /// frame of the app.
    pub fn refresh_panes(&mut self) {
        self.refresh_versions();
        self.refresh_recycle();
        self.refresh_templates();
    }

    fn refresh_versions(&mut self) {
        if !self.versions.open {
            return;
        }
        let page = self.selection.page.clone();
        let saves = page
            .as_deref()
            .and_then(|p| self.saving.save_seq.get(p))
            .copied()
            .unwrap_or(0);
        let seen = page.clone().map(|p| (p, saves, self.versions.generation));
        if seen == self.versions.seen {
            return;
        }
        let rows = page
            .as_deref()
            .map(|p| self.page_versions(p))
            .unwrap_or_default();
        let state = &mut self.versions;
        if state.page != page {
            state.selected = None;
            state.preview = None;
            state.view = None;
        }
        if state
            .selected
            .as_ref()
            .is_some_and(|file| !rows.iter().any(|v| &v.file == file))
        {
            state.selected = None;
            state.preview = None;
            state.view = None;
        }
        state.page = page;
        state.rows = rows;
        state.seen = seen;
    }

    /// `history.page_versions`: show the pane for the page shown.
    pub(crate) fn open_versions(&mut self) {
        self.close_side_panes(Some(Pane::Versions));
        self.versions.open = true;
        self.versions.seen = None;
        self.refresh_versions();
        self.mark_changed();
    }

    /// Show version `file` of the page shown, read-only, in the pane.
    pub fn select_version(&mut self, file: &str) -> Result<(), EditError> {
        let page = self.page_for_versions()?;
        let Some((root, key, _)) = self.version_target(&page) else {
            return Err(EditError("this page has no versions".to_owned()));
        };
        let Some(text) = read_version(&root, &key, file) else {
            return Err(EditError("that version cannot be read".to_owned()));
        };
        self.versions.selected = Some(file.to_owned());
        self.versions.preview = Some(preview_of(&text));
        self.versions.view = Some(std::sync::Arc::new(super::PageView::from_text(&text)));
        self.mark_changed();
        Ok(())
    }

    fn page_for_versions(&self) -> Result<String, EditError> {
        self.selection
            .page
            .clone()
            .ok_or_else(|| EditError("no page is shown".to_owned()))
    }

    /// Make version `file` the page shown, as one undo step. The text the page has now is kept
    /// as a version first. A read-only page, a page with an outside change to settle, a
    /// version of the other page kind, and a version whose ink data cannot be read are
    /// refused.
    pub fn restore_version(&mut self, file: &str) -> Result<(), EditError> {
        let page = self.page_for_versions()?;
        if self.page_is_read_only(&page) {
            return Err(EditError("this page is read-only".to_owned()));
        }
        if self.saving.conflicts.contains_key(&page) {
            return Err(EditError(
                "settle the outside change to this page first".to_owned(),
            ));
        }
        let Some((root, key, ext)) = self.version_target(&page) else {
            return Err(EditError("this page has no versions".to_owned()));
        };
        let Some(after) = read_version(&root, &key, file) else {
            return Err(EditError("that version cannot be read".to_owned()));
        };
        if !list_versions(&root, &key, ext)
            .iter()
            .any(|v| v.file == file)
        {
            return Err(EditError(
                "that version is not of this kind of page".to_owned(),
            ));
        }
        if read_canvas(&after).problem.is_some() {
            return Err(EditError(
                "that version holds ink data that cannot be read".to_owned(),
            ));
        }
        let Some(Ok(before)) = self.file_text(&page) else {
            return Err(EditError("this page cannot be restored now".to_owned()));
        };
        if before == after {
            return Ok(());
        }
        // Keep what the page holds now, so the restore can be undone from the list as well.
        let id = id_of(&before);
        let me = self.snapshots.author.clone();
        self.take_snapshot(&page, &before, id, true, me);
        let tx =
            Transaction::new(Scope::Page(page.clone()), "Restore version").with(Op::SetPageFile {
                page: page.clone(),
                before,
                after,
            });
        if !self.commit(tx) {
            return Err(EditError(
                "the version could not be restored; nothing was changed".to_owned(),
            ));
        }
        self.versions.selected = None;
        self.versions.preview = None;
        self.versions.view = None;
        self.versions.generation = self.versions.generation.wrapping_add(1);
        Ok(())
    }

    /// Permanently remove version `file` of the page shown.
    pub fn delete_version(&mut self, file: &str) -> Result<(), EditError> {
        let page = self.page_for_versions()?;
        let Some((root, key, _)) = self.version_target(&page) else {
            return Err(EditError("this page has no versions".to_owned()));
        };
        delete_version(&root, &key, file)
            .map_err(|err| EditError(format!("cannot delete that version: {err}")))?;
        if self.versions.selected.as_deref() == Some(file) {
            self.versions.selected = None;
            self.versions.preview = None;
            self.versions.view = None;
        }
        self.versions.generation = self.versions.generation.wrapping_add(1);
        self.refresh_versions();
        self.mark_changed();
        Ok(())
    }
}

#[cfg(test)]
#[path = "page_versions_tests.rs"]
mod tests;
