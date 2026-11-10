#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The Draw with Touch command through the registry.

use serde_json::{json, Value};

use crate::cmd::Registry;
use crate::session::Session;

fn run(session: &mut Session, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, "draw.touch", args)
        .map(|out| out.value)
        .map_err(|err| err.code().to_owned())
}

#[test]
fn touch_drawing_is_off_until_turned_on_and_toggles() {
    let mut s = Session::new();
    assert!(!s.ink().draw_with_touch());
    assert_eq!(run(&mut s, Value::Null).unwrap()["enabled"], true);
    assert!(s.ink().draw_with_touch());
    assert_eq!(run(&mut s, json!({})).unwrap()["enabled"], false);
    assert!(!s.ink().draw_with_touch());
}

#[test]
fn enabled_sets_it_explicitly_and_a_bad_value_is_refused() {
    let mut s = Session::new();
    run(&mut s, json!({ "enabled": true })).unwrap();
    run(&mut s, json!({ "enabled": true })).unwrap();
    assert!(s.ink().draw_with_touch());
    run(&mut s, json!({ "enabled": false })).unwrap();
    assert!(!s.ink().draw_with_touch());
    assert!(run(&mut s, json!({ "enabled": "yes" })).is_err());
    assert!(!s.ink().draw_with_touch());
}

#[test]
fn the_saved_setting_can_be_restored_without_a_command() {
    let mut s = Session::new();
    s.set_draw_with_touch(true);
    assert!(s.ink().draw_with_touch());
    // It is a setting, not an edit: there is nothing to undo.
    assert!(!s.can_undo());
}
