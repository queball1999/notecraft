//! How a notebook is stored: as a folder of markdown pages (the default) or in OneNote's own
//! files (docs/onenote-write.md section 3). The choice is the `storage` key of
//! `.notecraft/notebook.toml`; a notebook in OneNote format also has `format = 2`, so an older
//! NoteCraft opens it read-only with the "newer format" message instead of showing it empty.

use std::path::Path;

use toml::Value;

use crate::notebook_dir::{NOTEBOOK_DIR_NAME, NOTEBOOK_FILE_NAME};
use crate::notebook_toml::read_notebook_config;
use crate::structure::{render_notebook_config, write_text, StructureError};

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

/// The storage kind of the notebook folder `root`. A missing, bad, or unknown value is
/// Markdown.
pub fn read_storage_kind(root: &Path) -> StorageKind {
    let (config, _) = read_notebook_config(&root.join(NOTEBOOK_DIR_NAME).join(NOTEBOOK_FILE_NAME));
    config
        .extra
        .get(STORAGE_KEY)
        .and_then(Value::as_str)
        .and_then(StorageKind::from_id)
        .unwrap_or_default()
}

/// Set the storage kind of the notebook folder `root` (`notebook.toml` is written atomically;
/// every other key stays as it is).
pub fn write_storage_kind(root: &Path, kind: StorageKind) -> Result<(), StructureError> {
    let path = root.join(NOTEBOOK_DIR_NAME).join(NOTEBOOK_FILE_NAME);
    let (mut config, _) = read_notebook_config(&path);
    config.format = Some(kind.format_number());
    match kind {
        StorageKind::Markdown => {
            config.extra.remove(STORAGE_KEY);
        }
        StorageKind::OneNote => {
            config
                .extra
                .insert(STORAGE_KEY.to_owned(), Value::String(kind.id().to_owned()));
        }
    }
    write_text(&path, Some(&render_notebook_config(&config)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_round_trips_and_keeps_other_keys() {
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
        let (config, _) = read_notebook_config(&path.join(NOTEBOOK_FILE_NAME));
        assert_eq!(config.format, Some(2));
        assert_eq!(config.id.as_deref(), Some("nb"));
        assert!(config.extra.contains_key("keep"));
        write_storage_kind(dir.path(), StorageKind::Markdown).expect("back");
        assert_eq!(read_storage_kind(dir.path()), StorageKind::Markdown);
        let (config, _) = read_notebook_config(&path.join(NOTEBOOK_FILE_NAME));
        assert_eq!(config.format, Some(1));
        assert!(!config.extra.contains_key(STORAGE_KEY));
    }
}
