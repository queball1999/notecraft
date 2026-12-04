//! History tab commands (build_plan/05 PR 3.5): Page Versions (`history.page_versions`,
//! `history.versions.select`, `history.versions.restore`, `history.versions.delete`,
//! `history.versions.close`) and the Notebook Recycle Bin (`history.recycle_bin`,
//! `history.recycle.restore`, `history.recycle.delete`, `history.recycle.empty`,
//! `history.recycle.cancel`, `history.recycle.close`). The session keeps the panes' state;
//! the front end shows it.

use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::session::{EditError, Session};

fn bad(id: CommandId, err: EditError) -> CommandError {
    CommandError::InvalidArgs { id, reason: err.0 }
}

fn text<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn missing(id: CommandId, name: &str) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: format!("{name} is required"),
    }
}

fn versions_value(session: &Session) -> Value {
    let rows: Vec<Value> = session
        .versions()
        .rows
        .iter()
        .map(|v| {
            json!({
                "file": v.file,
                "taken": v.taken,
                "time": session.time_text(v.taken),
                "size": v.size,
                "author": v.author,
            })
        })
        .collect();
    json!({ "page": session.versions().page, "versions": rows })
}

/// `history.page_versions`: show the Page Versions pane for the page shown. Returns the list.
pub(super) fn page_versions(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    session.open_versions();
    Ok(CommandOutput {
        value: versions_value(session),
    })
}

/// The version a command names: `file`, else the one selected in the pane.
fn version_file(
    session: &Session,
    id: CommandId,
    args: &Map<String, Value>,
) -> Result<String, CommandError> {
    text(args, "file")
        .map(str::to_owned)
        .or_else(|| session.versions().selected.clone())
        .ok_or_else(|| missing(id, "file"))
}

/// `history.versions.select { file }`: show a version read-only in the pane.
pub(super) fn versions_select(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::HISTORY_VERSIONS_SELECT;
    let file = text(args, "file").ok_or_else(|| missing(id, "file"))?;
    session.select_version(file).map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "file": file, "preview": session.versions().preview }),
    })
}

/// `history.versions.restore { file? }`: make a version the page shown, as one undo step. The
/// text the page has now is kept as a version first.
pub(super) fn versions_restore(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::HISTORY_VERSIONS_RESTORE;
    let file = version_file(session, id, args)?;
    session.restore_version(&file).map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "restored": file }),
    })
}

/// `history.versions.delete { file? }`: remove a version for good.
pub(super) fn versions_delete(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::HISTORY_VERSIONS_DELETE;
    let file = version_file(session, id, args)?;
    session.delete_version(&file).map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "deleted": file }),
    })
}

/// `history.versions.close`: hide the pane.
pub(super) fn versions_close(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    if session.versions().open {
        session.close_side_panes(None);
        session.mark_changed();
    }
    Ok(CommandOutput::default())
}

fn recycle_value(session: &Session) -> Value {
    let items: Vec<Value> = session
        .recycle()
        .items
        .iter()
        .map(|item| {
            json!({
                "slot": item.slot,
                "title": item.title(),
                "kind": item.kind.label(),
                "original": item.original,
                "deleted": item.deleted,
                "time": session.time_text(i64::try_from(item.deleted).unwrap_or(0)),
            })
        })
        .collect();
    json!({ "items": items })
}

/// `history.recycle_bin`: show the Notebook Recycle Bin pane for the notebook shown. Returns
/// the deleted items.
pub(super) fn recycle_bin(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    session.open_recycle();
    Ok(CommandOutput {
        value: recycle_value(session),
    })
}

/// `history.recycle.restore { slot }`: put a deleted page or section back, where it was when
/// that place is still there. One undo step. Returns where it went.
pub(super) fn recycle_restore(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::HISTORY_RECYCLE_RESTORE;
    let slot = text(args, "slot").ok_or_else(|| missing(id, "slot"))?;
    let restored = session.restore_trash_item(slot).map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({
            "id": restored.id,
            "path": restored.path,
            "in_place": restored.in_place,
        }),
    })
}

/// `history.recycle.delete { slot }`: delete one item for good. Not undoable.
pub(super) fn recycle_delete(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::HISTORY_RECYCLE_DELETE;
    let slot = text(args, "slot").ok_or_else(|| missing(id, "slot"))?;
    session.purge_trash_item(slot).map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "deleted": slot }),
    })
}

/// `history.recycle.empty { confirm? }`: delete everything in the Recycle Bin for good. Without
/// `confirm: true` nothing is deleted and the pane asks first (`needs_confirm`). Not undoable.
pub(super) fn recycle_empty(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::HISTORY_RECYCLE_EMPTY;
    let confirm = args
        .get("confirm")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !confirm {
        let asked = session.ask_to_empty_recycle_bin().map_err(|e| bad(id, e))?;
        return Ok(CommandOutput {
            value: json!({ "emptied": false, "needs_confirm": asked }),
        });
    }
    let count = session.empty_recycle_bin().map_err(|e| bad(id, e))?;
    Ok(CommandOutput {
        value: json!({ "emptied": true, "count": count }),
    })
}

/// `history.recycle.cancel`: drop the Empty Recycle Bin question.
pub(super) fn recycle_cancel(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    session.cancel_empty_recycle_bin();
    Ok(CommandOutput::default())
}

/// `history.recycle.close`: hide the pane.
pub(super) fn recycle_close(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    if session.recycle().open {
        session.close_side_panes(None);
        session.mark_changed();
    }
    Ok(CommandOutput::default())
}
