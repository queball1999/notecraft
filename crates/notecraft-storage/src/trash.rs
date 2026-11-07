//! The notebook trash: reading `.notecraft/trash/` back for the Notebook Recycle Bin (docs/
//! markdown.md section 10, build_plan/05 PR 3.5).
//!
//! A deleted page or section is moved to `.notecraft/trash/<seconds>-<n>/<name>` with an
//! `origin.toml` beside it (written by the engine when it deletes, see
//! [`crate::structure::render_trash_note`]). A slot folder with no `origin.toml` is not a
//! deleted item: it holds something an undone create left for a redo, so it is not listed.
//! Both kinds age out the same way ([`purge_older_than`]).
//!
//! Reading is lenient and bounded; removal goes through checked slot names, so nothing outside
//! `.notecraft/trash/` can be removed from here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use toml::Table;

use crate::notebook_dir::NOTEBOOK_DIR_NAME;

/// Deleted items older than this many days are removed when a notebook opens (OneNote keeps
/// them for 60 days).
pub const KEEP_DAYS: u64 = 60;
/// Slot folders read; the rest are ignored.
const MAX_SLOTS: usize = 5000;
/// Largest `origin.toml` read.
const MAX_NOTE_BYTES: u64 = 16 * 1024;

/// What was deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrashKind {
    Page,
    Section,
    Group,
}

impl TrashKind {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "page" => Some(Self::Page),
            "section" => Some(Self::Section),
            "group" => Some(Self::Group),
            _ => None,
        }
    }

    /// The word shown to the user.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Page => "Page",
            Self::Section => "Section",
            Self::Group => "Section group",
        }
    }
}

/// One deleted item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashItem {
    /// The slot folder name, for example `1793976000-0`. It identifies the item.
    pub slot: String,
    /// The item's own file or folder name inside the slot.
    pub name: String,
    /// Where it was, relative to the notebook, with `/` separators.
    pub original: String,
    pub kind: TrashKind,
    /// Its position among its siblings when it was deleted.
    pub index: usize,
    /// A page's level (0 to 2).
    pub level: u8,
    /// When it was deleted, in seconds since the Unix epoch.
    pub deleted: u64,
}

impl TrashItem {
    /// The path of the item inside the notebook, with `/` separators.
    pub fn trash_path(&self) -> String {
        format!(
            "{}/{}/{}",
            crate::structure::TRASH_DIR,
            self.slot,
            self.name
        )
    }

    /// The name shown in the list: a page without its extension, else the folder name.
    pub fn title(&self) -> String {
        let base = self.original.rsplit('/').next().unwrap_or(&self.original);
        if self.kind == TrashKind::Page {
            base.rsplit_once('.')
                .map_or(base, |(stem, _)| stem)
                .to_owned()
        } else {
            base.to_owned()
        }
    }

    /// The folder the item came from, relative to the notebook (empty for the top level).
    pub fn parent(&self) -> &str {
        self.original
            .rsplit_once('/')
            .map_or("", |(parent, _)| parent)
    }
}

/// The trash folder of the notebook at `root`.
pub fn trash_dir(root: &Path) -> PathBuf {
    root.join(NOTEBOOK_DIR_NAME).join("trash")
}

/// True when `slot` looks like a slot name this program makes: `<seconds>` or `<seconds>-<n>`.
fn plain_slot(slot: &str) -> bool {
    let mut parts = slot.splitn(2, '-');
    let first = parts.next().unwrap_or("");
    let second = parts.next();
    let digits = |s: &str| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit());
    digits(first) && second.is_none_or(digits)
}

/// The seconds in a slot name.
fn slot_seconds(slot: &str) -> Option<u64> {
    if !plain_slot(slot) {
        return None;
    }
    slot.split('-').next()?.parse().ok()
}

/// `origin.toml` read back: original path, kind, index, level, and time. `None` when the note
/// is missing a path or a known kind.
fn read_note(path: &Path) -> Option<(String, TrashKind, usize, u8, u64)> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_NOTE_BYTES {
        return None;
    }
    let table: Table = toml::from_str(&fs::read_to_string(path).ok()?).ok()?;
    let original = table.get("original")?.as_str()?.trim().to_owned();
    if original.is_empty() || original.len() > 1024 {
        return None;
    }
    let kind = TrashKind::parse(table.get("kind")?.as_str()?)?;
    let number = |key: &str| {
        table
            .get(key)
            .and_then(toml::Value::as_integer)
            .and_then(|n| u64::try_from(n).ok())
    };
    let index = number("index")
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    let level = number("level")
        .and_then(|n| u8::try_from(n.min(2)).ok())
        .unwrap_or(0);
    Some((original, kind, index, level, number("deleted").unwrap_or(0)))
}

/// The deleted items of the notebook at `root`, newest first. Slots without a readable
/// `origin.toml` or without exactly one item beside it are left out.
pub fn list_trash(root: &Path) -> Vec<TrashItem> {
    let Ok(read) = fs::read_dir(trash_dir(root)) else {
        return Vec::new();
    };
    let mut items: Vec<TrashItem> = read
        .take(MAX_SLOTS)
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let slot = entry.file_name().into_string().ok()?;
            if !plain_slot(&slot) || !entry.file_type().ok()?.is_dir() {
                return None;
            }
            let dir = entry.path();
            let (original, kind, index, level, deleted) = read_note(&dir.join("origin.toml"))?;
            let name = fs::read_dir(&dir)
                .ok()?
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .find(|n| n != "origin.toml")?;
            let deleted = if deleted > 0 {
                deleted
            } else {
                slot_seconds(&slot).unwrap_or(0)
            };
            Some(TrashItem {
                slot,
                name,
                original,
                kind,
                index,
                level,
                deleted,
            })
        })
        .collect();
    items.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| b.slot.cmp(&a.slot)));
    items
}

/// Permanently remove the slot folder `slot` (and the item in it) from the trash of the
/// notebook at `root`. Only a slot name this program makes is accepted. A slot that is gone is
/// fine.
pub fn purge_slot(root: &Path, slot: &str) -> io::Result<()> {
    if !plain_slot(slot) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a trash slot",
        ));
    }
    match fs::remove_dir_all(trash_dir(root).join(slot)) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// Permanently remove every deleted item [`list_trash`] lists. Slots an undone create left
/// (no `origin.toml`) are kept, because a redo may still need them. Returns how many items
/// were removed.
pub fn empty_trash(root: &Path) -> usize {
    list_trash(root)
        .into_iter()
        .filter(|item| purge_slot(root, &item.slot).is_ok())
        .count()
}

/// Remove the slots older than `days` days at time `now` (seconds since the Unix epoch),
/// judged by the time in `origin.toml`, else by the slot name. Slots whose age cannot be
/// told are kept. Returns how many were removed.
pub fn purge_older_than(root: &Path, now: u64, days: u64) -> usize {
    let limit = days.saturating_mul(86_400);
    let Ok(read) = fs::read_dir(trash_dir(root)) else {
        return 0;
    };
    let mut removed = 0;
    for entry in read.take(MAX_SLOTS).filter_map(Result::ok) {
        let Ok(slot) = entry.file_name().into_string() else {
            continue;
        };
        if !plain_slot(&slot) || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let deleted = read_note(&entry.path().join("origin.toml"))
            .map(|note| note.4)
            .filter(|secs| *secs > 0)
            .or_else(|| slot_seconds(&slot));
        let Some(deleted) = deleted else { continue };
        if now.saturating_sub(deleted) > limit {
            match purge_slot(root, &slot) {
                Ok(()) => removed += 1,
                Err(err) => tracing::warn!(%slot, "cannot purge a trash item: {err}"),
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure::render_trash_note;

    fn put(root: &Path, slot: &str, name: &str, original: &str, kind: &str, deleted: u64) {
        let dir = trash_dir(root).join(slot);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(name), "body").unwrap();
        fs::write(
            dir.join("origin.toml"),
            render_trash_note(original, kind, 2, 1, deleted),
        )
        .unwrap();
    }

    #[test]
    fn lists_deleted_items_newest_first() {
        let d = tempfile::TempDir::new().unwrap();
        put(d.path(), "100-0", "A.md", "Work/A.md", "page", 100);
        put(d.path(), "300-0", "Work", "Work", "section", 300);
        put(d.path(), "200-1", "B.notecraft", "B.notecraft", "page", 200);
        // An undone create has no note and is not listed.
        let scratch = trash_dir(d.path()).join("999-0");
        fs::create_dir_all(&scratch).unwrap();
        fs::write(scratch.join("C.md"), "x").unwrap();
        let items = list_trash(d.path());
        let titles: Vec<String> = items.iter().map(TrashItem::title).collect();
        assert_eq!(titles, ["Work", "B", "A"]);
        assert_eq!(items[2].original, "Work/A.md");
        assert_eq!(items[2].parent(), "Work");
        assert_eq!(items[2].index, 2);
        assert_eq!(items[2].level, 1);
        assert_eq!(items[0].kind, TrashKind::Section);
        assert_eq!(items[2].trash_path(), ".notecraft/trash/100-0/A.md");
    }

    #[test]
    fn purge_removes_only_old_slots_and_keeps_the_undetermined() {
        let d = tempfile::TempDir::new().unwrap();
        let day = 86_400;
        put(d.path(), "1000-0", "Old.md", "Old.md", "page", 1000);
        put(
            d.path(),
            "5000-0",
            "New.md",
            "New.md",
            "page",
            5000 + 61 * day,
        );
        // No note: the slot name decides.
        let scratch = trash_dir(d.path()).join("1001-0");
        fs::create_dir_all(&scratch).unwrap();
        fs::write(scratch.join("Undone.md"), "x").unwrap();
        // Not a slot name this program makes: never touched.
        let alien = trash_dir(d.path()).join("keep-me");
        fs::create_dir_all(&alien).unwrap();
        let now = 1000 + 61 * day + 10;
        assert_eq!(purge_older_than(d.path(), now, KEEP_DAYS), 2);
        let left: Vec<String> = list_trash(d.path()).iter().map(TrashItem::title).collect();
        assert_eq!(left, ["New"]);
        assert!(alien.is_dir());
        // Exactly 60 days old is kept.
        put(d.path(), "7000-0", "Edge.md", "Edge.md", "page", 7000);
        assert_eq!(purge_older_than(d.path(), 7000 + 60 * day, KEEP_DAYS), 0);
        assert_eq!(
            purge_older_than(d.path(), 7000 + 60 * day + 1, KEEP_DAYS),
            1
        );
    }

    #[test]
    fn purge_slot_checks_the_name() {
        let d = tempfile::TempDir::new().unwrap();
        put(d.path(), "10-0", "A.md", "A.md", "page", 10);
        assert!(purge_slot(d.path(), "../trash").is_err());
        assert!(purge_slot(d.path(), "").is_err());
        assert!(purge_slot(d.path(), "10-0/A.md").is_err());
        assert_eq!(list_trash(d.path()).len(), 1);
        purge_slot(d.path(), "10-0").unwrap();
        purge_slot(d.path(), "10-0").unwrap();
        assert!(list_trash(d.path()).is_empty());
    }

    #[test]
    fn empty_trash_removes_the_listed_items() {
        let d = tempfile::TempDir::new().unwrap();
        put(d.path(), "10-0", "A.md", "A.md", "page", 10);
        put(d.path(), "11-0", "B.md", "B.md", "page", 11);
        assert_eq!(empty_trash(d.path()), 2);
        assert!(list_trash(d.path()).is_empty());
    }

    #[test]
    fn a_hostile_note_is_skipped() {
        let d = tempfile::TempDir::new().unwrap();
        let dir = trash_dir(d.path()).join("5-0");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("A.md"), "x").unwrap();
        fs::write(dir.join("origin.toml"), "original = 5\nkind = [").unwrap();
        assert!(list_trash(d.path()).is_empty());
    }
}
