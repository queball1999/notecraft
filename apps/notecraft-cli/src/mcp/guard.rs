//! The safety rules of docs/mcp.md section 4, as code: which commands are destructive, which
//! ones an agent never gets, and the check that keeps every path inside the notebook folder.

use std::path::{Component, Path, PathBuf};

/// Commands that delete, overwrite, or move what is already in the notebook. They are
/// refused (and their tools hidden) unless the server runs with `--allow-destructive`.
/// Deleted pages still go to the trash folder.
pub const DESTRUCTIVE: &[&str] = &[
    "page.delete",
    "section.delete",
    "page.move",
    "section.move",
    "history.recycle.delete",
    "history.recycle.empty",
    "history.versions.delete",
    "history.versions.restore",
    "file.keep_my_version",
    "file.use_outside_version",
    "file.discard_unsaved",
    "page.convert_to_markdown",
    "page.convert_encoding",
    "page.repair_canvas",
    "notebook.onenote_confirm_save",
    "file.sync_onenote",
];

/// Commands an agent never runs, even with `--allow-destructive`: they open other files or
/// notebooks, open windows or programs, or print, which reaches outside the notebook folder.
pub const BLOCKED: &[&str] = &[
    "file.open",
    "file.open_notebook",
    "file.new_notebook",
    "file.import_onenote",
    "file.save_as",
    "file.save_as_markdown",
    "file.notebook_open_folder",
    "notebook.convert",
    "file.close_notebook",
    "file.print",
    "file.print_preview",
    "file.recent.clear",
    "file.recent.remove",
    "link.open_url",
    "attachment.open",
    "view.new_window",
    "window.close",
];

pub fn is_destructive(id: &str) -> bool {
    DESTRUCTIVE.contains(&id)
}

pub fn is_blocked(id: &str) -> bool {
    BLOCKED.contains(&id)
}

/// Commands that write a file at their `path` argument.
pub fn writes_path(id: &str) -> bool {
    id.starts_with("file.export")
}

/// Why a path was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum PathProblem {
    /// Not inside the notebook folder, or it has `..` parts.
    Outside,
    /// The folder for a file to write does not exist.
    NoFolder,
}

/// `path` (absolute, or relative to the notebook folder `root`) as a path inside `root`.
/// Symbolic links are followed first, so a link that points outside the folder is refused. The
/// file need not exist (an export target), but its folder must.
pub fn inside(root: &Path, path: &str) -> Result<PathBuf, PathProblem> {
    if path.is_empty() || path.contains('\0') {
        return Err(PathProblem::Outside);
    }
    let given = Path::new(path);
    if given
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(PathProblem::Outside);
    }
    let base = root.canonicalize().map_err(|_| PathProblem::Outside)?;
    let full = if given.is_absolute() {
        given.to_path_buf()
    } else {
        base.join(given)
    };
    let resolved = match full.canonicalize() {
        Ok(found) => found,
        Err(_) => {
            let name = full.file_name().ok_or(PathProblem::Outside)?;
            let parent = full.parent().ok_or(PathProblem::Outside)?;
            let parent = parent.canonicalize().map_err(|_| PathProblem::NoFolder)?;
            parent.join(name)
        }
    };
    if resolved.starts_with(&base) {
        Ok(resolved)
    } else {
        Err(PathProblem::Outside)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "x").unwrap();
        assert!(inside(root, "a.txt").is_ok());
        assert!(inside(root, "new.pdf").is_ok());
        assert_eq!(inside(root, "../a.txt"), Err(PathProblem::Outside));
        assert_eq!(inside(root, "/etc/passwd"), Err(PathProblem::Outside));
        assert_eq!(inside(root, "no/such/new.pdf"), Err(PathProblem::NoFolder));
        assert_eq!(inside(root, ""), Err(PathProblem::Outside));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_pointing_outside_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
        assert_eq!(
            inside(dir.path(), "link/secret.txt"),
            Err(PathProblem::Outside)
        );
    }
}
