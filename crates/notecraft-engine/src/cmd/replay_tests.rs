#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Ink Replay through the command registry: starting and ending, the clock, the transport
//! commands, and that a replay changes nothing on the page. Time is driven by
//! `replay.advance`, so every moment is the same on every run.

use notecraft_model::{Notebook, PageRef, Section, SectionNode};
use serde_json::{json, Value};

use crate::cmd::Registry;
use crate::session::Session;

fn with_page() -> Session {
    let section = Section {
        id: "s1".into(),
        name: "Notes".into(),
        color: 0,
        pages: vec![PageRef::new("p1", "One", 0), PageRef::new("p2", "Two", 0)],
    };
    let notebook = Notebook {
        id: "nb".into(),
        name: "Notebook".into(),
        color: 0,
        sections: vec![SectionNode::Section(section)],
    };
    let mut session = Session::new();
    session.open_notebook(notebook);
    session
}

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|out| out.value)
        .map_err(|err| err.code().to_owned())
}

fn ok(session: &mut Session, id: &str, args: Value) -> Value {
    run(session, id, args).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A horizontal stroke of `length` units at height `y`: it takes length / 400 seconds.
fn stroke(session: &mut Session, y: f32, length: f32) {
    ok(
        session,
        "ink.add_stroke",
        json!({ "points": [[0, y, 1], [length / 2.0, y, 1], [length, y, 1]] }),
    );
}

/// A page with three strokes of 1, 0.5, and 2 seconds: they start at 0, 1.25, and 2.0.
fn three(s: &mut Session) {
    stroke(s, 10.0, 400.0);
    stroke(s, 60.0, 200.0);
    stroke(s, 110.0, 800.0);
}

fn state(session: &Session) -> (bool, f32) {
    let replay = session.replay().expect("a replay is running");
    (replay.playing(), replay.time())
}

#[test]
fn a_page_with_no_ink_has_nothing_to_replay() {
    let mut s = with_page();
    let err = run(&mut s, "draw.ink_replay", Value::Null).unwrap_err();
    assert_eq!(err, "invalid_args");
    assert!(s.replay().is_none());
    // The transport buttons do nothing when no replay is running, and say so.
    for id in [
        "replay.play",
        "replay.pause",
        "replay.rewind",
        "replay.skip_back",
        "replay.skip_forward",
        "replay.close",
    ] {
        assert_eq!(ok(&mut s, id, Value::Null)["active"], false, "{id}");
    }
    let advance = ok(&mut s, "replay.advance", json!({ "seconds": 1 }));
    assert_eq!(advance["active"], false);
    assert_eq!(
        ok(&mut s, "replay.seek", json!({ "time": 1 }))["active"],
        false
    );
}

#[test]
fn a_replay_starts_playing_from_the_first_stroke_and_toggles_off() {
    let mut s = with_page();
    three(&mut s);
    let out = ok(&mut s, "draw.ink_replay", Value::Null);
    assert_eq!(out["active"], true);
    assert_eq!(out["playing"], true);
    assert_eq!(out["time"], 0.0);
    assert_eq!(out["strokes"], 3);
    // 1 + 0.25 + 0.5 + 0.25 + 2.
    assert_eq!(out["total"], 4.0);
    assert_eq!(ok(&mut s, "draw.ink_replay", Value::Null)["active"], false);
    assert!(s.replay().is_none());
    // `enabled` starts over.
    ok(&mut s, "draw.ink_replay", json!({ "enabled": true }));
    ok(&mut s, "replay.advance", json!({ "seconds": 0.5 }));
    ok(&mut s, "draw.ink_replay", json!({ "enabled": true }));
    assert_eq!(state(&s), (true, 0.0));
    ok(&mut s, "draw.ink_replay", json!({ "enabled": false }));
    assert!(s.replay().is_none());
}

#[test]
fn the_clock_runs_only_while_playing_and_stops_at_the_end() {
    let mut s = with_page();
    three(&mut s);
    ok(&mut s, "draw.ink_replay", Value::Null);
    ok(&mut s, "replay.advance", json!({ "seconds": 0.75 }));
    assert_eq!(state(&s), (true, 0.75));
    ok(&mut s, "replay.pause", Value::Null);
    ok(&mut s, "replay.advance", json!({ "seconds": 1.0 }));
    assert_eq!(state(&s), (false, 0.75));
    ok(&mut s, "replay.play", Value::Null);
    assert_eq!(state(&s), (true, 0.75));
    ok(&mut s, "replay.advance", json!({ "seconds": 100.0 }));
    // Done: at the end, paused.
    assert_eq!(state(&s), (false, 4.0));
    // Play at the end starts over.
    ok(&mut s, "replay.play", Value::Null);
    assert_eq!(state(&s), (true, 0.0));
    // Negative and non-numeric time is refused.
    assert!(run(&mut s, "replay.advance", json!({ "seconds": -1 })).is_err());
    assert!(run(&mut s, "replay.advance", json!({ "seconds": "soon" })).is_err());
}

#[test]
fn rewind_and_the_skips_move_between_stroke_starts() {
    let mut s = with_page();
    three(&mut s);
    ok(&mut s, "draw.ink_replay", Value::Null);
    ok(&mut s, "replay.skip_forward", Value::Null);
    assert_eq!(state(&s), (true, 1.25));
    ok(&mut s, "replay.skip_forward", Value::Null);
    assert_eq!(state(&s), (true, 2.0));
    // Late in the third stroke, a skip back goes to its start; at its start, to the one before.
    ok(&mut s, "replay.advance", json!({ "seconds": 1.0 }));
    ok(&mut s, "replay.skip_back", Value::Null);
    assert_eq!(state(&s), (true, 2.0));
    ok(&mut s, "replay.advance", json!({ "seconds": 0.2 }));
    ok(&mut s, "replay.skip_back", Value::Null);
    assert_eq!(state(&s), (true, 1.25));
    // Past the last stroke the replay ends and pauses.
    ok(&mut s, "replay.skip_forward", Value::Null);
    ok(&mut s, "replay.skip_forward", Value::Null);
    assert_eq!(state(&s), (false, 4.0));
    ok(&mut s, "replay.rewind", Value::Null);
    assert_eq!(state(&s), (false, 0.0));
    // Seeking is clamped, and a pause stays a pause.
    ok(&mut s, "replay.seek", json!({ "time": 1.5 }));
    assert_eq!(state(&s), (false, 1.5));
    ok(&mut s, "replay.seek", json!({ "time": -5 }));
    assert_eq!(state(&s), (false, 0.0));
    ok(&mut s, "replay.seek", json!({ "time": 99 }));
    assert_eq!(state(&s), (false, 4.0));
    assert!(run(&mut s, "replay.seek", Value::Null).is_err());
}

#[test]
fn the_strokes_to_draw_follow_the_time_in_drawing_order() {
    let mut s = with_page();
    three(&mut s);
    assert!(s.replay_strokes().is_none());
    ok(&mut s, "draw.ink_replay", Value::Null);
    // At the start only the first stroke has begun, with nothing drawn yet.
    let at = s.replay_strokes().unwrap();
    assert_eq!(at.len(), 1);
    assert_eq!(at[0].id, "s1");
    // Half a second: half of the 400-unit first stroke.
    ok(&mut s, "replay.advance", json!({ "seconds": 0.5 }));
    let at = s.replay_strokes().unwrap();
    assert_eq!(at.len(), 1);
    let end = at[0].points.last().unwrap();
    assert!((end.x - 200.0).abs() < 0.01, "{end:?}");
    // In the gap after the first stroke: the first is whole, the second has not begun.
    ok(&mut s, "replay.advance", json!({ "seconds": 0.6 }));
    let at = s.replay_strokes().unwrap();
    assert_eq!(at.len(), 1);
    assert_eq!(at[0].points.last().unwrap().x, 400.0);
    // 1.25 + 0.25: the second stroke is halfway.
    ok(&mut s, "replay.advance", json!({ "seconds": 0.4 }));
    let at = s.replay_strokes().unwrap();
    assert_eq!(
        at.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
        ["s1", "s2"]
    );
    assert!((at[1].points.last().unwrap().x - 100.0).abs() < 0.01);
    // At the end the page's own strokes are all there.
    ok(&mut s, "replay.seek", json!({ "time": 4.0 }));
    let at = s.replay_strokes().unwrap();
    assert_eq!(at.as_slice(), s.current_ink().unwrap().strokes());
}

#[test]
fn replay_changes_nothing_on_the_page_and_is_not_an_undo_step() {
    let mut s = with_page();
    three(&mut s);
    let before = s.current_ink().unwrap().strokes().to_vec();
    let dirty = s.is_page_dirty("p1");
    let revision = s.page_text("p1").map(str::to_owned);
    ok(&mut s, "draw.ink_replay", Value::Null);
    ok(&mut s, "replay.advance", json!({ "seconds": 1.0 }));
    ok(&mut s, "replay.skip_forward", Value::Null);
    ok(&mut s, "replay.close", Value::Null);
    assert_eq!(s.is_page_dirty("p1"), dirty);
    assert_eq!(s.page_text("p1").map(str::to_owned), revision);
    assert_eq!(s.current_ink().unwrap().strokes(), before.as_slice());
    // The last undo step is still the last stroke.
    assert_eq!(ok(&mut s, "edit.undo", Value::Null)["label"], "Ink stroke");
}

#[test]
fn leaving_the_page_ends_the_replay() {
    let mut s = with_page();
    three(&mut s);
    ok(&mut s, "draw.ink_replay", Value::Null);
    ok(&mut s, "nav.page.select", json!({ "id": "p2" }));
    assert!(s.replay().is_none());
    assert!(s.replay_strokes().is_none());
    s.end_stale_replay();
    ok(&mut s, "nav.page.select", json!({ "id": "p1" }));
    assert!(s.replay().is_none(), "a replay of another page is dropped");
}

#[test]
fn the_speed_scales_the_clock_and_is_kept_between_replays() {
    let mut s = with_page();
    three(&mut s);
    let out = ok(&mut s, "draw.ink_replay", Value::Null);
    assert_eq!(out["speed"], 1.0);
    let out = ok(&mut s, "replay.speed", json!({ "speed": 2 }));
    assert_eq!(
        (out["speed"].as_f64(), out["time"].as_f64()),
        (Some(2.0), Some(0.0))
    );
    ok(&mut s, "replay.advance", json!({ "seconds": 0.5 }));
    assert_eq!(state(&s), (true, 1.0));
    // Half speed: half a second of the clock is a quarter of a second of drawing.
    ok(&mut s, "replay.speed", json!({ "speed": 0.5 }));
    ok(&mut s, "replay.advance", json!({ "seconds": 0.5 }));
    assert_eq!(state(&s), (true, 1.25));
    // Four times as fast reaches the end and stops there.
    ok(&mut s, "replay.speed", json!({ "speed": 4 }));
    ok(&mut s, "replay.advance", json!({ "seconds": 1.0 }));
    assert_eq!(state(&s), (false, 4.0));
    // Changing the speed leaves the time and the pause alone.
    ok(&mut s, "replay.speed", json!({ "speed": 1 }));
    assert_eq!(state(&s), (false, 4.0));
    // The speed is kept for the next replay, and can be given when starting.
    ok(&mut s, "replay.speed", json!({ "speed": 2 }));
    ok(&mut s, "draw.ink_replay", json!({ "enabled": false }));
    let out = ok(&mut s, "draw.ink_replay", json!({ "enabled": true }));
    assert_eq!(out["speed"], 2.0);
    let out = ok(
        &mut s,
        "draw.ink_replay",
        json!({ "enabled": true, "speed": 0.5 }),
    );
    assert_eq!(out["speed"], 0.5);
    ok(&mut s, "replay.pause", Value::Null);
    let out = ok(&mut s, "replay.play", json!({ "speed": 4 }));
    assert_eq!(
        (out["speed"].as_f64(), out["playing"].as_bool()),
        (Some(4.0), Some(true))
    );
}

#[test]
fn a_speed_out_of_range_is_kept_in_range_and_a_wrong_one_is_refused() {
    let mut s = with_page();
    three(&mut s);
    ok(&mut s, "draw.ink_replay", Value::Null);
    assert_eq!(
        ok(&mut s, "replay.speed", json!({ "speed": 100 }))["speed"],
        8.0
    );
    assert_eq!(
        ok(&mut s, "replay.speed", json!({ "speed": 0 }))["speed"],
        0.25
    );
    assert_eq!(
        ok(&mut s, "replay.speed", json!({ "speed": -3 }))["speed"],
        0.25
    );
    assert!(run(&mut s, "replay.speed", Value::Null).is_err());
    assert!(run(&mut s, "replay.speed", json!({ "speed": "fast" })).is_err());
    assert!(run(&mut s, "replay.play", json!({ "speed": "fast" })).is_err());
    assert!(run(&mut s, "draw.ink_replay", json!({ "speed": true })).is_err());
    // With no replay running the speed is still remembered and nothing fails.
    ok(&mut s, "replay.close", Value::Null);
    assert_eq!(
        ok(&mut s, "replay.speed", json!({ "speed": 2 }))["active"],
        false
    );
    assert_eq!(ok(&mut s, "draw.ink_replay", Value::Null)["speed"], 2.0);
}

#[test]
fn replay_from_a_stroke_starts_as_that_stroke_begins() {
    let mut s = with_page();
    three(&mut s);
    let out = ok(&mut s, "draw.ink_replay", json!({ "from": "s2" }));
    assert_eq!(
        (out["playing"].as_bool(), out["time"].as_f64()),
        (Some(true), Some(1.25))
    );
    // The first stroke is whole, the second has just begun.
    let at = s.replay_strokes().unwrap();
    assert_eq!(at.len(), 2);
    assert_eq!(at[0].points.last().unwrap().x, 400.0);
    let out = ok(
        &mut s,
        "draw.ink_replay",
        json!({ "enabled": true, "from": "s3" }),
    );
    assert_eq!(out["time"], 2.0);
    // An id the page does not have starts at the beginning.
    let out = ok(
        &mut s,
        "draw.ink_replay",
        json!({ "enabled": true, "from": "nope" }),
    );
    assert_eq!(out["time"], 0.0);
    assert!(run(
        &mut s,
        "draw.ink_replay",
        json!({ "enabled": true, "from": 4 })
    )
    .is_err());
}
