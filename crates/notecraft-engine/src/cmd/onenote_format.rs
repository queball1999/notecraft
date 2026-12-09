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
use crate::convert_files::{self, Swap, SwapError, CONVERT_DIR};
use crate::convert_report::{
    report_markdown, unique_title, write_backup, Backup, ReportInput, REPORT_TITLE,
};
use crate::onenote_export::ExportScope;
use crate::onenote_import::{map_file_with, write_nodes, write_section_dir};
use crate::onenote_store::find_toc;
use crate::open::open_folder_for_navigation;
use crate::session::{SaveOutcome, Session};
use notecraft_onenote_import::{ImportNode, ImportPage, ImportSection};
use notecraft_storage::StorageKind;

pub(super) fn current(session: &Session, id: CommandId) -> Result<(String, PathBuf), CommandError> {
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
pub(super) fn settle(session: &mut Session, id: CommandId) -> Result<(), CommandError> {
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
pub(super) fn copy_tree(src: &Path, dst: &Path, top: bool) -> std::io::Result<()> {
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
        // The format marker of a notebook in OneNote format is not copied: a copy gets its own
        // (`onenote_meta::adopt_copy`).
        if top && name_text == notecraft_storage::meta::MARKER_FILE_NAME {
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
            "history" | "media" | "recovery" | "convert-staging" | "convert.journal"
        ) || name.starts_with("index.sqlite");
        if skip || !entry.file_type()?.is_file() {
            continue;
        }
        fs::copy(entry.path(), dst.join(&name))?;
    }
    Ok(())
}

/// What [`onenote_to_markdown`] wrote.
struct ToMarkdown {
    /// The names of the top-level entries.
    top: Vec<String>,
    /// Attachments that could not be stored.
    failed: Vec<String>,
    /// The top-level "Conversion report" section of an earlier conversion, not written yet:
    /// the new report page goes into it, so a conversion back and forth keeps one report
    /// section (hand check A.6, docs/onenote-write.md section 29).
    report: Option<ImportSection>,
}

/// Write the pages of the OneNote notebook at `root` as a Markdown notebook folder into `dir`
/// (no `.notecraft` folder). With `hold_report`, a top-level "Conversion report" section is
/// returned instead of written.
fn onenote_to_markdown(
    session: &Session,
    id: CommandId,
    root: &Path,
    dir: &Path,
    hold_report: bool,
) -> Result<ToMarkdown, CommandError> {
    let toc = find_toc(root)
        .ok_or_else(|| bad_for(id, "The notebook has no table of contents file to read."))?;
    let mut imported =
        map_file_with(&toc, session.tags(), false).map_err(|err| bad_for(id, err.to_string()))?;
    fs::create_dir_all(dir).map_err(|err| io_err(id, "The folder could not be made", err))?;
    let top = imported.nodes.iter().map(|n| n.dir().to_owned()).collect();
    let held = if hold_report {
        imported.nodes.iter().position(|n| {
            matches!(n, ImportNode::Section(s) if s.name.trim().eq_ignore_ascii_case(REPORT_TITLE))
        })
    } else {
        None
    };
    let report = match held.map(|at| imported.nodes.remove(at)) {
        Some(ImportNode::Section(s)) => Some(s),
        _ => None,
    };
    let mut failed: Vec<String> = Vec::new();
    write_nodes(dir, &imported.nodes, &mut failed).map_err(|err| bad_for(id, err.to_string()))?;
    Ok(ToMarkdown {
        top,
        failed,
        report,
    })
}

/// Put the report page `text` into `section` (the report section of an earlier conversion):
/// it replaces the page titled "Conversion report", or goes first when there is none. Other
/// pages the person added to the section stay.
fn put_report_page(section: &mut ImportSection, text: String) {
    let at = section
        .pages
        .iter()
        .position(|p| p.title.trim().eq_ignore_ascii_case(REPORT_TITLE));
    match at {
        Some(at) => {
            if let Some(page) = section.pages.get_mut(at) {
                page.text = text;
                page.attachments.clear();
                page.level = 0;
            }
        }
        None => {
            let mut file = format!("{REPORT_TITLE}.md");
            let mut n = 2;
            while section
                .pages
                .iter()
                .any(|p| p.file.eq_ignore_ascii_case(&file))
                && n < 1_000
            {
                file = format!("{REPORT_TITLE} {n}.md");
                n += 1;
            }
            section.pages.insert(
                0,
                ImportPage {
                    file,
                    title: REPORT_TITLE.to_owned(),
                    level: 0,
                    text,
                    attachments: Vec::new(),
                    guid: None,
                },
            );
        }
    }
}

pub(super) fn check_new_folder(id: CommandId, dir: &Path) -> Result<(), CommandError> {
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
            crate::onenote_meta::adopt_copy(&root, dir)
                .map_err(|err| io_err(id, "The notebook settings could not be saved", err))?;
            Ok(CommandOutput {
                value: json!({ "path": path.trim(), "format": format, "findings": 0 }),
            })
        }
        "markdown" | "markdown-section" | "markdown-page" => {
            // A copy: the notebook, section, or page written as Markdown (docs/markdown.md 12).
            // Save As Markdown, which also opens the copy, is `file.save_as_markdown`.
            let mut export = args.clone();
            export.insert(
                "scope".to_owned(),
                Value::from(match format.as_str() {
                    "markdown-section" => "section",
                    "markdown-page" => "page",
                    _ => "notebook",
                }),
            );
            super::markdown_export::export_markdown(session, &export)
        }
        other => Err(bad_for(
            id,
            format!("format {other} is not known; use markdown, markdown-section, markdown-page, onenote-section, onenote-package, or onenote-notebook"),
        )),
    }
}

/// Why a page that waits for the person was not written, for `file.sync_onenote`.
fn waiting_reason(session: &Session, page: &str, outcome: &SaveOutcome) -> String {
    match outcome {
        SaveOutcome::NeedsConfirm => "saving in OneNote format would lose something on this page: answer Save anyway or Keep editing (notebook.onenote_confirm_save or notebook.onenote_cancel_save)".to_owned(),
        _ if session.is_page_gone(page) => "the page is no longer in its section file, or the section file was moved or deleted: answer Keep my version or Use outside version (file.keep_my_version or file.use_outside_version)".to_owned(),
        _ => "OneNote (or another program) changed this page's section file while the page had unsaved changes: answer Keep my version or Use outside version (file.keep_my_version or file.use_outside_version)".to_owned(),
    }
}

/// `file.sync_onenote`: write every unsaved page now. Every page that was not written is in
/// `failed` or `waiting` with the reason; `message` says it in one line.
pub(super) fn sync_now(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let mut saved = 0usize;
    let mut waiting: Vec<Value> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut first_reason: Option<String> = None;
    for (page, outcome) in session.save_dirty() {
        match outcome {
            SaveOutcome::Saved | SaveOutcome::Unchanged | SaveOutcome::Promoted { .. } => {
                saved += 1;
            }
            SaveOutcome::NeedsConfirm | SaveOutcome::Conflict => {
                let reason = waiting_reason(session, &page, &outcome);
                first_reason.get_or_insert_with(|| reason.clone());
                waiting.push(json!({ "page": page, "reason": reason }));
            }
            SaveOutcome::Failed(why) => {
                first_reason.get_or_insert_with(|| why.clone());
                failed.push(format!("{page}: {why}"));
            }
            SaveOutcome::ReadOnly => {
                let why =
                    "the page is read-only (it could not be read whole), so it is never written"
                        .to_owned();
                first_reason.get_or_insert_with(|| why.clone());
                failed.push(format!("{page}: {why}"));
            }
            SaveOutcome::NoFile => {
                let why = "the page has no section file to be written to".to_owned();
                first_reason.get_or_insert_with(|| why.clone());
                failed.push(format!("{page}: {why}"));
            }
            SaveOutcome::NotDirty => {}
        }
    }
    let not_written = waiting.len() + failed.len();
    let message = match (not_written, first_reason) {
        (0, _) | (_, None) => {
            if saved == 1 {
                "Saved 1 page.".to_owned()
            } else {
                format!("Saved {saved} pages.")
            }
        }
        (1, Some(why)) => format!("1 page was not written: {why}."),
        (n, Some(why)) => format!("{n} pages were not written. The first: {why}."),
    };
    Ok(CommandOutput {
        value: json!({
            "saved": saved,
            "waiting_for_answer": waiting.len(),
            "waiting": waiting,
            "failed": failed,
            "not_written": not_written,
            "message": message,
        }),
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

/// What a markdown notebook cannot carry that the OneNote files had (section 3.8), plus the
/// attachments that could not be stored.
fn markdown_lines(failed: &[String]) -> Vec<String> {
    let mut lines = vec![
        "Pages become Markdown files; ink stays as ink on the page canvas.".to_owned(),
        "OneNote version pages and objects NoteCraft never mapped are not carried; they stay in the kept-aside OneNote files.".to_owned(),
    ];
    for name in failed {
        lines.push(format!("The attachment {name} could not be stored."));
    }
    lines
}

/// What the staging step of a conversion learned, for the result and the report page.
#[derive(Default)]
struct Staged {
    findings: usize,
    lines: Vec<String>,
    sections: usize,
    pages: usize,
}

/// What the report page needs besides the report lines.
struct ReportContext<'a> {
    secs: u64,
    backup: Option<&'a str>,
    aside: &'a str,
}

/// `notebook.convert { to, yes?, backup?, report_page? }`: switch the notebook shown between the
/// Markdown folder and OneNote format. Without `yes` the command only returns the report. The
/// file moves are journaled (`convert_files`), so a crash is repaired on the next open.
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
    let report_page = bool_arg(args, id, "report_page", true)?;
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
    // A journal left by an earlier crash is repaired before a new conversion starts.
    let _ = convert_files::recover(&root);
    let secs: u64 = stamp().parse().unwrap_or(0);
    // Two conversions in one second must not share a kept-aside folder.
    let mut tag = secs.to_string();
    let mut n = 1;
    let taken = |tag: &str| {
        let name = format!("{}-{tag}", now.id());
        root.join(CONVERT_DIR).join(&name).exists()
            || notecraft_storage::meta::meta_path(&root, "history")
                .join("convert")
                .join(&name)
                .exists()
    };
    while taken(&tag) && n < 1000 {
        n += 1;
        tag = format!("{secs}-{n}");
    }
    let mut backup_done: Option<Backup> = None;
    if backup {
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "notebook".to_owned());
        let file = format!("{name}-before-convert-{tag}.zip");
        let primary = root.parent().unwrap_or(&root).join(&file);
        let fallback = root.join(CONVERT_DIR).join(&file);
        backup_done =
            Some(write_backup(&root, &primary, &fallback).map_err(|why| bad_for(id, why))?);
    }
    let backup_shown = backup_done.as_ref().map(|b| {
        if b.fallback && target == StorageKind::OneNote {
            // The zip is in the notebook's `.notecraft` folder while the conversion runs and in
            // NoteCraft's data folder for the notebook afterwards.
            let name = b.path.file_name().map(|n| n.to_string_lossy().into_owned());
            format!(
                "history/convert/{} in NoteCraft's data folder for this notebook",
                name.unwrap_or_default()
            )
        } else if b.fallback {
            b.path
                .strip_prefix(&root)
                .unwrap_or(&b.path)
                .to_string_lossy()
                .into_owned()
        } else {
            b.path.to_string_lossy().into_owned()
        }
    });
    let swap = Swap {
        root: &root,
        from: now,
        to: target,
        tag: &tag,
        backup: backup_shown.clone(),
    };
    let aside_rel = swap.aside_shown();
    let mut staged = Staged::default();
    let session_ref: &Session = session;
    let swapped = convert_files::run(
        &swap,
        |staging| {
            stage_files(
                session_ref,
                &root,
                staging,
                now,
                target,
                report_page.then_some(ReportContext {
                    secs,
                    backup: backup_shown.as_deref(),
                    aside: &aside_rel,
                }),
                &mut staged,
            )
        },
        None,
    )
    .map_err(|err| match err {
        SwapError::Failed(why) => bad_for(id, why),
        SwapError::Crashed(at) => bad_for(id, format!("The conversion stopped at {at:?}.")),
    })?;
    // The backup zip kept in the notebook moved with the rest of `.notecraft`.
    if let Some(b) = backup_done.as_mut() {
        if b.fallback && target == StorageKind::OneNote {
            if let Some(name) = b.path.file_name() {
                b.path = notecraft_storage::meta::meta_path(&root, "history")
                    .join("convert")
                    .join(name);
            }
        }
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
            "backup": backup_done.as_ref().map(|b| b.path.to_string_lossy().into_owned()),
            "backup_in_notebook": backup_done.as_ref().is_some_and(|b| b.fallback),
            "backup_note": backup_done.as_ref().and_then(|b| b.note.clone()),
            "kept_aside": swapped.aside.to_string_lossy(),
            "findings": staged.findings,
            "report": staged.lines,
            "report_page": report_page,
            "sections": staged.sections,
            "pages": staged.pages,
            "warnings": warnings,
        }),
    })
}

/// Build the new files of a conversion in `staging`, with the "Conversion report" page when
/// `report` is given.
fn stage_files(
    session: &Session,
    root: &Path,
    staging: &Path,
    from: StorageKind,
    to: StorageKind,
    report: Option<ReportContext<'_>>,
    staged: &mut Staged,
) -> Result<(), String> {
    let id = ids::NOTEBOOK_CONVERT;
    let page_text = |staged: &Staged, ctx: &ReportContext<'_>| {
        report_markdown(&ReportInput {
            from,
            to,
            sections: staged.sections,
            pages: staged.pages,
            lines: &staged.lines,
            backup: ctx.backup,
            aside: ctx.aside,
            when: ctx.secs,
        })
    };
    match to {
        StorageKind::OneNote => {
            let mut collected = crate::onenote_export::collect_with(
                root,
                &ExportScope::Notebook,
                Some(session.tags()),
            )
            .map_err(|e| e.to_string())?;
            let first = collected
                .folder_files(&crate::onenote_export::write_options())
                .map_err(|e| e.to_string())?;
            staged.findings = first.findings();
            staged.lines = first.report_lines();
            staged.sections = first.sections;
            staged.pages = first.pages;
            let out = match &report {
                Some(ctx) => {
                    // A second pass with the report page in the notebook; the page itself has
                    // nothing OneNote cannot hold.
                    collected.add_report_section(page_text(staged, ctx));
                    collected
                        .folder_files(&crate::onenote_export::write_options())
                        .map_err(|e| e.to_string())?
                }
                None => first,
            };
            crate::onenote_export::write_folder(staging, &out.files).map_err(|e| e.to_string())
        }
        StorageKind::Markdown => {
            let written = onenote_to_markdown(session, id, root, staging, report.is_some())
                .map_err(|e| e.to_string())?;
            let failed = written.failed;
            let book = session
                .current_notebook()
                .and_then(|nb| session.onenote_book(&nb.id));
            staged.sections = book.map_or(0, |b| b.sections.len());
            staged.pages = book.map_or(0, |b| b.sections.iter().map(|s| s.pages.len()).sum());
            staged.lines = markdown_lines(&failed);
            staged.findings = failed.len();
            if let Some(ctx) = &report {
                // The report section of an earlier conversion is reused; a new one is made
                // like any other section, with its `.section.toml`.
                let mut section = written.report.unwrap_or_else(|| {
                    let name = unique_title(written.top.iter().map(String::as_str));
                    ImportSection {
                        dir: name,
                        name: REPORT_TITLE.to_owned(),
                        color: None,
                        guid: None,
                        pages: Vec::new(),
                    }
                });
                put_report_page(&mut section, page_text(staged, ctx));
                let mut lost: Vec<String> = Vec::new();
                write_section_dir(&staging.join(&section.dir), &section, &mut lost)
                    .map_err(|e| format!("The report could not be written: {e}"))?;
                if !lost.is_empty() {
                    tracing::warn!(count = lost.len(), "report section attachments not stored");
                }
            }
            Ok(())
        }
    }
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
            let out = crate::onenote_export::folder_export(root, Some(session.tags()))
                .map_err(|err| bad_for(id, err.to_string()))?;
            (out.report_lines(), out.sections, out.pages)
        }
        StorageKind::Markdown => {
            let book = session.onenote_book(nb);
            let sections = book.map_or(0, |b| b.sections.len());
            let pages = book.map_or(0, |b| b.sections.iter().map(|s| s.pages.len()).sum());
            let mut lines = markdown_lines(&[]);
            lines.push("The OneNote files are kept in .notecraft/history/convert.".to_owned());
            (lines, sections, pages)
        }
    };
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

/// `file.notebook_properties { id? }`: what the Notebook Properties dialog shows for a
/// notebook: its name, color, folder, and how it is stored. The app opens the dialog with this;
/// changes go through `notebook.rename`, `notebook.set_color`, and `notebook.convert`.
pub(super) fn properties(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_NOTEBOOK_PROPERTIES;
    let wanted = string_arg(args, id, "id")?.map(str::to_owned);
    let nb = wanted
        .or_else(|| session.selection().notebook.clone())
        .ok_or_else(|| bad_for(id, "There is no notebook open."))?;
    let book = session
        .notebooks()
        .iter()
        .find(|n| n.id == nb)
        .ok_or_else(|| bad_for(id, "That notebook is not open."))?;
    let sections = book.all_sections();
    let section_count = sections.len();
    let page_count: usize = sections.iter().map(|s| s.pages.len()).sum();
    let root = session.notebook_root(&nb).map(Path::to_path_buf);
    let storage = match &root {
        None => "none",
        Some(_) if session.is_onenote_notebook(&nb) => StorageKind::OneNote.id(),
        Some(_) => StorageKind::Markdown.id(),
    };
    Ok(CommandOutput {
        value: json!({
            "notebook": nb,
            "name": book.name,
            "color": format!("#{:06X}", book.color),
            "path": root.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "folder_exists": root.as_ref().is_some_and(|p| p.is_dir()),
            "storage": storage,
            "sections": section_count,
            "pages": page_count,
        }),
    })
}

/// `file.notebook_open_folder { id? }`: the folder of a notebook, for the app to show in the
/// file manager. An error for a sample notebook or a folder that is gone.
pub(super) fn open_folder(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_NOTEBOOK_OPEN_FOLDER;
    let nb = string_arg(args, id, "id")?
        .map(str::to_owned)
        .or_else(|| session.selection().notebook.clone())
        .ok_or_else(|| bad_for(id, "There is no notebook open."))?;
    let root = session
        .notebook_root(&nb)
        .map(Path::to_path_buf)
        .ok_or_else(|| bad_for(id, "This notebook has no folder on disk."))?;
    if !root.is_dir() {
        return Err(bad_for(id, "The notebook folder was not found."));
    }
    Ok(CommandOutput {
        value: json!({ "notebook": nb, "path": root.to_string_lossy() }),
    })
}
