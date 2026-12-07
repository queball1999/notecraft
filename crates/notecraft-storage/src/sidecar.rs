//! Keeping NoteCraft's data of a OneNote-format notebook outside the notebook folder
//! (docs/onenote-write.md section 21): moving an older layout out, starting a fresh sidecar
//! for a notebook copied from another computer, and giving a copy on the same computer its
//! own identity.
//!
//! Every move is copy, verify, then delete, and the marker is written between the verify and
//! the delete, so a crash leaves either the old layout whole or the new layout plus a leftover
//! `.notecraft` that the next [`prepare`] merges and removes.

use std::fs;
use std::io;
use std::path::Path;

use toml::Value;

use crate::meta::{
    legacy_dir, new_uuid, read_marker, sidecar_dir, write_marker, LOCATION_FILE_NAME,
};
use crate::notebook_dir::NOTEBOOK_FILE_NAME;
use crate::notebook_toml::read_notebook_config;
use crate::storage_kind::{StorageKind, STORAGE_KEY};
use crate::structure::write_text;

/// The conversion journal file inside the legacy folder. While it exists a conversion owns the
/// folder and [`prepare`] leaves it alone.
pub const JOURNAL_FILE_NAME: &str = "convert.journal";
/// Deepest folder nesting copied.
const MAX_DEPTH: usize = 16;
/// Most files copied in one move.
const MAX_FILES: usize = 200_000;

/// What [`prepare`] did, for the one-time message to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The older layout (data inside `.notecraft`) was moved to the sidecar folder.
    Migrated,
    /// The older layout could not be moved; the notebook still works with `.notecraft` inside.
    MigrationFailed(String),
    /// The notebook came from another computer (no sidecar here): a fresh one was started.
    FreshSidecar,
    /// The folder is a copy of another notebook on this computer: it got its own identity.
    NewIdentity,
}

impl Notice {
    /// The text shown once.
    pub fn message(&self) -> String {
        match self {
            Self::Migrated => "NoteCraft moved its own data for this notebook (the .notecraft folder) out of the notebook folder, so OneNote no longer shows a .notecraft section group.".to_owned(),
            Self::MigrationFailed(why) => format!("NoteCraft could not move its data out of the notebook's .notecraft folder ({why}). The notebook still works; OneNote may show a .notecraft section group until it is moved."),
            Self::FreshSidecar => "This notebook came from another computer. NoteCraft started a fresh search index and an empty page history for it here.".to_owned(),
            Self::NewIdentity => "This folder is a copy of another notebook on this computer. NoteCraft gave it its own identity, with a fresh search index and an empty page history.".to_owned(),
        }
    }
}

/// True when the `.notecraft/notebook.toml` of `root` says the notebook is stored in OneNote
/// format (the older layout, before the marker existed).
pub fn legacy_layout_is_onenote(root: &Path) -> bool {
    let (config, _) = read_notebook_config(&legacy_dir(root).join(NOTEBOOK_FILE_NAME));
    config
        .extra
        .get(STORAGE_KEY)
        .and_then(Value::as_str)
        .and_then(StorageKind::from_id)
        == Some(StorageKind::OneNote)
}

/// Bring the data of the OneNote-format notebook at `root` to where it belongs. Safe to call on
/// every open and on a folder of any kind (a Markdown notebook is left alone). Never fails: a
/// problem becomes a notice and the notebook keeps working.
pub fn prepare(root: &Path) -> Vec<Notice> {
    let mut notices = Vec::new();
    let legacy = legacy_dir(root);
    if legacy.join(JOURNAL_FILE_NAME).exists() {
        // A conversion owns the folder; its recovery runs first.
        return notices;
    }
    match read_marker(root) {
        None => {
            if legacy.is_dir() && legacy_layout_is_onenote(root) {
                match migrate_legacy(root) {
                    Ok(()) => notices.push(Notice::Migrated),
                    Err(why) => {
                        tracing::warn!("cannot move the data out of {}: {why}", legacy.display());
                        notices.push(Notice::MigrationFailed(why.to_string()));
                    }
                }
            }
        }
        Some(marker) => {
            if let Some(notice) = check_location(root, &marker.uuid) {
                notices.push(notice);
            }
            if legacy.is_dir() {
                // A leftover of an interrupted move or conversion: merge what is missing and
                // remove it.
                let target = crate::meta::meta_dir(root);
                match merge_and_remove(&legacy, &target) {
                    Ok(()) => {}
                    Err(why) => {
                        tracing::warn!("cannot merge {}: {why}", legacy.display());
                        notices.push(Notice::MigrationFailed(why.to_string()));
                    }
                }
            }
        }
    }
    notices
}

/// Move the older layout: copy `.notecraft` to a new sidecar folder, verify, write the marker,
/// then delete `.notecraft`.
fn migrate_legacy(root: &Path) -> io::Result<()> {
    let legacy = legacy_dir(root);
    let uuid = new_uuid();
    let side = sidecar_dir(&uuid);
    fs::create_dir_all(&side)?;
    let done = (|| {
        write_location(&side, root)?;
        copy_tree_verified(&legacy, &side, 0, &mut 0)?;
        write_marker(root, &uuid).map_err(|e| io::Error::other(e.to_string()))
    })();
    if let Err(err) = done {
        // Nothing was deleted yet; the new folder is dropped and the old layout stays.
        let _ = fs::remove_dir_all(&side);
        return Err(err);
    }
    fs::remove_dir_all(&legacy)
}

/// Copy what `target` lacks from `legacy`, verify, and remove `legacy`.
fn merge_and_remove(legacy: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target)?;
    copy_tree_verified(legacy, target, 0, &mut 0)?;
    fs::remove_dir_all(legacy)
}

/// Whether `name` (a path component inside the legacy folder) is left behind rather than
/// copied: the table of contents files OneNote writes into every folder, and the transient
/// conversion folders.
fn left_behind(name: &str, top: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".onetoc2")
        || lower.ends_with(".part")
        || (top && (name == "convert-staging" || name.starts_with(JOURNAL_FILE_NAME)))
}

/// Copy every file under `src` that `dst` does not have yet, and verify each copy by size. An
/// existing target file wins (it is the newer one after an interrupted move). Links are not
/// followed.
pub(crate) fn copy_tree_verified(
    src: &Path,
    dst: &Path,
    depth: usize,
    count: &mut usize,
) -> io::Result<()> {
    copy_tree_filtered(src, dst, depth, count, &|_, _| false)
}

/// [`copy_tree_verified`] that also leaves out what `skip(relative name, is_dir)` names, for
/// the top level only.
pub(crate) fn copy_tree_filtered(
    src: &Path,
    dst: &Path,
    depth: usize,
    count: &mut usize,
    skip: &dyn Fn(&str, bool) -> bool,
) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type()?;
        if kind.is_symlink() || left_behind(&name, depth == 0) {
            continue;
        }
        if depth == 0 && skip(&name, kind.is_dir()) {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if kind.is_dir() {
            copy_tree_filtered(&from, &to, depth + 1, count, &|_, _| false)?;
        } else if kind.is_file() {
            *count += 1;
            if *count > MAX_FILES {
                return Err(io::Error::other("too many files"));
            }
            if to.is_file() {
                continue;
            }
            let part = dst.join(format!("{name}.part"));
            let copied = fs::copy(&from, &part)?;
            if copied != fs::metadata(&from)?.len() || fs::metadata(&part)?.len() != copied {
                let _ = fs::remove_file(&part);
                return Err(io::Error::other(format!("{name} was not copied whole")));
            }
            fs::rename(&part, &to)?;
        }
    }
    Ok(())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Record `root` as the folder the sidecar `side` belongs to.
pub fn write_location(side: &Path, root: &Path) -> io::Result<()> {
    let mut table = toml::Table::new();
    table.insert(
        "path".to_owned(),
        Value::String(root.to_string_lossy().into_owned()),
    );
    let text = toml::to_string(&table).map_err(|e| io::Error::other(e.to_string()))?;
    write_text(&side.join(LOCATION_FILE_NAME), Some(&text))
        .map_err(|e| io::Error::other(e.to_string()))
}

fn read_location(side: &Path) -> Option<String> {
    let text = fs::read_to_string(side.join(LOCATION_FILE_NAME)).ok()?;
    let table: toml::Table = text.parse().ok()?;
    table.get("path")?.as_str().map(str::to_owned)
}

/// Make sure the sidecar of the marked notebook exists and belongs to this folder.
fn check_location(root: &Path, uuid: &str) -> Option<Notice> {
    let side = sidecar_dir(uuid);
    if !side.is_dir() {
        // Copied from another computer, or the data folder was cleared: start fresh.
        if fs::create_dir_all(&side).is_ok() {
            let _ = write_location(&side, root);
        }
        return Some(Notice::FreshSidecar);
    }
    match read_location(&side) {
        Some(recorded) if same_dir(Path::new(&recorded), root) => None,
        Some(recorded) => {
            let other = Path::new(&recorded);
            let twin = other.is_dir()
                && read_marker(other).is_some_and(|m| m.uuid == uuid)
                && !same_dir(other, root);
            if twin {
                reissue(root).then_some(Notice::NewIdentity)
            } else {
                // The notebook was moved or renamed: the sidecar follows it.
                let _ = write_location(&side, root);
                None
            }
        }
        None => {
            let _ = write_location(&side, root);
            None
        }
    }
}

/// Give the notebook at `root` a new uuid, a fresh sidecar, and a rewritten marker.
fn reissue(root: &Path) -> bool {
    let uuid = new_uuid();
    let side = sidecar_dir(&uuid);
    if fs::create_dir_all(&side).is_err() || write_location(&side, root).is_err() {
        return false;
    }
    if write_marker(root, &uuid).is_err() {
        let _ = fs::remove_dir_all(&side);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::{marker_path, meta_dir, override_data_dir};
    use crate::notebook_dir::NOTEBOOK_DIR_NAME;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, text).expect("write");
    }

    fn old_layout(root: &Path) {
        write(
            &root.join(".notecraft/notebook.toml"),
            "format = 2\nstorage = \"onenote\"\nid = \"nb-1\"\nname = \"Old\"\n",
        );
        write(&root.join(".notecraft/index.sqlite"), "idx");
        write(
            &root.join(".notecraft/history/convert/markdown-1/A.md"),
            "# A\n",
        );
        write(&root.join(".notecraft/history/sections/s.one"), "x");
        write(&root.join(".notecraft/media/Sec/pic.png"), "png");
        write(&root.join(".notecraft/trash/100-0/origin.toml"), "t");
        write(&root.join(".notecraft/Open Notebook.onetoc2"), "stray");
        write(
            &root.join(".notecraft/history/Open Notebook.onetoc2"),
            "stray",
        );
        write(&root.join("Sec.one"), "section");
    }

    #[test]
    fn an_old_layout_moves_out_and_the_marker_is_written() {
        let data = tempfile::TempDir::new().expect("data");
        let nb = tempfile::TempDir::new().expect("nb");
        let _g = override_data_dir(data.path());
        old_layout(nb.path());
        assert_eq!(
            crate::storage_kind::read_storage_kind(nb.path()),
            StorageKind::OneNote
        );
        let notices = prepare(nb.path());
        assert_eq!(notices, vec![Notice::Migrated]);
        assert!(!nb.path().join(NOTEBOOK_DIR_NAME).exists());
        assert!(marker_path(nb.path()).is_file());
        assert!(nb.path().join("Sec.one").is_file());
        let side = meta_dir(nb.path());
        assert!(side.starts_with(data.path()));
        for kept in [
            "notebook.toml",
            "index.sqlite",
            "history/convert/markdown-1/A.md",
            "history/sections/s.one",
            "media/Sec/pic.png",
            "trash/100-0/origin.toml",
            "location.toml",
        ] {
            assert!(side.join(kept).is_file(), "{kept}");
        }
        assert!(!side.join("Open Notebook.onetoc2").exists());
        assert!(!side.join("history/Open Notebook.onetoc2").exists());
        // Again: nothing to do, no second notice.
        assert!(prepare(nb.path()).is_empty());
    }

    #[test]
    fn a_leftover_after_the_marker_is_merged_and_removed() {
        let data = tempfile::TempDir::new().expect("data");
        let nb = tempfile::TempDir::new().expect("nb");
        let _g = override_data_dir(data.path());
        old_layout(nb.path());
        // The crash: the marker and the copy exist, the delete did not happen.
        let uuid = new_uuid();
        let side = sidecar_dir(&uuid);
        write(
            &side.join("notebook.toml"),
            "format = 2\nname = \"Newer\"\n",
        );
        write_location(&side, nb.path()).expect("loc");
        write_marker(nb.path(), &uuid).expect("marker");
        let notices = prepare(nb.path());
        assert!(notices.is_empty(), "{notices:?}");
        assert!(!nb.path().join(".notecraft").exists());
        let text = fs::read_to_string(side.join("notebook.toml")).expect("read");
        assert!(text.contains("Newer"), "the sidecar copy wins");
        assert!(side.join("trash/100-0/origin.toml").is_file());
    }

    #[test]
    fn a_markdown_notebook_is_left_alone() {
        let data = tempfile::TempDir::new().expect("data");
        let nb = tempfile::TempDir::new().expect("nb");
        let _g = override_data_dir(data.path());
        write(&nb.path().join(".notecraft/notebook.toml"), "format = 1\n");
        write(&nb.path().join("S/A.md"), "# A\n");
        assert!(prepare(nb.path()).is_empty());
        assert!(nb.path().join(".notecraft/notebook.toml").is_file());
        assert!(!marker_path(nb.path()).exists());
    }

    #[test]
    fn a_conversion_in_progress_is_not_disturbed() {
        let data = tempfile::TempDir::new().expect("data");
        let nb = tempfile::TempDir::new().expect("nb");
        let _g = override_data_dir(data.path());
        old_layout(nb.path());
        write(&nb.path().join(".notecraft/convert.journal"), "{}");
        assert!(prepare(nb.path()).is_empty());
        assert!(nb.path().join(".notecraft/index.sqlite").is_file());
    }

    #[test]
    fn a_copy_from_another_computer_gets_a_fresh_sidecar() {
        let data = tempfile::TempDir::new().expect("data");
        let nb = tempfile::TempDir::new().expect("nb");
        let _g = override_data_dir(data.path());
        let uuid = new_uuid();
        write_marker(nb.path(), &uuid).expect("marker");
        write(&nb.path().join("Sec.one"), "s");
        let notices = prepare(nb.path());
        assert_eq!(notices, vec![Notice::FreshSidecar]);
        let side = sidecar_dir(&uuid);
        assert!(side.is_dir());
        assert!(!side.join("index.sqlite").exists());
        assert_eq!(read_marker(nb.path()).map(|m| m.uuid), Some(uuid));
        assert!(prepare(nb.path()).is_empty());
    }

    #[test]
    fn a_copy_on_the_same_computer_gets_a_new_uuid() {
        let data = tempfile::TempDir::new().expect("data");
        let a = tempfile::TempDir::new().expect("a");
        let b = tempfile::TempDir::new().expect("b");
        let _g = override_data_dir(data.path());
        let uuid = new_uuid();
        write_marker(a.path(), &uuid).expect("marker");
        assert_eq!(prepare(a.path()), vec![Notice::FreshSidecar]);
        write(&sidecar_dir(&uuid).join("index.sqlite"), "idx");
        // A copy of the folder, marker included.
        fs::copy(marker_path(a.path()), marker_path(b.path())).expect("copy");
        let notices = prepare(b.path());
        assert_eq!(notices, vec![Notice::NewIdentity]);
        let second = read_marker(b.path()).expect("marker").uuid;
        assert_ne!(second, uuid);
        assert_eq!(read_marker(a.path()).map(|m| m.uuid), Some(uuid.clone()));
        assert!(!sidecar_dir(&second).join("index.sqlite").exists());
        assert!(sidecar_dir(&uuid).join("index.sqlite").is_file());
        // Both are stable now.
        assert!(prepare(a.path()).is_empty());
        assert!(prepare(b.path()).is_empty());
    }

    #[test]
    fn a_moved_notebook_keeps_its_sidecar() {
        let data = tempfile::TempDir::new().expect("data");
        let a = tempfile::TempDir::new().expect("a");
        let b = tempfile::TempDir::new().expect("b");
        let _g = override_data_dir(data.path());
        let uuid = new_uuid();
        write_marker(a.path(), &uuid).expect("marker");
        let _ = prepare(a.path());
        write(&sidecar_dir(&uuid).join("index.sqlite"), "idx");
        // The folder moves: the marker goes with it and the old place is gone.
        fs::copy(marker_path(a.path()), marker_path(b.path())).expect("copy");
        fs::remove_file(marker_path(a.path())).expect("remove");
        assert!(prepare(b.path()).is_empty());
        assert_eq!(read_marker(b.path()).map(|m| m.uuid), Some(uuid.clone()));
        assert!(sidecar_dir(&uuid).join("index.sqlite").is_file());
    }
}
