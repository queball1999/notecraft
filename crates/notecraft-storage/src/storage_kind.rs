//! How a notebook is stored: as a folder of markdown pages (the default) or in OneNote's own
//! files (docs/onenote-write.md section 3). A Markdown notebook records the choice in
//! `.notecraft/notebook.toml`; a notebook in OneNote format records it in the marker file
//! `notecraft.toml` at the notebook root (`storage = "onenote"`, `format = 2`, a uuid), with
//! its settings in the sidecar folder (docs/onenote-write.md section 21). The older layout, the
//! `storage` key in `.notecraft/notebook.toml`, is still read so it can be moved.

use std::path::Path;

use toml::Value;

use crate::meta::{legacy_dir, new_uuid, read_marker, remove_marker, sidecar_dir, write_marker};
use crate::notebook_dir::{NOTEBOOK_DIR_NAME, NOTEBOOK_FILE_NAME};
use crate::notebook_toml::read_notebook_config;
use crate::structure::{io_error, render_notebook_config, write_text, StructureError};

/// The key in `notebook.toml`.
pub const STORAGE_KEY: &str = "storage";

/// Where a notebook's pages live.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StorageKind {
    /// A folder of `.md` and `.notecraft` pages (the default).
    #[default]
    Markdown,
    /// `.one` section files and `.onetoc2` tables of contents, edited directly.
    OneNote,
}

impl StorageKind {
    /// The value in `notebook.toml` and in command arguments.
    pub fn id(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::OneNote => "onenote",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "markdown" => Some(Self::Markdown),
            "onenote" => Some(Self::OneNote),
            _ => None,
        }
    }

    /// The `format` number the notebook file gets.
    pub fn format_number(self) -> i64 {
        match self {
            Self::Markdown => 1,
            Self::OneNote => 2,
        }
    }
}

/// The storage kind of the notebook folder `root`: a OneNote-format marker in the folder says
/// OneNote; else the `storage` key of `.notecraft/notebook.toml` (which is also how a notebook
/// of the older OneNote layout is found, until it is moved). A missing, bad, or unknown value
/// is Markdown.
pub fn read_storage_kind(root: &Path) -> StorageKind {
    if read_marker(root).is_some() {
        return StorageKind::OneNote;
    }
    let (config, _) = read_notebook_config(&root.join(NOTEBOOK_DIR_NAME).join(NOTEBOOK_FILE_NAME));
    config
        .extra
        .get(STORAGE_KEY)
        .and_then(Value::as_str)
        .and_then(StorageKind::from_id)
        .unwrap_or_default()
}

/// Set the storage kind of the notebook folder `root`.
///
/// OneNote: the notebook settings are written to the sidecar folder (made if needed) and the
/// marker is written last, atomically; the marker is the commit. Nothing is made inside the
/// notebook folder except the marker.
///
/// Markdown: the data of a OneNote-format notebook comes back into `.notecraft/` (copied and
/// verified first), `notebook.toml` is written there, and the marker is removed last; the
/// sidecar folder is deleted after that.
///
/// Every other key of `notebook.toml` stays as it is.
pub fn write_storage_kind(root: &Path, kind: StorageKind) -> Result<(), StructureError> {
    let marker = read_marker(root);
    match (kind, marker) {
        (StorageKind::OneNote, marker) => {
            let fresh = marker.is_none();
            let uuid = marker.map_or_else(new_uuid, |m| m.uuid);
            let side = sidecar_dir(&uuid);
            let done = write_onenote_settings(root, &uuid, &side);
            if done.is_err() && fresh {
                let _ = std::fs::remove_dir_all(&side);
            }
            done
        }
        (StorageKind::Markdown, Some(marker)) => {
            let side = sidecar_dir(&marker.uuid);
            let legacy = legacy_dir(root);
            let (mut config, _) = read_notebook_config(&side.join(NOTEBOOK_FILE_NAME));
            std::fs::create_dir_all(&legacy).map_err(|e| io_error(&legacy, &e))?;
            // The data comes back first; the index of a OneNote-format notebook is not
            // carried (a Markdown notebook rebuilds its own) and neither are the files that
            // only describe the sidecar.
            crate::sidecar::copy_tree_filtered(&side, &legacy, 0, &mut 0, &|name, is_dir| {
                !is_dir
                    && (name == NOTEBOOK_FILE_NAME
                        || name == crate::meta::LOCATION_FILE_NAME
                        || name.starts_with("index.sqlite"))
            })
            .map_err(|e| io_error(&legacy, &e))?;
            config.format = Some(kind.format_number());
            config.extra.remove(STORAGE_KEY);
            write_text(
                &legacy.join(NOTEBOOK_FILE_NAME),
                Some(&render_notebook_config(&config)),
            )?;
            remove_marker(root)?;
            let _ = std::fs::remove_dir_all(&side);
            Ok(())
        }
        (StorageKind::Markdown, None) => {
            let path = root.join(NOTEBOOK_DIR_NAME).join(NOTEBOOK_FILE_NAME);
            let (mut config, _) = read_notebook_config(&path);
            config.format = Some(kind.format_number());
            config.extra.remove(STORAGE_KEY);
            write_text(&path, Some(&render_notebook_config(&config)))
        }
    }
}

fn write_onenote_settings(root: &Path, uuid: &str, side: &Path) -> Result<(), StructureError> {
    std::fs::create_dir_all(side).map_err(|e| io_error(side, &e))?;
    // The settings come from where they are now: the sidecar of a marked notebook, else the
    // `.notecraft` folder.
    let from = if read_marker(root).is_some() {
        side.join(NOTEBOOK_FILE_NAME)
    } else {
        root.join(NOTEBOOK_DIR_NAME).join(NOTEBOOK_FILE_NAME)
    };
    let (mut config, _) = read_notebook_config(&from);
    config.format = Some(StorageKind::OneNote.format_number());
    config.extra.insert(
        STORAGE_KEY.to_owned(),
        Value::String(StorageKind::OneNote.id().to_owned()),
    );
    write_text(
        &side.join(NOTEBOOK_FILE_NAME),
        Some(&render_notebook_config(&config)),
    )?;
    crate::sidecar::write_location(side, root).map_err(|e| io_error(side, &e))?;
    if read_marker(root).is_none() {
        write_marker(root, uuid)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::{marker_path, meta_dir, override_data_dir};

    #[test]
    fn the_kind_round_trips_and_keeps_other_keys() {
        let data = tempfile::TempDir::new().expect("data");
        let _guard = override_data_dir(data.path());
        let dir = tempfile::TempDir::new().expect("dir");
        let path = dir.path().join(NOTEBOOK_DIR_NAME);
        std::fs::create_dir_all(&path).expect("mkdir");
        std::fs::write(
            path.join(NOTEBOOK_FILE_NAME),
            "format = 1\nid = \"nb\"\nname = \"N\"\nkeep = 7\nsections = []\n",
        )
        .expect("write");
        assert_eq!(read_storage_kind(dir.path()), StorageKind::Markdown);
        write_storage_kind(dir.path(), StorageKind::OneNote).expect("set");
        assert_eq!(read_storage_kind(dir.path()), StorageKind::OneNote);
        // The settings moved to the sidecar; the marker is the one file in the folder.
        assert!(marker_path(dir.path()).is_file());
        let side = meta_dir(dir.path());
        assert!(side.starts_with(data.path()));
        let (config, _) = read_notebook_config(&side.join(NOTEBOOK_FILE_NAME));
        assert_eq!(config.format, Some(2));
        assert_eq!(config.id.as_deref(), Some("nb"));
        assert!(config.extra.contains_key("keep"));
        write_storage_kind(dir.path(), StorageKind::Markdown).expect("back");
        assert_eq!(read_storage_kind(dir.path()), StorageKind::Markdown);
        assert!(!marker_path(dir.path()).exists());
        assert!(!side.exists(), "the sidecar is gone");
        let (config, _) = read_notebook_config(&path.join(NOTEBOOK_FILE_NAME));
        assert_eq!(config.format, Some(1));
        assert_eq!(config.id.as_deref(), Some("nb"));
        assert!(!config.extra.contains_key(STORAGE_KEY));
        assert!(config.extra.contains_key("keep"));
    }

    #[test]
    fn the_older_layout_still_reads_as_onenote() {
        let dir = tempfile::TempDir::new().expect("dir");
        let path = dir.path().join(NOTEBOOK_DIR_NAME);
        std::fs::create_dir_all(&path).expect("mkdir");
        std::fs::write(
            path.join(NOTEBOOK_FILE_NAME),
            "format = 2\nstorage = \"onenote\"\n",
        )
        .expect("write");
        assert_eq!(read_storage_kind(dir.path()), StorageKind::OneNote);
    }
}
