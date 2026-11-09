//! Ink Replay commands (PR 3.2): `draw.ink_replay` starts and ends the replay of the page
//! shown, and `replay.play`, `replay.pause`, `replay.rewind`, `replay.skip_back`,
//! `replay.skip_forward`, `replay.seek`, `replay.advance`, and `replay.close` are the buttons
//! of its transport bar.
//!
//! A replay only shows the page's strokes in the order they were drawn. It changes nothing in
//! the page, is not saved, and is not an undo step.

use serde_json::json;

use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::replay::Replay;
use crate::session::Session;

fn invalid(id: CommandId, reason: impl Into<String>) -> CommandError {
    CommandError::InvalidArgs {
        id,
        reason: reason.into(),
    }
}

/// Where the replay stands, for the result of every replay command.
fn state(session: &Session) -> CommandOutput {
    let value = match session.replay() {
        Some(replay) => json!({
            "active": true,
            "playing": replay.playing(),
            "time": replay.time(),
            "total": replay.total(),
            "strokes": replay.plan().steps().len(),
        }),
        None => json!({ "active": false }),
    };
    CommandOutput { value }
}

/// Change the running replay. With none running there is nothing to change, and the result
/// says so (`active` is false): a stray button press is not an error.
fn edit(
    session: &mut Session,
    _id: CommandId,
    change: impl FnOnce(&mut Replay),
) -> Result<CommandOutput, CommandError> {
    session.replay_edit(change);
    Ok(state(session))
}

/// `draw.ink_replay { enabled? }`: start the replay of the page shown, or end it; toggled when
/// `enabled` is left out. A replay starts playing from the first stroke. A page with no ink
/// has nothing to replay.
pub(super) fn ink_replay(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::DRAW_INK_REPLAY;
    let enabled = match args.get("enabled") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_bool()
                .ok_or_else(|| invalid(id, "enabled must be true or false"))?,
        ),
    };
    let running = session.replay().is_some();
    if enabled.unwrap_or(!running) {
        // Starting again starts over.
        if session.selection().page.is_none() {
            return Err(invalid(id, "open a page first"));
        }
        if !session.replay_start() {
            return Err(invalid(id, "this page has no ink to replay"));
        }
    } else {
        session.replay_close();
    }
    Ok(state(session))
}

/// `replay.play`: play, from the start when the replay is at its end.
pub(super) fn play(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    edit(session, ids::REPLAY_PLAY, |replay| {
        if replay.at_end() {
            replay.seek(0.0);
        }
        replay.playing = true;
    })
}

/// `replay.pause`: stop the clock where it is.
pub(super) fn pause(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    edit(session, ids::REPLAY_PAUSE, |replay| replay.playing = false)
}

/// `replay.rewind`: go back to the start and pause there.
pub(super) fn rewind(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    edit(session, ids::REPLAY_REWIND, |replay| {
        replay.seek(0.0);
        replay.playing = false;
    })
}

/// `replay.skip_back`: go to the start of the stroke being drawn, or of the one before it when
/// this one has only just begun. Playing or paused stays as it was.
pub(super) fn skip_back(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    edit(session, ids::REPLAY_SKIP_BACK, |replay| {
        let to = replay.plan.previous_start(replay.time);
        replay.seek(to);
    })
}

/// `replay.skip_forward`: go to the start of the next stroke; past the last one, to the end,
/// where the replay pauses.
pub(super) fn skip_forward(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    edit(session, ids::REPLAY_SKIP_FORWARD, |replay| {
        let to = replay.plan.next_start(replay.time);
        replay.seek(to);
        if replay.at_end() {
            replay.playing = false;
        }
    })
}

/// `replay.seek { time }`: go to `time` seconds. Playing or paused stays as it was, except
/// that the end pauses.
pub(super) fn seek(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::REPLAY_SEEK;
    let time = args
        .get("time")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .ok_or_else(|| invalid(id, "time must be a number of seconds"))?;
    edit(session, id, |replay| {
        replay.seek(time as f32);
        if replay.at_end() {
            replay.playing = false;
        }
    })
}

/// `replay.advance { seconds }`: let time pass, as the front end does once a frame while the
/// replay plays. Useful to drive a replay from a script.
pub(super) fn advance(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::REPLAY_ADVANCE;
    let seconds = args
        .get("seconds")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or_else(|| invalid(id, "seconds must be a number, 0 or more"))?;
    session.replay_advance(seconds as f32);
    Ok(state(session))
}

/// `replay.close`: end the replay and show the page as it is.
pub(super) fn close(
    session: &mut Session,
    _args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    session.replay_close();
    Ok(state(session))
}
