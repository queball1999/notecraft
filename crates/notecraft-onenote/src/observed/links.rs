//! Text link targets (observed, docs/onenote-import.md section 13.4).
//!
//! A link in rich text keeps its target inside the text itself: the run starts with the
//! character U+FDDF, the word `HYPERLINK`, a space, and the target in double quotes, and the
//! display text follows the closing quote. The field code is not display text. Runs after it
//! that carry the Hyperlink character flag belong to the same link.

use crate::tree::TextRun;

/// The marker that opens an inline field code (observed).
pub const FIELD_MARK: char = '\u{FDDF}';
const KEYWORD: &str = "HYPERLINK \"";
/// Longest target kept.
pub const MAX_TARGET: usize = 4096;

/// Split `text` into the link target and the display text after it, when it starts with a
/// field code of the observed form.
pub fn split_field(text: &str) -> Option<(String, &str)> {
    let rest = text.strip_prefix(FIELD_MARK)?.strip_prefix(KEYWORD)?;
    let end = rest.find('"')?;
    let target = rest.get(..end)?;
    let tail = rest.get(end + 1..)?;
    if target.is_empty() || target.chars().count() > MAX_TARGET {
        return None;
    }
    Some((target.to_owned(), tail))
}

/// Move the field codes out of the runs: the display text stays, the target goes to
/// `format.link` of that run and of the hyperlink runs that follow it. Returns how many links
/// were found.
pub fn apply(runs: &mut Vec<TextRun>) -> usize {
    let mut found = 0;
    let mut current: Option<String> = None;
    for run in runs.iter_mut() {
        let mut here = false;
        if let Some((target, tail)) = split_field(&run.text) {
            run.text = tail.to_owned();
            current = Some(target);
            found += 1;
            here = true;
        } else if !run.format.hyperlink {
            current = None;
        }
        if here || run.format.hyperlink {
            run.format.link = current.clone();
        }
    }
    // A field code that stood alone in its run (observed: it is a hidden run of its own) is
    // not text; the run goes away with it.
    runs.retain(|r| !(r.text.is_empty() && r.format.hidden && r.format.link.is_some()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_observed_form() {
        let t = format!("{FIELD_MARK}HYPERLINK \"https://example.org/a\"shown");
        let (target, tail) = split_field(&t).unwrap();
        assert_eq!(target, "https://example.org/a");
        assert_eq!(tail, "shown");
        assert!(split_field("plain").is_none());
        assert!(split_field(&format!("{FIELD_MARK}HYPERLINK \"open")).is_none());
        assert!(split_field(&format!("{FIELD_MARK}HYPERLINK \"\"x")).is_none());
    }
}
