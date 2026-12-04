//! Page versions: snapshots of a page file kept under `.notecraft/history/<key>/` before it is
//! overwritten (docs/markdown.md section 10, build_plan/05 PR 3.5).
//!
//! A snapshot is a copy of the whole page file named `<seconds>.<ext>`, where `seconds` is the
//! time it was taken (seconds since the Unix epoch) and `ext` is the page file's extension
//! (`md` or `notecraft`). Other files in the same folder (the `original-*.bak`,
//! `canvas-unreadable-*`, and `before-convert-*` copies that conversions keep) do not have that
//! name shape, so they are never listed, restored, deleted, or pruned here.
//!
//! The folder name `<key>` comes from [`history_key`]: the page's `notecraft.id` when it has
//! one, else a stable key made from its path in the notebook. Everything here is bounded and
//! returns errors instead of panicking; the caller logs a failure and carries on, because a
//! snapshot must never block a save.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::notebook_dir::NOTEBOOK_DIR_NAME;

/// Snapshots kept per page unless the caller says otherwise (OneNote keeps versions for a
/// limited time; NoteCraft counts them).
pub const DEFAULT_KEEP: usize = 50;
/// Most snapshots per page a setting can ask for.
pub const MAX_KEEP: usize = 500;
/// At most one snapshot per page in this many seconds.
pub const MIN_INTERVAL_SECS: i64 = 600;
/// Shortest snapshot interval a setting can ask for, in seconds.
pub const MIN_INTERVAL_SETTING_SECS: i64 = 60;
/// Longest snapshot interval a setting can ask for, in seconds.
pub const MAX_INTERVAL_SETTING_SECS: i64 = 86_400;
/// Longest author name kept, in bytes.
pub const MAX_AUTHOR_BYTES: usize = 120;
/// The sidecar that names who wrote a snapshot is the snapshot's name plus this.
const AUTHOR_SUFFIX: &str = ".author";
/// The file in a history folder that names who saved the page file last.
const SAVER_FILE: &str = "saver.author";
/// A page file larger than this is not snapshotted (the log says so).
pub const MAX_SNAPSHOT_BYTES: usize = 8 * 1024 * 1024;
/// Entries read from one history folder; the rest are ignored.
const MAX_ENTRIES: usize = 4096;
/// Longest folder key.
const MAX_KEY_LEN: usize = 96;

/// One snapshot of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// File name inside the page's history folder, for example `1793976000.md`.
    pub file: String,
    /// When it was taken, in seconds since the Unix epoch.
    pub taken: i64,
    /// Size in bytes.
    pub size: u64,
    /// Who wrote this version (OneNote shows the author of each version), from the sidecar
    /// `<file>.author`. `None` for a snapshot kept before authors were recorded, or one whose
    /// sidecar cannot be read.
    pub author: Option<String>,
}

/// An author name made safe to store: control characters and line breaks become spaces, the
/// ends are trimmed, and it is cut at [`MAX_AUTHOR_BYTES`] on a character boundary. `None`
/// when nothing is left.
pub fn clean_author(name: &str) -> Option<String> {
    let flat: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut flat = flat.trim().to_owned();
    while flat.len() > MAX_AUTHOR_BYTES {
        flat.pop();
    }
    let flat = flat.trim().to_owned();
    (!flat.is_empty()).then_some(flat)
}

/// Read a small author sidecar: bounded and lenient (a missing or unreadable file is `None`).
fn read_author_file(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 4 * MAX_AUTHOR_BYTES as u64 {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    clean_author(text.lines().next().unwrap_or_default())
}

/// Who saved the page file with history `key` last, as [`set_saver`] recorded it.
pub fn saver(root: &Path, key: &str) -> Option<String> {
    if !plain_key(key) {
        return None;
    }
    read_author_file(&history_dir(root, key).join(SAVER_FILE))
}

/// Record that `author` saved the page file with history `key`. Nothing is written when the
/// name is already there. A failure is returned for the caller to log.
pub fn set_saver(root: &Path, key: &str, author: &str) -> io::Result<()> {
    let Some(author) = clean_author(author) else {
        return Ok(());
    };
    if !plain_key(key) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a history key",
        ));
    }
    if saver(root, key).as_deref() == Some(author.as_str()) {
        return Ok(());
    }
    let dir = history_dir(root, key);
    fs::create_dir_all(&dir)?;
    craft_atomic::atomic_write(&dir.join(SAVER_FILE), author.as_bytes())
}

/// FNV-1a 64 of `text`, as 16 hex digits.
fn fnv(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The folder name for a page's snapshots: `id` (the page's `notecraft.id`) made safe for any
/// file system, or, for a page with no id (every `.md` page, and a `.notecraft` page that has
/// not been saved yet), `path-<hash>` where the hash is of the page's path inside the notebook
/// with `/` separators. A page without an id loses its history when it is renamed or moved,
/// because its path is its only identity.
pub fn history_key(id: Option<&str>, rel: &str) -> String {
    let id = id.map(str::trim).filter(|id| !id.is_empty());
    if let Some(id) = id {
        let safe: String = id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(MAX_KEY_LEN)
            .collect();
        // Ids that differ only in unsafe characters must not share a folder.
        if safe == id {
            return safe;
        }
        return format!("{safe}-{}", &fnv(id)[..8]);
    }
    format!("path-{}", fnv(&rel.replace('\\', "/")))
}

/// The folder holding the snapshots of the page with `key`.
pub fn history_dir(root: &Path, key: &str) -> PathBuf {
    root.join(NOTEBOOK_DIR_NAME).join("history").join(key)
}

/// True when `key` is a folder name [`history_key`] could have made.
fn plain_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_KEY_LEN + 9
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// `<seconds>.<ext>` read back, for a snapshot file name only.
fn parse_name(name: &str) -> Option<(i64, &str)> {
    let (stem, ext) = name.split_once('.')?;
    if !matches!(ext, "md" | "notecraft") {
        return None;
    }
    if stem.is_empty() || stem.len() > 12 || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((stem.parse().ok()?, ext))
}

/// The snapshots of the page with `key` whose extension is `ext`, newest first. A missing
/// folder is an empty list.
pub fn list_versions(root: &Path, key: &str, ext: &str) -> Vec<Version> {
    if !plain_key(key) {
        return Vec::new();
    }
    let Ok(read) = fs::read_dir(history_dir(root, key)) else {
        return Vec::new();
    };
    let mut found: Vec<Version> = read
        .take(MAX_ENTRIES)
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let file = entry.file_name().into_string().ok()?;
            let (taken, found_ext) = parse_name(&file)?;
            if found_ext != ext {
                return None;
            }
            let meta = entry.metadata().ok()?;
            meta.is_file().then_some(Version {
                file,
                taken,
                size: meta.len(),
                author: None,
            })
        })
        .collect();
    let dir = history_dir(root, key);
    for version in &mut found {
        version.author = read_author_file(&dir.join(format!("{}{AUTHOR_SUFFIX}", version.file)));
    }
    found.sort_by(|a, b| b.taken.cmp(&a.taken).then_with(|| b.file.cmp(&a.file)));
    found
}

/// The text of snapshot `file` of the page with `key`, or `None` when it is not a snapshot
/// name, is gone, is not UTF-8, or is over [`MAX_SNAPSHOT_BYTES`].
pub fn read_version(root: &Path, key: &str, file: &str) -> Option<String> {
    if !plain_key(key) || parse_name(file).is_none() {
        return None;
    }
    let path = history_dir(root, key).join(file);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_SNAPSHOT_BYTES as u64 {
        return None;
    }
    fs::read_to_string(path).ok()
}

/// Remove snapshot `file` of the page with `key`. A name that is not a snapshot name is
/// refused, so nothing else in the folder can be deleted through here.
pub fn delete_version(root: &Path, key: &str, file: &str) -> io::Result<()> {
    if !plain_key(key) || parse_name(file).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a version file",
        ));
    }
    let dir = history_dir(root, key);
    fs::remove_file(dir.join(file))?;
    // The author sidecar goes with it; one that is already gone is no error.
    let _ = fs::remove_file(dir.join(format!("{file}{AUTHOR_SUFFIX}")));
    Ok(())
}

/// What [`write_version`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    /// A new snapshot with this file name.
    Written(String),
    /// The newest snapshot already holds these bytes.
    Duplicate,
    /// The page file is over [`MAX_SNAPSHOT_BYTES`].
    TooLarge,
}

/// Write `text` as a new snapshot of the page with `key`, taken at `taken` (seconds since the
/// Unix epoch), then keep only the newest `keep` snapshots of that extension (at least one).
/// Nothing is written when the newest snapshot already holds exactly this text. A name
/// already in use (two snapshots in one second) moves on to the next second.
pub fn write_version(
    root: &Path,
    key: &str,
    ext: &str,
    taken: i64,
    text: &str,
    keep: usize,
) -> io::Result<Snapshot> {
    write_version_by(root, key, ext, taken, text, keep, None)
}

/// [`write_version`] that also records `author` (who wrote `text`) in the sidecar
/// `<file>.author` beside the snapshot. A sidecar that cannot be written is logged and does
/// not fail the snapshot.
pub fn write_version_by(
    root: &Path,
    key: &str,
    ext: &str,
    taken: i64,
    text: &str,
    keep: usize,
    author: Option<&str>,
) -> io::Result<Snapshot> {
    if !plain_key(key) || !matches!(ext, "md" | "notecraft") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a history key",
        ));
    }
    if text.len() > MAX_SNAPSHOT_BYTES {
        return Ok(Snapshot::TooLarge);
    }
    let existing = list_versions(root, key, ext);
    if let Some(newest) = existing.first() {
        if newest.size == text.len() as u64
            && read_version(root, key, &newest.file).as_deref() == Some(text)
        {
            return Ok(Snapshot::Duplicate);
        }
    }
    let dir = history_dir(root, key);
    fs::create_dir_all(&dir)?;
    let mut seconds = taken.clamp(0, 999_999_999_999);
    // Never reuse a name, and never sort a new snapshot before an older one.
    if let Some(newest) = existing.first() {
        seconds = seconds.max(newest.taken.saturating_add(1));
    }
    let mut name = format!("{seconds}.{ext}");
    let mut tries = 0;
    while dir.join(&name).exists() && tries < 16 {
        seconds = seconds.saturating_add(1);
        name = format!("{seconds}.{ext}");
        tries += 1;
    }
    craft_atomic::atomic_write(&dir.join(&name), text.as_bytes())?;
    if let Some(author) = author.and_then(clean_author) {
        let side = dir.join(format!("{name}{AUTHOR_SUFFIX}"));
        if let Err(err) = craft_atomic::atomic_write(&side, author.as_bytes()) {
            tracing::warn!(file = %name, "cannot record the author of a page version: {err}");
        }
    }
    prune(root, key, ext, keep);
    Ok(Snapshot::Written(name))
}

/// Delete the oldest snapshots of the page with `key` and extension `ext` until `keep` (at
/// least one) remain. A failure to delete one is logged and skipped.
pub fn prune(root: &Path, key: &str, ext: &str, keep: usize) {
    let keep = keep.max(1);
    for old in list_versions(root, key, ext).into_iter().skip(keep) {
        if let Err(err) = delete_version(root, key, &old.file) {
            tracing::warn!(file = %old.file, "cannot prune a page version: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::TempDir::new().unwrap()
    }

    #[test]
    fn keys_use_the_id_or_a_stable_path_hash() {
        assert_eq!(history_key(Some("pg_8f3a"), "A/B.notecraft"), "pg_8f3a");
        let unsafe_id = history_key(Some("a/b"), "x.md");
        assert!(unsafe_id.starts_with("a_b-") && plain_key(&unsafe_id));
        assert_ne!(unsafe_id, history_key(Some("a\\b"), "x.md"));
        let path_key = history_key(None, "Work/Alpha.md");
        assert_eq!(path_key, history_key(Some("  "), "Work\\Alpha.md"));
        assert!(path_key.starts_with("path-") && plain_key(&path_key));
        assert_ne!(path_key, history_key(None, "Work/Beta.md"));
        // An absurdly long id is cut.
        assert!(history_key(Some(&"x".repeat(500)), "a.md").len() <= MAX_KEY_LEN + 9);
    }

    #[test]
    fn write_list_read_and_delete() {
        let d = dir();
        let r = d.path();
        assert!(list_versions(r, "k", "md").is_empty());
        let a = write_version(r, "k", "md", 1000, "one", 50).unwrap();
        assert_eq!(a, Snapshot::Written("1000.md".into()));
        write_version(r, "k", "md", 2000, "two", 50).unwrap();
        let list = list_versions(r, "k", "md");
        assert_eq!(
            list.iter().map(|v| v.taken).collect::<Vec<_>>(),
            [2000, 1000]
        );
        assert_eq!(list[0].size, 3);
        assert_eq!(read_version(r, "k", "1000.md").as_deref(), Some("one"));
        // Another extension is a different page kind.
        assert!(list_versions(r, "k", "notecraft").is_empty());
        delete_version(r, "k", "1000.md").unwrap();
        assert_eq!(list_versions(r, "k", "md").len(), 1);
    }

    #[test]
    fn identical_text_is_not_kept_twice_and_names_never_collide() {
        let d = dir();
        let r = d.path();
        write_version(r, "k", "md", 1000, "same", 50).unwrap();
        assert_eq!(
            write_version(r, "k", "md", 5000, "same", 50).unwrap(),
            Snapshot::Duplicate
        );
        // A clock that went backwards still sorts the new snapshot last.
        let w = write_version(r, "k", "md", 10, "other", 50).unwrap();
        assert_eq!(w, Snapshot::Written("1001.md".into()));
        let w = write_version(r, "k", "md", 1001, "third", 50).unwrap();
        assert_eq!(w, Snapshot::Written("1002.md".into()));
    }

    #[test]
    fn pruning_keeps_the_newest() {
        let d = dir();
        let r = d.path();
        for n in 0..8 {
            write_version(r, "k", "md", 100 + n, &format!("v{n}"), 5).unwrap();
        }
        let list = list_versions(r, "k", "md");
        assert_eq!(list.len(), 5);
        assert_eq!(list.last().map(|v| v.taken), Some(103));
        assert_eq!(read_version(r, "k", &list[0].file).as_deref(), Some("v7"));
        // Keep is at least one.
        prune(r, "k", "md", 0);
        assert_eq!(list_versions(r, "k", "md").len(), 1);
    }

    #[test]
    fn other_files_in_the_folder_are_never_touched() {
        let d = dir();
        let r = d.path();
        let folder = history_dir(r, "k");
        fs::create_dir_all(&folder).unwrap();
        for name in [
            "original-00ff.bak",
            "before-convert-1.notecraft",
            "12.txt",
            "x1.md",
        ] {
            fs::write(folder.join(name), "keep").unwrap();
        }
        for n in 0..4 {
            write_version(r, "k", "md", 10 + n, &format!("{n}"), 2).unwrap();
        }
        assert_eq!(list_versions(r, "k", "md").len(), 2);
        assert!(delete_version(r, "k", "original-00ff.bak").is_err());
        assert!(delete_version(r, "k", "../k/12.md").is_err());
        assert!(delete_version(r, "../k", "12.md").is_err());
        assert!(read_version(r, "k", "x1.md").is_none());
        for name in ["original-00ff.bak", "before-convert-1.notecraft", "12.txt"] {
            assert!(folder.join(name).is_file(), "{name} was removed");
        }
    }

    #[test]
    fn a_page_over_the_cap_is_not_snapshotted() {
        let d = dir();
        let big = "x".repeat(MAX_SNAPSHOT_BYTES + 1);
        assert_eq!(
            write_version(d.path(), "k", "md", 1, &big, 50).unwrap(),
            Snapshot::TooLarge
        );
        assert!(list_versions(d.path(), "k", "md").is_empty());
    }

    #[test]
    fn authors_are_kept_beside_a_snapshot_and_go_with_it() {
        let d = dir();
        let r = d.path();
        write_version_by(r, "k", "md", 10, "one", 50, Some("Ada Lovelace")).unwrap();
        write_version(r, "k", "md", 20, "two", 50).unwrap();
        let list = list_versions(r, "k", "md");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].author, None, "an old snapshot has no author");
        assert_eq!(list[1].author.as_deref(), Some("Ada Lovelace"));
        // The sidecar is not a version, and deleting the version deletes it.
        assert!(history_dir(r, "k").join("10.md.author").is_file());
        delete_version(r, "k", "10.md").unwrap();
        assert!(!history_dir(r, "k").join("10.md.author").exists());
        // Pruning removes the sidecars of the pruned snapshots.
        for n in 0..4 {
            write_version_by(r, "k", "md", 100 + n, &format!("{n}"), 2, Some("B")).unwrap();
        }
        let names: Vec<String> = fs::read_dir(history_dir(r, "k"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names.iter().filter(|n| n.ends_with(".author")).count(), 2);
    }

    #[test]
    fn author_names_are_cleaned_bounded_and_read_leniently() {
        assert_eq!(clean_author("  Ana\r\nB  ").as_deref(), Some("Ana  B"));
        assert_eq!(clean_author("\n\t "), None);
        let long = "\u{e9}".repeat(200);
        let cut = clean_author(&long).unwrap();
        assert!(cut.len() <= MAX_AUTHOR_BYTES && cut.chars().all(|c| c == '\u{e9}'));
        // A hostile sidecar (huge, or not text) reads as no author.
        let d = dir();
        let r = d.path();
        write_version(r, "k", "md", 1, "x", 50).unwrap();
        write_version(r, "k", "md", 2, "y", 50).unwrap();
        let folder = history_dir(r, "k");
        fs::write(folder.join("1.md.author"), vec![b'a'; 100_000]).unwrap();
        fs::write(folder.join("2.md.author"), [0xff, 0xfe, 0x00]).unwrap();
        assert!(list_versions(r, "k", "md")
            .iter()
            .all(|v| v.author.is_none()));
    }

    #[test]
    fn the_saver_is_recorded_once_and_read_back() {
        let d = dir();
        let r = d.path();
        assert_eq!(saver(r, "k"), None);
        set_saver(r, "k", " Sam ").unwrap();
        assert_eq!(saver(r, "k").as_deref(), Some("Sam"));
        set_saver(r, "k", "Kim").unwrap();
        assert_eq!(saver(r, "k").as_deref(), Some("Kim"));
        set_saver(r, "k", "   ").unwrap();
        assert_eq!(saver(r, "k").as_deref(), Some("Kim"));
        assert!(set_saver(r, "../k", "x").is_err());
        assert_eq!(saver(r, "../k"), None);
        // The saver file is never listed as a version.
        assert!(list_versions(r, "k", "md").is_empty());
    }
}
