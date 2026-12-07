//! NoteCraft's own data of a notebook stored in OneNote format lives outside the notebook folder
//! (docs/onenote-write.md section 21). This module is the engine side of that: opening a
//! notebook brings an older layout, a copy, or a notebook from another computer into shape, and
//! the table of contents of a notebook that listed the old `.notecraft` folder is cleaned.
//!
//! The storage layer does the file work (`notecraft_storage::sidecar`); the table of contents is
//! rewritten here because only the engine has the OneNote writer.

use std::path::Path;

use notecraft_storage::sidecar::{self, Notice};

/// The folder name the older layout showed in OneNote as a section group.
const OLD_FOLDER: &str = ".notecraft";

/// Prepare the notebook folder `root` for opening. Does nothing for a Markdown notebook. The
/// result is the messages to show once (a move, a fresh data folder, a new identity).
pub fn prepare(root: &Path) -> Vec<String> {
    let notices = sidecar::prepare(root);
    if notices.iter().any(|n| matches!(n, Notice::Migrated)) {
        drop_toc_entry(root);
    }
    notices.iter().map(Notice::message).collect()
}

/// A copy of the OneNote-format notebook `source` was made in `copy`: give the copy its own
/// marker and data folder (a new uuid), with the settings of the original. Nothing is done when
/// `source` has no marker (the older layout; the copy is moved when it is opened).
pub fn adopt_copy(source: &Path, copy: &Path) -> std::io::Result<()> {
    use notecraft_storage::meta::{new_uuid, notebook_toml_path, sidecar_dir, write_marker};
    if notecraft_storage::meta::read_marker(source).is_none() {
        return Ok(());
    }
    let uuid = new_uuid();
    let side = sidecar_dir(&uuid);
    std::fs::create_dir_all(&side)?;
    let (mut config, _) =
        notecraft_storage::notebook_toml::read_notebook_config(&notebook_toml_path(source));
    // The copy is a notebook of its own: its id comes from its folder.
    config.id = Some(notecraft_storage::notebook_dir::derived_id(copy));
    let text = notecraft_storage::structure::render_notebook_config(&config);
    let done = notecraft_storage::structure::write_text(&side.join("notebook.toml"), Some(&text))
        .map_err(|e| std::io::Error::other(e.to_string()))
        .and_then(|()| sidecar::write_location(&side, copy))
        .and_then(|()| write_marker(copy, &uuid).map_err(|e| std::io::Error::other(e.to_string())));
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&side);
    }
    done
}

/// Remove the `.notecraft` entry from the notebook's table of contents (OneNote listed it as a
/// section group). The other entries stay as they are. Best effort: the reader ignores an entry
/// with a dot name, and OneNote drops it by itself.
fn drop_toc_entry(root: &Path) {
    let Some((_, toc)) = crate::onenote_ops::read_folder_toc(root, "") else {
        return;
    };
    if !toc
        .sections
        .iter()
        .any(|s| s.file_name.eq_ignore_ascii_case(OLD_FOLDER))
    {
        return;
    }
    if let Err(why) = crate::onenote_ops::write_folder_toc(root, "", &[], &[OLD_FOLDER.to_owned()])
    {
        tracing::warn!("the .notecraft entry stays in the table of contents: {why}");
    }
}
