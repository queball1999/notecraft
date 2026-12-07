//! `file.export_onenote_section`, `file.export_onenote_package`, and
//! `file.export_onenote_notebook`: write the section shown, or the whole notebook, as OneNote
//! files (PR 3.20, docs/onenote-write.md section 4).
//!
//! The `path` argument is optional in the schema so File > Export can send the command without
//! one; the front end then asks with the save dialog and sends it again. Run without a path
//! (from the control channel), the command fails with `invalid_args`. Files are written
//! atomically, so a failed export never leaves half a file. The result carries the export
//! report: what OneNote's format cannot express, by kind and page. `report` names a text file
//! to write the same lines to.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::export::{bad_for, bool_arg, string_arg, target_path};
use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::onenote_export::{write_folder, ExportError, Exported};
use crate::session::Session;

/// The notebook folder of the notebook shown.
fn notebook_folder(session: &Session, id: CommandId) -> Result<(String, PathBuf), CommandError> {
    let nb = session
        .current_notebook()
        .map(|nb| nb.id.clone())
        .ok_or_else(|| bad_for(id, "There is no notebook open."))?;
    if session.is_onenote_notebook(&nb) {
        return Err(bad_for(
            id,
            "This notebook is already stored in OneNote format. Use File > Save As to copy it, or copy its files.",
        ));
    }
    let root = session
        .notebook_root(&nb)
        .map(Path::to_path_buf)
        .ok_or_else(|| bad_for(id, "This notebook has no folder on disk to export."))?;
    Ok((nb, root))
}

/// The folder path of the section to export: the `section` argument (a path from the notebook
/// folder, or a section id), else the section shown.
fn section_rel(
    session: &Session,
    id: CommandId,
    args: &Map<String, Value>,
    notebook: &str,
) -> Result<String, CommandError> {
    let prefix = format!("{notebook}/");
    let wanted = match string_arg(args, id, "section")? {
        Some(text) => text.trim().to_owned(),
        None => session
            .current_section()
            .map(|s| s.id.clone())
            .ok_or_else(|| bad_for(id, "There is no section shown. Pass section."))?,
    };
    Ok(wanted
        .strip_prefix(&prefix)
        .unwrap_or(&wanted)
        .trim_matches('/')
        .to_owned())
}

fn export_failed(id: CommandId, err: ExportError) -> CommandError {
    bad_for(id, err.to_string())
}

fn write_report(
    id: CommandId,
    args: &Map<String, Value>,
    out: &Exported,
) -> Result<Option<String>, CommandError> {
    let Some(path) = string_arg(args, id, "report")? else {
        return Ok(None);
    };
    let text = if out.report_lines().is_empty() {
        "Nothing was left out.\n".to_owned()
    } else {
        format!("{}\n", out.report_lines().join("\n"))
    };
    craft_atomic::atomic_write(Path::new(path), text.as_bytes())
        .map_err(|err| bad_for(id, format!("the report could not be saved: {err}")))?;
    Ok(Some(path.to_owned()))
}

fn result(path: &str, scope: &str, out: &Exported, bytes: usize, report: Option<String>) -> Value {
    json!({
        "path": path,
        "scope": scope,
        "sections": out.sections,
        "pages": out.pages,
        "bytes": bytes,
        "findings": out.findings(),
        "report": out.report_lines(),
        "report_path": report,
    })
}

/// `file.export_onenote_section { path, section?, report? }`.
pub(super) fn export_onenote_section(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_EXPORT_ONENOTE_SECTION;
    let path = string_arg(args, id, "path")?.ok_or_else(|| {
        bad_for(
            id,
            "path is required; the app asks with a save dialog when it is omitted",
        )
    })?;
    let path = target_path(id, path, &["one"], "OneNote section")?;
    let (nb, root) = notebook_folder(session, id)?;
    let rel = section_rel(session, id, args, &nb)?;
    let out = crate::onenote_export::section_export(&root, &rel, Some(session.tags()))
        .map_err(|e| export_failed(id, e))?;
    craft_atomic::atomic_write(Path::new(&path), &out.bytes)
        .map_err(|err| bad_for(id, format!("the OneNote file could not be saved: {err}")))?;
    let report = write_report(id, args, &out)?;
    tracing::info!(path = %path, pages = out.pages, "exported a OneNote section");
    Ok(CommandOutput {
        value: result(&path, "section", &out, out.bytes.len(), report),
    })
}

/// `file.export_onenote_package { path, compress?, report? }`.
pub(super) fn export_onenote_package(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_EXPORT_ONENOTE_PACKAGE;
    let path = string_arg(args, id, "path")?.ok_or_else(|| {
        bad_for(
            id,
            "path is required; the app asks with a save dialog when it is omitted",
        )
    })?;
    let path = target_path(id, path, &["onepkg"], "OneNote package")?;
    let compress = bool_arg(args, id, "compress", true)?;
    let (_, root) = notebook_folder(session, id)?;
    let out = crate::onenote_export::package_export(&root, compress, Some(session.tags()))
        .map_err(|e| export_failed(id, e))?;
    craft_atomic::atomic_write(Path::new(&path), &out.bytes)
        .map_err(|err| bad_for(id, format!("the OneNote package could not be saved: {err}")))?;
    let report = write_report(id, args, &out)?;
    tracing::info!(path = %path, pages = out.pages, "exported a OneNote package");
    Ok(CommandOutput {
        value: result(&path, "notebook", &out, out.bytes.len(), report),
    })
}

/// `file.export_onenote_notebook { path, report? }`: `path` is a new or empty folder.
pub(super) fn export_onenote_notebook(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_EXPORT_ONENOTE_NOTEBOOK;
    let path = string_arg(args, id, "path")?.ok_or_else(|| {
        bad_for(
            id,
            "path is required; the app asks where to put the folder when it is omitted",
        )
    })?;
    if path.trim().is_empty() || path.len() > 4096 || path.chars().any(char::is_control) {
        return Err(bad_for(
            id,
            "path must be 1 to 4096 characters with no control characters",
        ));
    }
    let dir = Path::new(path.trim());
    if dir.exists() {
        let empty = dir.is_dir()
            && std::fs::read_dir(dir)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false);
        if !empty {
            return Err(bad_for(
                id,
                "That folder already has files in it. Choose a new or empty folder.",
            ));
        }
    } else if !dir
        .parent()
        .is_none_or(|p| p.as_os_str().is_empty() || p.is_dir())
    {
        return Err(bad_for(
            id,
            "The folder cannot be made because its parent folder was not found.",
        ));
    }
    let (_, root) = notebook_folder(session, id)?;
    let out = crate::onenote_export::folder_export(&root, Some(session.tags()))
        .map_err(|e| export_failed(id, e))?;
    std::fs::create_dir_all(dir)
        .map_err(|err| bad_for(id, format!("the folder could not be made: {err}")))?;
    write_folder(dir, &out.files).map_err(|e| export_failed(id, e))?;
    let bytes: usize = out.files.iter().map(|f| f.data.len()).sum();
    let report = write_report(id, args, &out)?;
    tracing::info!(path = %path, pages = out.pages, "exported a OneNote notebook folder");
    Ok(CommandOutput {
        value: result(path.trim(), "notebook", &out, bytes, report),
    })
}
