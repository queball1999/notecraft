//! Tests for shaping (kerning and ligatures) in the PDF export's text.

use super::fonts::{FaceSet, PdfFonts, Style};

fn set() -> FaceSet {
    FaceSet::new(&PdfFonts::builtin()).expect("fonts")
}

const PLAIN: Style = Style {
    bold: false,
    italic: false,
    mono: false,
};

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

/// Width of `text` in em with one glyph per character (no shaping).
fn unshaped(faces: &mut FaceSet, text: &str) -> f32 {
    text.chars().map(|c| faces.glyph(c, PLAIN).advance).sum()
}

#[test]
fn a_shaped_word_covers_every_character_once_and_in_order() {
    let mut faces = set();
    for word in [
        "office",
        "AVATAR",
        "Wave",
        "fifty-five",
        "a",
        "caf\u{e9}",
        "x",
    ] {
        let shaped = faces.shape(&chars(word), PLAIN);
        let mut next = 0;
        for s in &shaped {
            assert_eq!(s.chars.start, next, "{word}: gap before {s:?}");
            assert!(s.chars.end > s.chars.start, "{word}: empty {s:?}");
            next = s.chars.end;
        }
        assert_eq!(next, word.chars().count(), "{word}");
    }
}

#[test]
fn kerning_pulls_pairs_together() {
    let mut faces = set();
    // "AV", "AT", "TW", "WA": classic kerning pairs.
    let word = "AVATAR TWAIN";
    let shaped: f32 = faces
        .shape(&chars(word), PLAIN)
        .iter()
        .map(|s| s.glyph.advance)
        .sum();
    let plain = unshaped(&mut faces, word);
    assert!(
        shaped < plain - 0.01,
        "kerned {shaped} should be narrower than {plain}"
    );
}

#[test]
fn ligatures_make_one_glyph_for_several_characters() {
    let mut faces = set();
    let shaped = faces.shape(&chars("office"), PLAIN);
    let ranges: Vec<_> = shaped.iter().map(|s| s.chars.clone()).collect();
    assert!(
        shaped.iter().any(|s| s.chars.len() > 1),
        "no ligature in {ranges:?}"
    );
}

#[test]
fn code_is_never_shaped() {
    let mut faces = set();
    let code = Style {
        mono: true,
        ..PLAIN
    };
    let shaped = faces.shape(&chars("office AVAV"), code);
    assert_eq!(shaped.len(), "office AVAV".chars().count());
    assert!(shaped.iter().all(|s| s.chars.len() == 1));
}

#[test]
fn other_scripts_fall_back_to_one_glyph_per_character() {
    let mut faces = set();
    let word = "\u{5d0}\u{5d1}\u{5d2}";
    let shaped = faces.shape(&chars(word), PLAIN);
    assert_eq!(shaped.len(), 3);
    assert!(shaped.iter().all(|s| s.chars.len() == 1));
    assert!(faces.shape(&[], PLAIN).is_empty());
}
