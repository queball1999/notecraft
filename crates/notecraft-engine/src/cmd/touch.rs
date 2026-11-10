//! Touch input command (PR 3.10): `draw.touch` is OneNote's Draw > Draw with Touch. On, one
//! finger draws with the current tool; off, one finger pans the page. Two fingers always pinch
//! and pan, and the app saves the setting with the other Draw preferences.

use serde_json::json;

use super::{ids, CommandError, CommandOutput, Map, Value};
use crate::session::Session;

/// `draw.touch { enabled? }`: turn Draw with Touch on or off; toggled when `enabled` is left
/// out. Returns `{ "enabled": bool }`.
pub(super) fn toggle(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let enabled = match args.get("enabled") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_bool().ok_or_else(|| CommandError::InvalidArgs {
            id: ids::DRAW_TOUCH,
            reason: "enabled must be true or false".to_owned(),
        })?),
    };
    let next = enabled.unwrap_or(!session.ink().draw_with_touch());
    session.set_draw_with_touch(next);
    Ok(CommandOutput {
        value: json!({ "enabled": next }),
    })
}
