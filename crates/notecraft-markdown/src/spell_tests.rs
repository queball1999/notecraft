//! Tests for the spell checker (PR 3.4).

use crate::spell::*;

fn bad(text: &str) -> Vec<String> {
    let speller = Speller::new();
    misspellings(&speller, text, false)
        .into_iter()
        .map(|r| text[r].to_owned())
        .collect()
}

fn bad_md(text: &str) -> Vec<String> {
    let speller = Speller::new();
    misspellings(&speller, text, true)
        .into_iter()
        .map(|r| text[r].to_owned())
        .collect()
}

#[test]
fn the_bundled_list_is_loaded() {
    assert!(dictionary_len() > 100_000);
}

#[test]
fn common_words_are_right_and_typos_are_flagged() {
    assert!(bad("The quick brown fox jumps over the lazy dog.").is_empty());
    assert_eq!(bad("Teh quick brwon fox"), ["Teh", "brwon"]);
    assert_eq!(bad("I recieve notebooks"), ["recieve"]);
    // American spellings are right.
    assert!(bad("color organize center").is_empty());
    assert_eq!(bad("colour"), ["colour"]);
}

#[test]
fn contractions_and_possessives_are_right() {
    assert!(bad("don't can't won't it's that's we'll they're I've she'd I'm").is_empty());
    assert!(bad("the dog's bone and the notebook\u{2019}s page").is_empty());
    assert_eq!(bad("dont"), ["dont"]);
    assert_eq!(bad("xyzzy's"), ["xyzzy's"]);
}

#[test]
fn words_that_are_not_judged_are_left_alone() {
    let text = "NASA iPhone McDonald x a I h2o 3rd snake_case caf\u{e9} na\u{ef}ve";
    assert!(bad(text).is_empty(), "{:?}", bad(text));
    assert!(bad("a verylongwordthatgoesonandonandonandonandonandonandonandon").is_empty());
}

#[test]
fn a_capitalized_word_is_only_checked_at_the_start_of_a_sentence() {
    // A name in the middle of a sentence is not flagged; the same word at the start is.
    assert!(bad("We asked Zorbulon about it").is_empty());
    assert_eq!(bad("Zorbulon asked us"), ["Zorbulon"]);
    assert_eq!(bad("It ended. Zorbulon left"), ["Zorbulon"]);
    assert!(bad("Hello there").is_empty());
}

#[test]
fn addresses_paths_and_identifiers_are_not_words() {
    let text =
        "see example.com or foo@bar.org and /usr/lib/qwzx plus C:\\temp\\qwzx file.qwzx x_qwzx";
    assert!(bad(text).is_empty(), "{:?}", bad(text));
    assert!(bad("https://example.com/qwzx?a=qwzx www.qwzx.org mailto:qwzx@x.org").is_empty());
}

#[test]
fn user_words_and_ignored_words_are_right() {
    let mut speller = Speller::new();
    assert!(!speller.is_correct("notecraftz", false));
    assert!(speller.add_word("NoteCraftz"));
    assert!(!speller.add_word("notecraftz"));
    assert!(speller.is_correct("notecraftz", false));
    assert!(speller.is_correct("Notecraftz", true));
    assert!(!speller.is_correct("zzyzx", false));
    assert!(speller.ignore_word("zzyzx"));
    assert!(speller.is_correct("zzyzx", false));
    assert_eq!(speller.user_words().collect::<Vec<_>>(), ["notecraftz"]);
    assert!(speller.remove_word("notecraftz"));
    assert!(!speller.is_correct("notecraftz", false));
    // Things that are not words never get in.
    assert!(!speller.add_word("a1"));
    assert!(!speller.add_word(""));
    speller.set_user_words(["alpha", "b", "gam ma", "delta1", "epsilonz"]);
    assert_eq!(
        speller.user_words().collect::<Vec<_>>(),
        ["alpha", "epsilonz"]
    );
}

#[test]
fn the_user_dictionary_is_bounded() {
    let mut speller = Speller::new();
    let words: Vec<String> = (0..MAX_USER_WORDS + 50)
        .map(|n| {
            let letters: String = n
                .to_string()
                .bytes()
                .map(|d| char::from(b'a' + (d - b'0')))
                .collect();
            format!("zz{letters}")
        })
        .collect();
    speller.set_user_words(&words);
    assert_eq!(speller.user_words().count(), MAX_USER_WORDS);
    assert!(!speller.add_word("anotherzzword"));
}

#[test]
fn suggestions_fix_common_typos() {
    let speller = Speller::new();
    let first = |word: &str| speller.suggestions(word).into_iter().next();
    assert_eq!(first("teh").as_deref(), Some("the"));
    assert_eq!(first("recieve").as_deref(), Some("receive"));
    assert_eq!(first("brwon").as_deref(), Some("brown"));
    assert_eq!(first("Teh").as_deref(), Some("The"));
    assert!(speller
        .suggestions("recieve")
        .contains(&"receive".to_owned()));
    assert!(speller.suggestions("alot").contains(&"a lot".to_owned()));
    assert!(speller
        .suggestions("notebok")
        .contains(&"notebook".to_owned()));
    assert!(speller
        .suggestions("accomodate")
        .contains(&"accommodate".to_owned()));
    assert!(speller.suggestions("zzzzzzzzzzzzzzzzzzzzzzzz").is_empty());
    assert!(speller.suggestions("x").is_empty());
    assert!(speller.suggestions("caf\u{e9}").is_empty());
    assert!(speller.suggestions("teh").len() <= MAX_SUGGESTIONS);
}

#[test]
fn suggestions_include_user_words() {
    let mut speller = Speller::new();
    speller.add_word("notecraft");
    assert!(speller
        .suggestions("notecrft")
        .contains(&"notecraft".to_owned()));
}

#[test]
fn markdown_code_links_tags_and_equations_are_skipped() {
    let text = "\
# Heading wiht typo

A `qwzx code` span, a [qwzx link](https://qwzx.example/qwzx) and ![qwzx pic](qwzx.png).
A [[Qwzx Page|qwzx]] link, <span style=\"color:#FF0000\">qwzx red</span> text,
<!-- qwzx comment --> and an equation $qwzx + x^2$ or $$qwzx$$ here.
#qwzxtag is a tag. <https://qwzx.example> done.

```
qwzx fenced code
```

- [ ] qwzx task
- real mistkae
";
    // Text between tags still counts: only the tags themselves are left out.
    assert_eq!(bad_md(text), ["wiht", "qwzx", "qwzx", "mistkae"]);
}

#[test]
fn markdown_exclusions_one_at_a_time() {
    assert!(bad_md("`qwzx` and ``a `qwzx` b``").is_empty());
    assert!(bad_md("[qwzx](http://x.org) and [qwzx][ref]").is_empty());
    assert!(bad_md("![qwzx](pic.png)").is_empty());
    assert!(bad_md("[[Qwzx]] and [[Qwzx|qwzx]]").is_empty());
    assert!(bad_md("<b>qwzx</b>").iter().all(|w| w == "qwzx"));
    assert_eq!(bad_md("<b>qwzx</b>"), ["qwzx"]);
    assert!(bad_md("<!-- qwzx -->").is_empty());
    assert!(bad_md("$qwzx$ and $$qwzx\nqwzx$$").is_empty());
    assert!(bad_md("#qwzx and (#qwzx)").is_empty());
    assert!(bad_md("```rust\nqwzx\n```\nfine").is_empty());
    assert!(bad_md("~~~\nqwzx\n~~~").is_empty());
    assert_eq!(bad_md("\\*qwzx*"), ["qwzx"]);
    assert_eq!(bad_md("text qwzx"), ["qwzx"]);
}

#[test]
fn an_unclosed_construct_does_not_hide_the_rest() {
    assert_eq!(bad_md("an `unclosed qwzx"), ["qwzx"]);
    assert_eq!(bad_md("an [unclosed qwzx"), ["qwzx"]);
    assert_eq!(bad_md("a $5 and then qwzx"), ["qwzx"]);
    assert_eq!(bad_md("a < b and qwzx"), ["qwzx"]);
}

#[test]
fn table_rows_and_list_markers_are_handled() {
    assert_eq!(
        bad_md("| Name | Count |\n| --- | --- |\n| Aplle | 3 |"),
        ["Aplle"]
    );
    assert_eq!(bad_md("1. first qwzx\n2) second"), ["qwzx"]);
    assert_eq!(bad_md("> quoted qwzx"), ["qwzx"]);
}

#[test]
fn word_at_finds_the_word_around_an_offset() {
    let text = "Some `code` and a typpo here\n\nNext one";
    let at = text.find("typpo").expect("typpo") + 2;
    let word = word_at(text, at).expect("word");
    assert_eq!(&text[word.range], "typpo");
    // Just after the last letter still counts.
    let end = text.find("typpo").expect("typpo") + 5;
    assert!(word_at(text, end).is_some());
    // In code, or between words, there is none.
    assert!(word_at(text, text.find("code").expect("code") + 1).is_none());
    assert!(word_at(text, 10_000).is_none());
}

#[test]
fn scanning_is_bounded_and_never_panics() {
    let big = "word ".repeat(MAX_WORDS);
    assert!(scan_text(&big).len() <= MAX_WORDS);
    assert!(scan_markdown(&big).len() <= MAX_WORDS);
    let hostile = "[".repeat(5000) + &"`".repeat(5000) + &"<".repeat(5000) + &"$".repeat(5000);
    let _ = scan_markdown(&hostile);
    let _ = scan_text(&hostile);
    let _ = scan_markdown("\u{301}\u{1F600}word\u{200B}word");
    let _ = scan_markdown("[a](");
    let _ = scan_markdown("![");
    let _ = scan_markdown("<");
    let _ = scan_markdown("```");
    let _ = word_at("", 0);
    let _ = word_at("\u{1F600}", 2);
}
