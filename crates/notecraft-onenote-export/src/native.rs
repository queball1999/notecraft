//! Text-level helpers for the markdown constructs OneNote has no form for, written as the look a
//! OneNote user would make instead (docs/onenote-write.md section 22): footnote definitions and
//! definition lists. NoteCraft's markdown parser has neither, so both are found in the page text.

/// Longest footnote label read.
const MAX_LABEL: usize = 64;
/// Most footnote definitions read from one page.
const MAX_DEFS: usize = 1_000;

/// One footnote definition: `[^label]: text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FootnoteDef {
    pub label: String,
    pub text: String,
}

/// `[^label]: rest` at the start of `line` (up to three spaces of indent).
fn def_start(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let body = t.strip_prefix("[^")?;
    let end = body.find(']')?;
    let label = body.get(..end)?;
    if label.is_empty()
        || label.len() > MAX_LABEL
        || label.chars().any(|c| c.is_whitespace() || c == '[')
    {
        return None;
    }
    let rest = body.get(end + 1..)?.strip_prefix(':')?;
    Some((label, rest.trim()))
}

fn is_fence(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

/// Take the footnote definitions out of the page text. Returns the text with each definition
/// (and its indented continuation lines) replaced by blank lines, and the definitions in
/// the order written. Code fences and the frontmatter are left alone.
pub(crate) fn extract_footnotes(source: &str) -> (String, Vec<FootnoteDef>) {
    let mut defs: Vec<FootnoteDef> = Vec::new();
    let mut out = String::with_capacity(source.len());
    let mut fence = false;
    let mut front = source.starts_with("---\n") || source.starts_with("---\r\n");
    let mut open: Option<usize> = None;
    let mut first = true;
    for line in source.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if front {
            if !first && bare == "---" {
                front = false;
            }
            first = false;
            out.push_str(line);
            continue;
        }
        first = false;
        if is_fence(bare) {
            fence = !fence;
            open = None;
            out.push_str(line);
            continue;
        }
        if fence {
            out.push_str(line);
            continue;
        }
        if let Some((label, rest)) = def_start(bare) {
            if defs.len() < MAX_DEFS && !defs.iter().any(|d| d.label == label) {
                defs.push(FootnoteDef {
                    label: label.to_owned(),
                    text: rest.to_owned(),
                });
                open = Some(defs.len() - 1);
                out.push('\n');
                continue;
            }
        }
        if let Some(i) = open {
            let indented = bare.starts_with("  ") || bare.starts_with('\t');
            if indented {
                if let Some(d) = defs.get_mut(i) {
                    if !d.text.is_empty() {
                        d.text.push(' ');
                    }
                    d.text.push_str(bare.trim());
                }
                out.push('\n');
                continue;
            }
            if bare.trim().is_empty() {
                // A blank line may sit between a definition and its indented paragraphs.
                out.push_str(line);
                continue;
            }
            open = None;
        }
        out.push_str(line);
    }
    (out, defs)
}

/// One term of a definition list and its definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DefItem {
    pub term: String,
    pub defs: Vec<String>,
}

/// The text after a definition marker (`: text`), if `line` starts one.
fn def_marker(line: &str) -> Option<&str> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let rest = t.strip_prefix(':')?;
    rest.starts_with([' ', '\t']).then(|| rest.trim())
}

/// Whether the text starts a definition (`: text`).
pub(crate) fn starts_definition(text: &str) -> bool {
    text.lines().next().and_then(def_marker).is_some()
}

/// A definition list in the text of one or more paragraphs (the lines of a block, joined by
/// newlines): a term line followed by `: definition` lines. `None` when the text has no
/// definition under a term.
pub(crate) fn definition_list(text: &str) -> Option<Vec<DefItem>> {
    let mut items: Vec<DefItem> = Vec::new();
    let mut in_def = false;
    let mut any = false;
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    for (i, line) in lines.iter().enumerate() {
        if let Some(rest) = def_marker(line) {
            let item = items.last_mut()?;
            item.defs.push(rest.to_owned());
            in_def = true;
            any = true;
        } else if in_def && !lines.get(i + 1).is_some_and(|n| def_marker(n).is_some()) {
            // A line that continues the definition before it (a line before a definition is
            // the next term).
            if let Some(d) = items.last_mut().and_then(|i| i.defs.last_mut()) {
                d.push(' ');
                d.push_str(line.trim());
            }
        } else {
            in_def = false;
            items.push(DefItem {
                term: line.trim().to_owned(),
                defs: Vec::new(),
            });
        }
    }
    any.then_some(items)
}

/// The `[^label]` references in `text`: pieces in order, each flagged when it is a reference
/// to a label in `labels` (the label is the piece text).
pub(crate) fn split_refs<'a>(text: &'a str, labels: &[String]) -> Vec<(&'a str, bool)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let mut from = 0usize;
    while let Some(rel) = text.get(from..).and_then(|t| t.find("[^")) {
        let start = from + rel;
        let Some(end_rel) = text.get(start + 2..).and_then(|t| t.find(']')) else {
            break;
        };
        let end = start + 2 + end_rel;
        let label = text.get(start + 2..end).unwrap_or("");
        if labels.iter().any(|l| l == label) {
            if start > at {
                out.push((text.get(at..start).unwrap_or(""), false));
            }
            out.push((label, true));
            at = end + 1;
        }
        from = end + 1;
    }
    if at < text.len() {
        out.push((text.get(at..).unwrap_or(""), false));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_are_taken_out_with_their_continuation() {
        let src =
            "Text[^1] and[^b].\n\n[^1]: First note,\n    still first.\n[^b]: Second.\n\nAfter.\n";
        let (rest, defs) = extract_footnotes(src);
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0].label, "1");
        assert_eq!(defs[0].text, "First note, still first.");
        assert_eq!(defs[1].text, "Second.");
        assert!(rest.contains("Text[^1] and[^b]."));
        assert!(rest.contains("After."));
        assert!(!rest.contains("First note"));
    }

    #[test]
    fn code_and_frontmatter_are_left_alone() {
        let src = "---\ntitle: x\n---\n```\n[^1]: in code\n```\n[^2]: real\n";
        let (rest, defs) = extract_footnotes(src);
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].label, "2");
        assert!(rest.contains("[^1]: in code"));
    }

    #[test]
    fn a_definition_list_has_terms_and_definitions() {
        let list = definition_list("Apple\n: A fruit\n: Also a company\nPear\n: Another\n  fruit")
            .unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].term, "Apple");
        assert_eq!(list[0].defs, vec!["A fruit", "Also a company"]);
        assert_eq!(list[1].defs, vec!["Another fruit"]);
        assert!(definition_list("just\ntext").is_none());
        assert!(definition_list(": orphan").is_none());
    }

    #[test]
    fn references_split_around_known_labels() {
        let labels = vec!["1".to_owned(), "x".to_owned()];
        assert_eq!(
            split_refs("a[^1]b[^zz]c[^x]", &labels),
            vec![("a", false), ("1", true), ("b[^zz]c", false), ("x", true)]
        );
        assert_eq!(split_refs("plain", &labels), vec![("plain", false)]);
    }
}
