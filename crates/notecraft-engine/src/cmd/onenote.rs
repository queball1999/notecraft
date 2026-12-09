//! `file.import_onenote { path, out?, open? }`: convert a OneNote file (.one, .onetoc2, or
//! .onepkg) into a new notebook folder, with an "Import report" page at the top that says what
//! was left out (docs/onenote-import.md, build_plan/05 PR 3.17).
//!
//! Both `path` and `out` are optional in the schema so the app can send the command first and
//! ask with its pickers. Run without them (from the control channel), the command fails with
//! `invalid_args`. The folder is written through the normal save path; with `open` (the
//! default) the new notebook is then shown.

use std::path::Path;

use serde_json::json;

use super::export::{bad_for, bool_arg, string_arg};
use super::file::register_notebook;
use super::{ids, CommandError, CommandOutput, Map, Value};
use crate::onenote_import::{import_to_folder, unread_message};
use crate::open::open_folder_for_navigation;
use crate::recent::{RecentItem, RecentKind};
use crate::session::Session;

pub(super) fn import_onenote(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_IMPORT_ONENOTE;
    let source = string_arg(args, id, "path")?.ok_or_else(|| {
        bad_for(
            id,
            "path is required; the app asks with a picker when it is omitted",
        )
    })?;
    let out = string_arg(args, id, "out")?.ok_or_else(|| {
        bad_for(
            id,
            "out is required; the app asks where to put the notebook when it is omitted",
        )
    })?;
    let open = bool_arg(args, id, "open", true)?;
    let source = Path::new(source.trim());
    let out = Path::new(out.trim());
    if out.as_os_str().is_empty() {
        return Err(bad_for(id, "out must name a folder"));
    }
    let written = import_to_folder(source, out, session.tags())
        .map_err(|err| bad_for(id, err.to_string()))?;
    session.set_tags(written.tags.clone());
    // Pages and sections that could not be read come first: the app shows the warnings, and
    // the command line exits with its partial result code when `unread` is not empty
    // (docs/cli.md, exit codes; docs/onenote-write.md section 30).
    let mut warnings: Vec<String> = written.unread.iter().map(unread_message).collect();
    let unread: Vec<Value> = written
        .unread
        .iter()
        .map(|u| {
            json!({
                "what": u.what,
                "kind": if u.section { "section" } else { "page" },
                "reason": u.reason,
            })
        })
        .collect();
    if open {
        let nav = open_folder_for_navigation(out).map_err(|err| bad_for(id, err.to_string()))?;
        warnings.extend(register_notebook(session, out, nav));
        if let Some(item) = RecentItem::new(RecentKind::Notebook, &out.to_string_lossy()) {
            session.recents_mut().push(item);
        }
    }
    session.mark_changed();
    tracing::info!(
        pages = written.summary.pages,
        has_findings = written.has_findings,
        "imported a OneNote file"
    );
    let s = &written.summary;
    Ok(CommandOutput {
        value: json!({
            "path": source.to_string_lossy(),
            "out": out.to_string_lossy(),
            "opened": open,
            "sections": s.sections,
            "pages": s.pages,
            "groups": s.groups,
            "deleted_pages": s.deleted_pages,
            "skipped_sections": s.skipped_sections,
            "failed_pages": s.failed_pages,
            "unread": unread,
            "custom_tags": written.custom_tags,
            "report_page": written.report_page,
            "has_findings": written.has_findings,
            "failed_attachments": written.failed_attachments,
            "warnings": warnings,
        }),
    })
}
