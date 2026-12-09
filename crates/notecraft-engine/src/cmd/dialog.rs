//! `dialog.close` and `dialog.answer`: every dialog button is a command, so an agent or a UI
//! test can answer a dialog by id instead of clicking (docs/control-protocol.md section 3.2).
//!
//! Dialogs live in the front end, so the desktop shell runs these two itself, against the
//! dialog it has open. Without a window (the command line, the headless MCP server) there is
//! never a dialog, and the handlers here say so.

use super::{ids, ArgKind, ArgSpec, CommandError, CommandId, CommandOutput, Map, Value};
use crate::session::Session;

const DIALOG_ARG: ArgSpec = ArgSpec::optional(
    "dialog",
    ArgKind::String,
    "The id of the dialog expected to be open, as the control channel's state.get lists it; the command fails if another one is open.",
);

pub(super) const CLOSE_ARGS: &[ArgSpec] = &[DIALOG_ARG];

pub(super) const ANSWER_ARGS: &[ArgSpec] = &[
    ArgSpec::required(
        "button",
        ArgKind::String,
        "The button id to press, one of the buttons state.get lists for the dialog.",
    ),
    DIALOG_ARG,
    ArgSpec::optional(
        "rows",
        ArgKind::Integer,
        "Insert Table: the number of rows to type before OK.",
    ),
    ArgSpec::optional(
        "columns",
        ArgKind::Integer,
        "Insert Table: the number of columns to type before OK.",
    ),
    ArgSpec::optional(
        "name",
        ArgKind::String,
        "Notebook Properties: the name to type before OK.",
    ),
    ArgSpec::optional(
        "color",
        ArgKind::String,
        "Notebook Properties: the color to pick before OK, as #RRGGBB.",
    ),
];

/// The error both commands give where no dialog is open.
pub fn no_dialog(id: CommandId) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: "no dialog is open".to_owned(),
    }
}

/// `dialog.close` without a window: there is no dialog.
pub(super) fn close(
    _session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    Err(no_dialog(ids::DIALOG_CLOSE))
}

/// `dialog.answer` without a window: there is no dialog.
pub(super) fn answer(
    _session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    Err(no_dialog(ids::DIALOG_ANSWER))
}
