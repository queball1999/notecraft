//! Spell checking commands (PR 3.4): `review.spelling` turns checking on or off, `spell.ignore`
//! and `spell.add` change what the checker accepts, and `spell.replace` puts a suggestion in
//! the page. The underlines and the suggestion menu are in the front end; they ask
//! [`Session::misspelling_at`] what is under the pointer and run these commands.

use notecraft_canvas::text::TextEdit;
use notecraft_markdown::spell::{self, MAX_WORD_BYTES};
use serde_json::json;

use super::text::Ctx;
use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::session::Session;

fn invalid(id: CommandId, reason: &str) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.to_owned(),
    }
}

fn applied(done: bool) -> CommandOutput {
    CommandOutput {
        value: json!({ "applied": done }),
    }
}

/// `review.spelling { enabled? }`: turn spell checking on or off; it flips when `enabled` is
/// left out. The setting is kept in the settings file by the app.
pub(super) fn toggle(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let on = match args.get("enabled") {
        None | Some(Value::Null) => !session.spelling_enabled(),
        Some(Value::Bool(on)) => *on,
        Some(_) => {
            return Err(invalid(
                ids::REVIEW_SPELLING,
                "enabled must be true or false",
            ))
        }
    };
    session.set_spelling_enabled(on);
    Ok(CommandOutput {
        value: json!({ "enabled": on }),
    })
}

fn word_arg(id: CommandId, args: &Map<String, Value>) -> Result<String, CommandError> {
    let word = args
        .get("word")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(id, "word must be a string"))?;
    if word.trim().is_empty() || word.len() > MAX_WORD_BYTES {
        return Err(invalid(id, "word must be 1 to 40 letters"));
    }
    Ok(word.to_owned())
}

/// `spell.ignore { word }`: stop flagging `word` (in any case) until the app closes.
pub(super) fn ignore(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let word = word_arg(ids::SPELL_IGNORE, args)?;
    Ok(applied(session.ignore_word(&word)))
}

/// `spell.add { word }`: add `word` to the user dictionary, which the app keeps in the
/// settings folder.
pub(super) fn add(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let word = word_arg(ids::SPELL_ADD, args)?;
    Ok(applied(session.add_user_word(&word)))
}

/// `spell.replace { at, replacement }`: replace the word at byte `at` of the page text with
/// `replacement` (a suggestion). One undo step; the caret ends after the new word.
pub(super) fn replace(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::SPELL_REPLACE;
    let at = args
        .get("at")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| invalid(id, "at must be a non-negative integer"))?;
    let replacement = args
        .get("replacement")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(id, "replacement must be a string"))?;
    if replacement.is_empty()
        || replacement.len() > 2 * MAX_WORD_BYTES
        || replacement.contains(['\n', '\r'])
    {
        return Err(invalid(id, "replacement must be a short word on one line"));
    }
    let Some(ctx) = Ctx::new(session) else {
        return Ok(applied(false));
    };
    let shown = ctx.text.get(..ctx.visible).unwrap_or_default();
    let Some(found) = spell::word_at(shown, at) else {
        return Ok(applied(false));
    };
    let end = found.range.start + replacement.len();
    let edit = TextEdit {
        at: found.range.start,
        remove: found.range.len(),
        insert: replacement.to_owned(),
        anchor: end,
        head: end,
    };
    Ok(applied(ctx.apply(session, edit, false)))
}
