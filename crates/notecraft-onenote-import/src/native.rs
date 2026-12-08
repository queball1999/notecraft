//! The way back for the looks the export writes for markdown constructs OneNote has no form for
//! (docs/onenote-write.md section 22): a footnote list, and a line of underscores. Both are
//! recognised only by their shape, so a page typed by hand in OneNote reads back the same.

use notecraft_markdown::{Block, BlockKind, ListKind, Run, Script};

use crate::text::blk;

/// Marks the start and end of a footnote label in a run, until the text is written (the
/// markdown writer would escape the brackets). `unmark` turns them into `[^label]`.
const OPEN: char = '\u{E000}';
const CLOSE: char = '\u{E001}';

/// Shortest line of underscores or hyphens read as a thematic break.
const MIN_RULE: usize = 10;

/// Replace the footnote marks in written markdown.
pub(crate) fn unmark(md: String) -> String {
    if !md.contains(OPEN) {
        return md;
    }
    md.replace(OPEN, "[^").replace(CLOSE, "]")
}

fn plain_text(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

fn is_rule_line(runs: &[Run]) -> bool {
    let t = plain_text(runs);
    let t = t.trim();
    t.chars().count() >= MIN_RULE && (t.chars().all(|c| c == '_') || t.chars().all(|c| c == '-'))
}

/// The number a superscript run holds, if it is a small whole number.
fn sup_number(r: &Run) -> Option<usize> {
    if r.script != Script::Sup || r.text.is_empty() || r.text.len() > 3 {
        return None;
    }
    r.text.parse::<usize>().ok().filter(|n| *n >= 1)
}

/// Fold a "Notes" heading and numbered list that follow superscript references back into
/// `[^n]` references and `[^n]: text` definitions, and lines of underscores into rules.
pub(crate) fn fold(mut blocks: Vec<Block>) -> Vec<Block> {
    for b in &mut blocks {
        if let BlockKind::Paragraph { runs } = &b.kind {
            if is_rule_line(runs) {
                b.kind = BlockKind::Rule;
            }
        }
    }
    let Some(at) = blocks.iter().rposition(|b| {
        matches!(&b.kind, BlockKind::Heading { runs, .. } if plain_text(runs).trim() == "Notes")
    }) else {
        return blocks;
    };
    // The list must be the last block, and every item one paragraph.
    let mut defs: Vec<Vec<Run>> = Vec::new();
    match blocks.get(at + 1).map(|b| &b.kind) {
        Some(BlockKind::List {
            kind: ListKind::Ordered(1),
            items,
            ..
        }) if at + 2 == blocks.len() && !items.is_empty() => {
            for it in items {
                match it.blocks.as_slice() {
                    [Block {
                        kind: BlockKind::Paragraph { runs },
                        ..
                    }] => defs.push(runs.clone()),
                    _ => return blocks,
                }
            }
        }
        _ => return blocks,
    }
    let count = defs.len();
    // The references: superscript numbers in the text above, each within 1..=count.
    let mut found = false;
    for b in blocks.iter_mut().take(at) {
        if let BlockKind::Paragraph { runs } = &mut b.kind {
            for r in runs.iter_mut() {
                if let Some(n) = sup_number(r).filter(|n| *n <= count) {
                    *r = Run {
                        text: format!("{OPEN}{n}{CLOSE}"),
                        ..Run::default()
                    };
                    found = true;
                }
            }
        }
    }
    if !found {
        return blocks;
    }
    blocks.truncate(at);
    for (i, runs) in defs.into_iter().enumerate() {
        let mut all = vec![Run::plain(format!("{OPEN}{}{CLOSE}: ", i + 1))];
        all.extend(runs);
        blocks.push(blk(BlockKind::Paragraph { runs: all }));
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(runs: Vec<Run>) -> Block {
        blk(BlockKind::Paragraph { runs })
    }

    #[test]
    fn underscore_lines_become_rules() {
        let out = fold(vec![
            para(vec![Run::plain("_".repeat(60))]),
            para(vec![Run::plain("__")]),
        ]);
        assert!(matches!(out[0].kind, BlockKind::Rule));
        assert!(matches!(out[1].kind, BlockKind::Paragraph { .. }));
    }

    #[test]
    fn notes_list_folds_into_footnotes() {
        let sup = Run {
            text: "1".into(),
            script: Script::Sup,
            ..Run::default()
        };
        let list = BlockKind::List {
            kind: ListKind::Ordered(1),
            tight: true,
            items: vec![notecraft_markdown::ListItem {
                span: Default::default(),
                task: None,
                blocks: vec![para(vec![Run::plain("A note.")])],
            }],
        };
        let out = fold(vec![
            para(vec![Run::plain("Text"), sup]),
            blk(BlockKind::Heading {
                level: 3,
                runs: vec![Run::plain("Notes")],
            }),
            blk(list),
        ]);
        assert_eq!(out.len(), 2);
        let md = unmark(notecraft_markdown::blocks_to_markdown(
            &out,
            notecraft_markdown::LineEnding::Lf,
        ));
        assert!(md.contains("Text[^1]"), "{md}");
        assert!(md.contains("[^1]: A note."), "{md}");
    }

    #[test]
    fn a_notes_heading_without_references_is_left_alone() {
        let out = fold(vec![
            para(vec![Run::plain("Text")]),
            blk(BlockKind::Heading {
                level: 3,
                runs: vec![Run::plain("Notes")],
            }),
        ]);
        assert_eq!(out.len(), 2);
    }
}
