//! `file.save_as`, `file.sync_onenote`, `notebook.convert`, `notebook.format`, and the two
//! answers to the "this loses something" question (`notebook.onenote_confirm_save` and
//! `notebook.onenote_cancel_save`): PR 3.20, docs/onenote-write.md sections 3 and 5.
//!
//! A conversion never touches the pages before everything it needs exists: the new files are
//! written to a staging folder first, the old files are moved (not deleted) into
//! `.notecraft/history/convert/`, and the new files are moved in last. A backup zip is made
//! before any of that, and the conversion stops when the backup cannot be written.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::export::{bad_for, bool_arg, string_arg, target_path};
use super::file::register_notebook;
use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::onenote_import::{map_file_with, write_nodes};
use crate::onenote_store::{find_toc, HISTORY_DIR, MEDIA_DIR};
use crate::open::open_folder_for_navigation;
use crate::session::{SaveOutcome, Session};
use notecraft_storage::{read_storage_kind, write_storage_kind, StorageKind};

/// Where moved-aside files of a conversion go, from the notebook folder.
const CONVERT_DIR: &str = ".notecraft/history/convert";
/// The staging folder of a conversion, from the notebook folder.
const STAGING_DIR: &str = ".notecraft/convert-staging";

fn current(session: &Session, id: CommandId) -> Result<(String, PathBuf), CommandError> {
    let nb = session
        .current_notebook()
        .map(|nb| nb.id.clone())
        .ok_or_else(|| bad_for(id, "There is no notebook open."))?;
    let root = session
        .notebook_root(&nb)
        .map(Path::to_path_buf)
        .ok_or_else(|| bad_for(id, "This notebook has no folder on disk."))?;
    Ok((nb, root))
}

fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn io_err(id: CommandId, what: &str, err: impl std::fmt::Display) -> CommandError {
    bad_for(id, format!("{what}: {err}"))
}

/// Save every unsaved page; an error when one cannot be saved (the notebook must be at rest
/// before it is copied or converted).
fn settle(session: &mut Session, id: CommandId) -> Result<(), CommandError> {
    for (page, outcome) in session.save_dirty() {
        match outcome {
            SaveOutcome::Saved | SaveOutcome::Unchanged | SaveOutcome::NotDirty => {}
            SaveOutcome::NeedsConfirm => {
                return Err(bad_for(
                    id,
                    format!("The page {page} loses something in OneNote format. Answer the question on the page first."),
                ));
            }
            other => {
                return Err(bad_for(
                    id,
                    format!("The page {page} could not be saved first ({other:?}). Resolve it and try again."),
                ));
            }
        }
    }
    Ok(())
}

/// Copy a folder tree; the index, the media cache, and the history are left out.
fn copy_tree(src: &Path, dst: &Path, top: bool) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        let from = entry.path();
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if top && name_text == ".notecraft" {
                copy_notebook_dir(&from, &dst.join(&name))?;
            } else {
                copy_tree(&from, &dst.join(&name), false)?;
            }
        } else if kind.is_file() {
            fs::copy(&from, dst.join(&name))?;
        }
    }
    Ok(())
}

/// The `.notecraft` folder: settings only.
fn copy_notebook_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let skip = matches!(
            name.as_str(),
            "history" | "media" | "recovery" | "convert-staging"
        ) || name.starts_with("index.sqlite");
        if skip || !entry.file_type()?.is_file() {
            continue;
        }
        fs::copy(entry.path(), dst.join(&name))?;
    }
    Ok(())
}

/// Write the pages of the OneNote notebook at `root` as a Markdown notebook folder into `dir`
/// (no `.notecraft` folder). Returns the names of the top-level entries.
fn onenote_to_markdown(
    session: &Session,
    id: CommandId,
    root: &Path,
    dir: &Path,
) -> Result<(String, Vec<String>), CommandError> {
    let toc = find_toc(root)
        .ok_or_else(|| bad_for(id, "The notebook has no table of contents file to read."))?;
    let imported =
        map_file_with(&toc, session.tags(), false).map_err(|err| bad_for(id, err.to_string()))?;
    fs::create_dir_all(dir).map_err(|err| io_err(id, "The folder could not be made", err))?;
    let mut failed: Vec<String> = Vec::new();
    write_nodes(dir, &imported.nodes, &mut failed).map_err(|err| bad_for(id, err.to_string()))?;
    let top = imported.nodes.iter().map(|n| n.dir().to_owned()).collect();
    Ok((imported.name, top))
}

fn check_new_folder(id: CommandId, dir: &Path) -> Result<(), CommandError> {
    if dir.exists() {
        let empty = dir.is_dir()
            && fs::read_dir(dir)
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
    Ok(())
}

/// `file.save_as { path, format?, section?, report? }`.
pub(super) fn save_as(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_SAVE_AS;
    let format = string_arg(args, id, "format")?
        .unwrap_or("markdown")
        .trim()
        .to_ascii_lowercase();
    let path = string_arg(args, id, "path")?.ok_or_else(|| {
        bad_for(
            id,
            "path is required; the app asks where to save when it is omitted",
        )
    })?;
    let (nb, root) = current(session, id)?;
    let from_onenote = session.is_onenote_notebook(&nb);
    settle(session, id)?;
    match format.as_str() {
        "onenote-section" | "onenote-package" | "onenote-notebook" if !from_onenote => {
            let out = match format.as_str() {
                "onenote-section" => super::onenote_export::export_onenote_section(session, args)?,
                "onenote-package" => super::onenote_export::export_onenote_package(session, args)?,
                _ => super::onenote_export::export_onenote_notebook(session, args)?,
            };
            Ok(out)
        }
        "onenote-section" => {
            let path = target_path(id, path, &["one"], "OneNote section")?;
            let wanted = session
                .current_section()
                .map(|s| s.id.clone())
                .unwrap_or_default();
            let file = session
                .onenote_book(&nb)
                .and_then(|b| b.sections.iter().find(|s| s.id == wanted))
                .map(|s| root.join(&s.file))
                .ok_or_else(|| bad_for(id, "There is no section shown."))?;
            let data = fs::read(&file).map_err(|err| io_err(id, "The section could not be read", err))?;
            craft_atomic::atomic_write(Path::new(&path), &data)
                .map_err(|err| io_err(id, "The file could not be saved", err))?;
            Ok(CommandOutput {
                value: json!({ "path": path, "format": format, "bytes": data.len(), "findings": 0 }),
            })
        }
        "onenote-package" => Err(bad_for(
            id,
            "This notebook is already stored in OneNote format. Save it as a OneNote folder, or as Markdown.",
        )),
        "onenote-notebook" => {
            let dir = Path::new(path.trim());
            check_new_folder(id, dir)?;
            copy_tree(&root, dir, true)
                .map_err(|err| io_err(id, "The notebook could not be copied", err))?;
            Ok(CommandOutput {
                value: json!({ "path": path.trim(), "format": format, "findings": 0 }),
            })
        }
        "markdown" => {
            let dir = Path::new(path.trim());
            check_new_folder(id, dir)?;
            if from_onenote {
                let (name, top) = onenote_to_markdown(session, id, &root, dir)?;
                write_markdown_config(dir, &name, &top)
                    .map_err(|err| io_err(id, "The notebook settings could not be saved", err))?;
            } else {
                copy_tree(&root, dir, true)
                    .map_err(|err| io_err(id, "The notebook could not be copied", err))?;
            }
            Ok(CommandOutput {
                value: json!({ "path": path.trim(), "format": format, "findings": 0 }),
            })
        }
        other => Err(bad_for(
            id,
            format!("format {other} is not known; use markdown, onenote-section, onenote-package, or onenote-notebook"),
        )),
    }
}

fn write_markdown_config(dir: &Path, name: &str, top: &[String]) -> Result<(), String> {
    let config = notecraft_storage::NotebookConfig {
        id: Some(notecraft_storage::notebook_dir::derived_id(dir)),
        name: Some(name.to_owned()),
        sections: top.to_vec(),
        ..notecraft_storage::NotebookConfig::default()
    };
    notecraft_storage::structure::write_text(
        &dir.join(".notecraft").join("notebook.toml"),
        Some(&notecraft_storage::structure::render_notebook_config(
            &config,
        )),
    )
    .map_err(|err| err.to_string())
}

/// `file.sync_onenote`: write every unsaved page now.
pub(super) fn sync_now(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let mut saved = 0usize;
    let mut waiting = 0usize;
    let mut failed: Vec<String> = Vec::new();
    for (page, outcome) in session.save_dirty() {
        match outcome {
            SaveOutcome::Saved => saved += 1,
            SaveOutcome::NeedsConfirm => waiting += 1,
            SaveOutcome::Failed(why) => failed.push(format!("{page}: {why}")),
            _ => {}
        }
    }
    Ok(CommandOutput {
        value: json!({ "saved": saved, "waiting_for_answer": waiting, "failed": failed }),
    })
}

/// `notebook.format`: how the notebook shown is stored.
pub(super) fn format(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::NOTEBOOK_FORMAT;
    let nb = session
        .current_notebook()
        .map(|nb| nb.id.clone())
        .ok_or_else(|| bad_for(id, "There is no notebook open."))?;
    let kind = if session.is_onenote_notebook(&nb) {
        StorageKind::OneNote
    } else {
        StorageKind::Markdown
    };
    let path = session
        .notebook_root(&nb)
        .map(|p| p.to_string_lossy().into_owned());
    Ok(CommandOutput {
        value: json!({ "notebook": nb, "format": kind.id(), "path": path }),
    })
}

fn page_arg(
    session: &Session,
    id: CommandId,
    args: &Map<String, Value>,
) -> Result<String, CommandError> {
    match string_arg(args, id, "page")? {
        Some(page) => Ok(page.to_owned()),
        None => session
            .current_page()
            .map(|p| p.id.clone())
            .ok_or_else(|| bad_for(id, "There is no page shown. Pass page.")),
    }
}

/// `notebook.onenote_confirm_save { page? }`.
pub(super) fn confirm_save(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::NOTEBOOK_ONENOTE_CONFIRM_SAVE;
    let page = page_arg(session, id, args)?;
    if session.onenote_pending(&page).is_none() {
        return Err(bad_for(id, "That page is not waiting for an answer."));
    }
    let outcome = session.confirm_onenote_save(&page);
    Ok(CommandOutput {
        value: json!({ "page": page, "saved": matches!(outcome, SaveOutcome::Saved), "outcome": format!("{outcome:?}") }),
    })
}

/// `notebook.onenote_cancel_save { page? }`.
pub(super) fn cancel_save(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::NOTEBOOK_ONENOTE_CANCEL_SAVE;
    let page = page_arg(session, id, args)?;
    let known = session.dismiss_onenote_save(&page);
    Ok(CommandOutput {
        value: json!({ "page": page, "was_waiting": known }),
    })
}

/// Move every top-level entry of `root` except `.notecraft` into `aside`. Returns what moved,
/// so a failure can put it back.
fn move_aside(root: &Path, aside: &Path) -> std::io::Result<Vec<(PathBuf, PathBuf)>> {
    fs::create_dir_all(aside)?;
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_name() == ".notecraft" {
            continue;
        }
        let to = aside.join(entry.file_name());
        if let Err(err) = fs::rename(entry.path(), &to) {
            put_back(&moved);
            return Err(err);
        }
        moved.push((entry.path(), to));
    }
    Ok(moved)
}

fn put_back(moved: &[(PathBuf, PathBuf)]) {
    for (from, to) in moved.iter().rev() {
        if let Err(err) = fs::rename(to, from) {
            tracing::warn!("cannot put {} back: {err}", from.display());
        }
    }
}

/// Move every entry of `staging` into `root`. Returns what moved.
fn move_in(staging: &Path, root: &Path) -> std::io::Result<Vec<(PathBuf, PathBuf)>> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for entry in fs::read_dir(staging)? {
        let entry = entry?;
        if entry.file_name() == ".notecraft" {
            continue;
        }
        let to = root.join(entry.file_name());
        if let Err(err) = fs::rename(entry.path(), &to) {
            for (from, placed) in moved.iter().rev() {
                let _ = fs::rename(placed, from);
            }
            return Err(err);
        }
        moved.push((entry.path(), to));
    }
    Ok(moved)
}

/// `notebook.convert { to, yes?, backup? }`: switch the notebook shown between the Markdown
/// folder and OneNote format. Without `yes` the command only returns the report.
pub(super) fn convert(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::NOTEBOOK_CONVERT;
    let to = string_arg(args, id, "to")?
        .ok_or_else(|| bad_for(id, "to is required: markdown or onenote"))?
        .trim()
        .to_ascii_lowercase();
    let target =
        StorageKind::from_id(&to).ok_or_else(|| bad_for(id, "to must be markdown or onenote"))?;
    let yes = bool_arg(args, id, "yes", false)?;
    let backup = bool_arg(args, id, "backup", true)?;
    let (nb, root) = current(session, id)?;
    let now = if session.is_onenote_notebook(&nb) {
        StorageKind::OneNote
    } else {
        StorageKind::Markdown
    };
    if now == target {
        return Err(bad_for(
            id,
            format!("The notebook is stored in {} format already.", target.id()),
        ));
    }
    if !yes {
        return preflight(session, id, &nb, &root, target);
    }
    settle(session, id)?;
    let tag = stamp();
    let mut backup_path: Option<String> = None;
    if backup {
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "notebook".to_owned());
        let dest = root
            .parent()
            .unwrap_or(&root)
            .join(format!("{name}-before-convert-{tag}.zip"));
        crate::export::zip_notebook(&root, &dest).map_err(|err| {
            bad_for(
                id,
                format!("The backup could not be written, so nothing was changed: {err}"),
            )
        })?;
        backup_path = Some(dest.to_string_lossy().into_owned());
    }
    let staging = root.join(STAGING_DIR);
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    let aside = root.join(CONVERT_DIR).join(format!("{}-{tag}", now.id()));
    let mut findings = 0usize;
    let mut report: Vec<String> = Vec::new();
    match target {
        StorageKind::OneNote => {
            let out = crate::onenote_export::folder_export(&root)
                .map_err(|err| bad_for(id, err.to_string()))?;
            findings = out.findings();
            report = out.report_lines();
            crate::onenote_export::write_folder(&staging, &out.files)
                .map_err(|err| bad_for(id, err.to_string()))?;
        }
        StorageKind::Markdown => {
            onenote_to_markdown(session, id, &root, &staging)?;
        }
    }
    let moved = move_aside(&root, &aside).map_err(|err| {
        let _ = fs::remove_dir_all(&staging);
        io_err(
            id,
            "The old files could not be moved aside, nothing was changed",
            err,
        )
    })?;
    if let Err(err) = move_in(&staging, &root) {
        put_back(&moved);
        let _ = fs::remove_dir_all(&staging);
        return Err(io_err(
            id,
            "The new files could not be put in place, nothing was changed",
            err,
        ));
    }
    if let Err(err) = write_storage_kind(&root, target) {
        tracing::warn!("cannot record the storage format: {err}");
        return Err(bad_for(
            id,
            format!("The files were converted but the format could not be recorded: {err}"),
        ));
    }
    let _ = fs::remove_dir_all(&staging);
    if target == StorageKind::Markdown {
        let _ = fs::remove_dir_all(root.join(MEDIA_DIR));
        let _ = fs::remove_dir_all(root.join(HISTORY_DIR));
    }
    // Show the notebook again, read in its new format.
    let index = session
        .notebooks()
        .iter()
        .position(|n| n.id == nb)
        .unwrap_or(0);
    session
        .unlist_notebook(&nb, index)
        .map_err(|err| bad_for(id, err))?;
    let nav = open_folder_for_navigation(&root).map_err(|err| bad_for(id, err.to_string()))?;
    let warnings = register_notebook(session, &root, nav);
    session.mark_changed();
    tracing::info!(to = target.id(), "converted the notebook");
    Ok(CommandOutput {
        value: json!({
            "converted": true,
            "format": target.id(),
            "backup": backup_path,
            "kept_aside": aside.to_string_lossy(),
            "findings": findings,
            "report": report,
            "warnings": warnings,
        }),
    })
}

fn preflight(
    session: &Session,
    id: CommandId,
    nb: &str,
    root: &Path,
    target: StorageKind,
) -> Result<CommandOutput, CommandError> {
    let (report, sections, pages): (Vec<String>, usize, usize) = match target {
        StorageKind::OneNote => {
            let out = crate::onenote_export::folder_export(root)
                .map_err(|err| bad_for(id, err.to_string()))?;
            (out.report_lines(), out.sections, out.pages)
        }
        StorageKind::Markdown => {
            let book = session.onenote_book(nb);
            let sections = book.map_or(0, |b| b.sections.len());
            let pages = book.map_or(0, |b| b.sections.iter().map(|s| s.pages.len()).sum());
            (
                vec![
                    "Pages become Markdown files; ink stays as ink on the page canvas.".to_owned(),
                    "The OneNote files are kept in .notecraft/history/convert.".to_owned(),
                ],
                sections,
                pages,
            )
        }
    };
    let _ = read_storage_kind; // the kind is read when the notebook is opened
    Ok(CommandOutput {
        value: json!({
            "converted": false,
            "needs_confirmation": true,
            "to": target.id(),
            "sections": sections,
            "pages": pages,
            "findings": report.len(),
            "report": report,
        }),
    })
}
