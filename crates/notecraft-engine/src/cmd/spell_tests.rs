//! Tests for the spell checking commands and lookups (PR 3.4).

use serde_json::{json, Value};

use super::*;
use crate::undo::tests::session_with_pages;

const PAGE: &str = "p1";

fn session(text: &str) -> Session {
    let mut session = session_with_pages();
    session.set_page_source(PAGE, text);
    session
}

fn run(session: &mut Session, id: &str, args: Value) -> Value {
    match Registry::builtin().run(session, id, args) {
        Ok(out) => out.value,
        Err(err) => panic!("{id} failed: {err}"),
    }
}

fn text(session: &Session) -> String {
    session.page_text(PAGE).unwrap_or_default().to_owned()
}

#[test]
fn checking_is_on_by_default_and_the_command_toggles_it() {
    let mut s = session("hello");
    assert!(s.spelling_enabled());
    let out = run(&mut s, "review.spelling", json!({}));
    assert_eq!(out["enabled"], false);
    assert!(!s.spelling_enabled());
    run(&mut s, "review.spelling", json!({ "enabled": true }));
    assert!(s.spelling_enabled());
    assert!(Registry::builtin()
        .run(&mut s, "review.spelling", json!({ "enabled": "yes" }))
        .is_err());
}

#[test]
fn a_misspelling_is_found_with_suggestions_and_checking_off_finds_none() {
    let mut s = session("The cat sat on teh mat.\n\n`code qwzx` and qwzx.");
    let at = text(&s).find("teh").expect("teh") + 1;
    let hit = s.misspelling_at(at).expect("a misspelling");
    assert_eq!(hit.word, "teh");
    assert_eq!(&text(&s)[hit.range.clone()], "teh");
    assert_eq!(hit.suggestions.first().map(String::as_str), Some("the"));
    // A right word, and a word in code, are not misspellings.
    assert!(s
        .misspelling_at(text(&s).find("cat").expect("cat"))
        .is_none());
    assert!(s
        .misspelling_at(text(&s).find("code").expect("code"))
        .is_none());
    run(&mut s, "review.spelling", json!({ "enabled": false }));
    assert!(s.misspelling_at(at).is_none());
}

#[test]
fn replace_swaps_the_word_in_one_undo_step() {
    let mut s = session("The cat sat on teh mat.\n");
    let at = text(&s).find("teh").expect("teh") + 1;
    let out = run(
        &mut s,
        "spell.replace",
        json!({ "at": at, "replacement": "the" }),
    );
    assert_eq!(out["applied"], true);
    assert_eq!(text(&s), "The cat sat on the mat.\n");
    assert_eq!(s.text_cursor().map(|c| c.head), Some(at - 1 + 3));
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(text(&s), "The cat sat on teh mat.\n");
    run(&mut s, "edit.redo", Value::Null);
    assert_eq!(text(&s), "The cat sat on the mat.\n");
}

#[test]
fn replace_checks_its_arguments_and_needs_a_word() {
    let mut s = session("The cat sat\n");
    for bad in [
        json!({ "replacement": "x" }),
        json!({ "at": 1 }),
        json!({ "at": 1, "replacement": "" }),
        json!({ "at": 1, "replacement": "two\nlines" }),
        json!({ "at": -1, "replacement": "x" }),
    ] {
        assert!(Registry::builtin()
            .run(&mut s, "spell.replace", bad)
            .is_err());
    }
    // Nothing is at that offset.
    let out = run(
        &mut s,
        "spell.replace",
        json!({ "at": 500, "replacement": "xy" }),
    );
    assert_eq!(out["applied"], false);
    assert_eq!(text(&s), "The cat sat\n");
}

#[test]
fn ignore_and_add_stop_the_flagging() {
    let mut s = session("a zorbulonx and a quuxify\n");
    let word = |s: &Session, w: &str| s.misspelling_at(text(s).find(w).expect("word"));
    assert!(word(&s, "zorbulonx").is_some());
    let rev = s.speller_revision();
    run(&mut s, "spell.ignore", json!({ "word": "zorbulonx" }));
    assert!(word(&s, "zorbulonx").is_none());
    assert!(s.speller_revision() > rev);
    // Ignoring does not touch the saved dictionary.
    assert_eq!(s.user_dictionary_revision(), 0);
    run(&mut s, "spell.add", json!({ "word": "Quuxify" }));
    assert!(word(&s, "quuxify").is_none());
    assert_eq!(s.user_words(), ["quuxify"]);
    assert_eq!(s.user_dictionary_revision(), 1);
    // Adding it again changes nothing.
    let out = run(&mut s, "spell.add", json!({ "word": "quuxify" }));
    assert_eq!(out["applied"], false);
    assert_eq!(s.user_dictionary_revision(), 1);
    for bad in [json!({}), json!({ "word": "" }), json!({ "word": 3 })] {
        assert!(Registry::builtin().run(&mut s, "spell.add", bad).is_err());
    }
}

#[test]
fn the_user_dictionary_restores_without_counting_as_a_change() {
    let mut s = session("a quuxify\n");
    s.set_user_words(["quuxify", "zorbulonx"]);
    assert_eq!(s.user_dictionary_revision(), 0);
    assert!(s
        .misspelling_at(text(&s).find("quuxify").expect("w"))
        .is_none());
}
