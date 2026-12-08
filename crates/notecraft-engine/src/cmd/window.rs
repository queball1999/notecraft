//! Windows, Back and Forward, and the Quick Access Toolbar (build_plan/05 PR 3.9):
//! `view.new_window`, `window.close`, `nav.back`, `nav.forward`, `qat.add`, `qat.remove`,
//! `qat.reset`. The engine keeps which windows exist and what each shows; the front end opens
//! one native window for each (`session/windows.rs`).

use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::session::Session;

fn invalid(id: CommandId, reason: &str) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.to_owned(),
    }
}

/// `view.new_window { page? }`: open another window on the same session. It shows `page` (the
/// page shown now when omitted); each window then goes its own way through the notebooks while
/// every edit shows in all of them. Returns `{ window }`, the new window's id.
pub(super) fn new_window(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::VIEW_NEW_WINDOW;
    if session.in_extra_window() {
        return Err(invalid(id, "open new windows from the main window"));
    }
    let page = args.get("page").and_then(Value::as_str);
    let window = session
        .open_window(page)
        .map_err(|reason| invalid(id, &reason))?;
    Ok(CommandOutput {
        value: json!({ "window": window }),
    })
}

/// `window.close { id }`: close an extra window. Returns `{ closed }`.
pub(super) fn close_window(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::WINDOW_CLOSE;
    let window = args
        .get("id")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| invalid(id, "id must be a window id"))?;
    Ok(CommandOutput {
        value: json!({ "closed": session.close_window(window) }),
    })
}

/// `nav.back`: show the page shown before this one. Returns `{ page }` (null with no history).
pub(super) fn back(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    Ok(CommandOutput {
        value: json!({ "page": session.go_back() }),
    })
}

/// `nav.forward`: show the page that was left by going back. Returns `{ page }`.
pub(super) fn forward(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    Ok(CommandOutput {
        value: json!({ "page": session.go_forward() }),
    })
}

fn command_arg(id: CommandId, args: &Map<String, Value>) -> Result<&str, CommandError> {
    args.get("command")
        .and_then(Value::as_str)
        .map(str::trim)
        .ok_or_else(|| invalid(id, "command must be a command id"))
}

/// `qat.add { command }`: put a command at the end of the Quick Access Toolbar. A command
/// already there is left where it is. Returns `{ added }`.
pub(super) fn qat_add(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::QAT_ADD;
    let command = command_arg(id, args)?;
    if !crate::quick_access::is_known(command) {
        let reason = if crate::cmd::is_known_command(command) {
            "that command is Coming Soon, so it cannot go on the toolbar yet"
        } else {
            "no command has that id"
        };
        return Err(invalid(id, reason));
    }
    if session.quick_access().contains(command) {
        return Ok(CommandOutput {
            value: json!({ "added": false }),
        });
    }
    if !session.quick_access_mut().add(command) {
        return Err(invalid(
            id,
            &format!(
                "the toolbar holds at most {} commands",
                crate::quick_access::MAX_ITEMS
            ),
        ));
    }
    session.mark_changed();
    Ok(CommandOutput {
        value: json!({ "added": true }),
    })
}

/// `qat.remove { command }`: take a command off the toolbar. Returns `{ removed }`.
pub(super) fn qat_remove(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let command = command_arg(ids::QAT_REMOVE, args)?;
    let removed = session.quick_access_mut().remove(command);
    if removed {
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "removed": removed }),
    })
}

/// `qat.reset`: the toolbar back to Undo, Redo, and Back. Returns `{ changed }`.
pub(super) fn qat_reset(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let changed = session.quick_access_mut().reset();
    if changed {
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "changed": changed }),
    })
}

/// `qat.move { command, to }`: move an item of the toolbar to place `to` (0 is first; a place
/// past the end means last). Returns `{ moved }`.
pub(super) fn qat_move(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::QAT_MOVE;
    let command = command_arg(id, args)?;
    let to = args
        .get("to")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid(id, "to must be a place from 0"))?;
    let to = usize::try_from(to).unwrap_or(usize::MAX);
    let Some(moved) = session.quick_access_mut().move_to(command, to) else {
        return Err(invalid(id, "that command is not on the toolbar"));
    };
    if moved {
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "moved": moved }),
    })
}

/// `qat.position { position }`: show the toolbar `above` or `below` the ribbon. Returns
/// `{ changed }`.
pub(super) fn qat_position(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::QAT_POSITION;
    let below = match args.get("position").and_then(Value::as_str).map(str::trim) {
        Some("above") => false,
        Some("below") => true,
        _ => return Err(invalid(id, "position must be above or below")),
    };
    let changed = session.quick_access_mut().set_below(below);
    if changed {
        session.mark_changed();
    }
    Ok(CommandOutput {
        value: json!({ "changed": changed }),
    })
}
