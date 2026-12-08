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

/// An `onenote:` link to a page or a section (observed, docs/onenote-write.md section 24.1).
///
/// The shape OneNote makes: `onenote:<section file>#<page title>&section-id={GUID}&page-id={GUID}&end`
/// for a page and `onenote:<section file>#section-id={GUID}&end` for a section. The file name
/// and the title are percent-encoded (a slash in a title is written as a backslash); the ids
/// are the GUIDs of the section file and of the page, in braces. OneNote adds `&base-path=` and
/// the address of the notebook when the notebook is on a server; a notebook that is only a
/// folder has none, so none is written.
pub fn onenote_target(
    section_file: &str,
    page_title: Option<&str>,
    section_guid: &str,
    page_guid: Option<&str>,
) -> String {
    let mut out = format!("onenote:{}#", encode_part(section_file));
    if let (Some(title), Some(_)) = (page_title, page_guid) {
        out.push_str(&encode_part(title));
        out.push('&');
    }
    out.push_str("section-id=");
    out.push_str(&braced(section_guid));
    if let Some(p) = page_guid {
        out.push_str("&page-id=");
        out.push_str(&braced(p));
    }
    out.push_str("&end");
    out
}

fn braced(guid: &str) -> String {
    let t = guid.trim().trim_start_matches('{').trim_end_matches('}');
    format!("{{{}}}", t.to_ascii_uppercase())
}

/// Percent-encode the file or title part of an `onenote:` link: everything but ASCII letters,
/// digits, and `-_.~`; a slash becomes a backslash (observed in a title with slashes).
fn encode_part(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'/' => out.push('\\'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(b));
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The parts of an `onenote:` link that name a section or a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OneNoteTarget {
    /// The section file as written (decoded).
    pub file: Option<String>,
    /// The page title as written (decoded, backslashes read as slashes).
    pub title: Option<String>,
    /// `section-id`, lowercase hex without braces or dashes.
    pub section_id: Option<String>,
    /// `page-id`, in the same form.
    pub page_id: Option<String>,
    /// `object-id`, in the same form.
    pub object_id: Option<String>,
}

/// Read an `onenote:` link. `None` when `url` is not one.
pub fn parse_onenote(url: &str) -> Option<OneNoteTarget> {
    let url = url.trim();
    let head = url.get(..8)?;
    if !head.eq_ignore_ascii_case("onenote:") {
        return None;
    }
    let rest = url.get(8..)?;
    let (before, after) = rest.split_once('#').unwrap_or((rest, ""));
    let mut out = OneNoteTarget::default();
    let file = before.rsplit(['/', '\\']).next().unwrap_or("");
    if !file.is_empty() {
        out.file = Some(decode_part(file));
    }
    for (i, piece) in after.split('&').enumerate() {
        if let Some(v) = piece.strip_prefix("section-id=") {
            out.section_id = norm_guid(v);
        } else if let Some(v) = piece.strip_prefix("page-id=") {
            out.page_id = norm_guid(v);
        } else if let Some(v) = piece.strip_prefix("object-id=") {
            out.object_id = norm_guid(v);
        } else if i == 0 && !piece.is_empty() && piece != "end" {
            out.title = Some(decode_part(piece).replace('\\', "/"));
        }
    }
    Some(out)
}

fn norm_guid(v: &str) -> Option<String> {
    let hex: String = v
        .chars()
        .filter(|c| !matches!(c, '{' | '}' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hex)
}

fn decode_part(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = bytes
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok());
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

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
    fn page_and_section_targets_have_the_observed_shape() {
        let page = onenote_target(
            "Work Notes.one",
            Some("Plan 07/24"),
            "{7CCCFC5C-B835-4D21-990A-D93DB6DFB547}",
            Some("e0d314f2-d7c3-495c-b090-18c8ae796ddc"),
        );
        assert_eq!(
            page,
            "onenote:Work%20Notes.one#Plan%2007\\24&section-id={7CCCFC5C-B835-4D21-990A-D93DB6DFB547}&page-id={E0D314F2-D7C3-495C-B090-18C8AE796DDC}&end"
        );
        let t = parse_onenote(&page).unwrap();
        assert_eq!(t.file.as_deref(), Some("Work Notes.one"));
        assert_eq!(t.title.as_deref(), Some("Plan 07/24"));
        assert_eq!(
            t.page_id.as_deref(),
            Some("e0d314f2d7c3495cb09018c8ae796ddc")
        );
        let sec = onenote_target("A.one", None, "7CCCFC5C-B835-4D21-990A-D93DB6DFB547", None);
        assert_eq!(
            sec,
            "onenote:A.one#section-id={7CCCFC5C-B835-4D21-990A-D93DB6DFB547}&end"
        );
        let t = parse_onenote(&sec).unwrap();
        assert!(t.page_id.is_none() && t.title.is_none() && t.section_id.is_some());
        assert!(parse_onenote("https://example.org").is_none());
    }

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
