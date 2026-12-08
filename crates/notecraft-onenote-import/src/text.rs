//! Rich text to markdown runs: character formatting, paragraph styles, note tags, equations,
//! and links (docs/markdown.md section 3.2; docs/onenote-import.md section 5, rows "Rich text",
//! "Styles", "Hyperlinks", "Equations", and "Note tags").

use notecraft_markdown::{Align, Block, BlockKind, Math, Run, Script, Span};
use notecraft_onenote::tree::{CharFormat, NoteTag, RichText};

use crate::ctx::{PageCtx, MAX_MATH_CHECKS};
use crate::links::LinkKind;
use crate::report::Kind;
use crate::tags::Problem;
use crate::util::{clip, rgb};

/// The character that stands for an embedded object inside a text run ([MS-ONE] 2.3.79).
const OBJECT_PLACEHOLDER: char = '\u{FFFC}';
/// Longest equation text checked for typesetting (the format's own limit, markdown.md 3.2).
const MAX_MATH_BYTES: usize = 4096;

/// What a paragraph style name stands for (decision 8: the English built-in names).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StyleKind {
    Normal,
    Heading(u8),
    Code,
    Quote,
}

/// The style id of a paragraph style. The English menu names are accepted (decision 8), and so
/// are the ids that OneNote for Windows writes for its built-in styles: `h1` to `h6`,
/// `blockquote`, `cite`, `code`, and `p` (observed, docs/onenote-import.md section 13.11).
pub(crate) fn style_kind(name: Option<&str>) -> StyleKind {
    let name = name.map(|n| n.trim().to_lowercase()).unwrap_or_default();
    let digit = |rest: &str| {
        rest.trim()
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=6).contains(n))
    };
    if let Some(level) = name.strip_prefix("heading").and_then(digit) {
        return StyleKind::Heading(level);
    }
    if let Some(level) = name.strip_prefix('h').and_then(digit) {
        return StyleKind::Heading(level);
    }
    match name.as_str() {
        "code" => StyleKind::Code,
        "quote" | "citation" | "blockquote" | "cite" => StyleKind::Quote,
        _ => StyleKind::Normal,
    }
}

/// How line breaks inside a paragraph are written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Breaks {
    /// A hard break (backslash at the end of the line).
    Hard,
    /// A space: headings and table cells have one line.
    Space,
}

pub(crate) fn blk(kind: BlockKind) -> Block {
    Block {
        span: Span::default(),
        kind,
    }
}

/// One mapped paragraph.
pub(crate) struct Para {
    pub block: Block,
    pub align: Option<Align>,
    /// A check box: `Some(checked)`.
    pub todo: Option<bool>,
}

/// `run` with `style` filled in under it: what the run sets wins, the style supplies the rest.
fn merge(run: &CharFormat, style: Option<&CharFormat>) -> CharFormat {
    let Some(s) = style else {
        return run.clone();
    };
    CharFormat {
        bold: run.bold || s.bold,
        italic: run.italic || s.italic,
        underline: run.underline || s.underline,
        strikethrough: run.strikethrough || s.strikethrough,
        superscript: run.superscript || s.superscript,
        subscript: run.subscript || s.subscript,
        font: run.font.clone().or_else(|| s.font.clone()),
        size: run.size.or(s.size),
        color: run.color.or(s.color),
        highlight: run.highlight.or(s.highlight),
        hidden: run.hidden || s.hidden,
        ..run.clone()
    }
}

/// The line breaks OneNote may put in one paragraph's text.
fn is_break(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{000B}' | '\u{2028}' | '\u{2029}')
}

/// Split `text` at line breaks (a CR LF pair counts once).
fn lines_of(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if is_break(c) {
            out.push(text.get(start..i).unwrap_or(""));
            let mut end = i + c.len_utf8();
            if c == '\r' && chars.peek().is_some_and(|(_, n)| *n == '\n') {
                chars.next();
                end += 1;
            }
            start = end;
        }
    }
    out.push(text.get(start..).unwrap_or(""));
    out
}

/// Whether two runs differ only in their text.
fn same_look(a: &Run, b: &Run) -> bool {
    let mut x = a.clone();
    let mut y = b.clone();
    x.text.clear();
    y.text.clear();
    x == y
}

fn push_merged(out: &mut Vec<Run>, run: Run) {
    if run.text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last.text != "\n" && run.text != "\n" && same_look(last, &run) {
            last.text.push_str(&run.text);
            return;
        }
    }
    out.push(run);
}

/// Push a text run. Text that reads `[[Page]]` or `[[Page|shown]]` is a page link: it is what
/// the export writes for a link that points to no page (docs/onenote-write.md section 24.3),
/// and what a person types in OneNote.
fn push_text(out: &mut Vec<Run>, run: Run) {
    if run.page_link.is_some() || run.link.is_some() || run.code || !run.text.contains("[[") {
        push_merged(out, run);
        return;
    }
    let links = notecraft_markdown::find_page_links(&run.text, 0);
    if links.is_empty() {
        push_merged(out, run);
        return;
    }
    let mut at = 0usize;
    for link in links {
        let (start, end) = (link.span.start, link.span.end);
        if let Some(before) = run.text.get(at..start).filter(|t| !t.is_empty()) {
            push_merged(
                out,
                Run {
                    text: before.to_owned(),
                    ..run.clone()
                },
            );
        }
        push_merged(
            out,
            Run {
                text: link.shown().to_owned(),
                page_link: Some(link.target.clone()),
                ..Run::default()
            },
        );
        at = end;
    }
    if let Some(rest) = run.text.get(at..).filter(|t| !t.is_empty()) {
        push_merged(
            out,
            Run {
                text: rest.to_owned(),
                ..run
            },
        );
    }
}

impl PageCtx<'_> {
    /// The runs of `rt` in markdown form. `heading` text takes no bold or font of its own.
    pub(crate) fn text_runs(&mut self, rt: &RichText, heading: bool, breaks: Breaks) -> Vec<Run> {
        let style = if heading {
            None
        } else {
            rt.style_format.as_ref()
        };
        let mut out: Vec<Run> = Vec::new();
        let whole;
        let runs: &[notecraft_onenote::tree::TextRun] = if rt.runs.is_empty() {
            whole = [notecraft_onenote::tree::TextRun {
                text: rt.text.clone(),
                format: CharFormat::default(),
            }];
            &whole
        } else {
            &rt.runs
        };
        let marks_ok = !rt.runs.is_empty() && rt.math.len() == runs.len();
        let mut at = 0usize;
        while let Some(tr) = runs.get(at) {
            if tr.format.math && !heading {
                // The runs of one equation are set as one formula (observed, section 13.9).
                let mut end = at;
                while runs.get(end).is_some_and(|r| r.format.math) {
                    end += 1;
                }
                let marks = if marks_ok {
                    rt.math.get(at..end).unwrap_or(&[])
                } else {
                    &[]
                };
                let whole = at == 0 && end == runs.len();
                self.math_segment(runs.get(at..end).unwrap_or(&[]), marks, whole, &mut out);
                at = end;
                continue;
            }
            at += 1;
            let fmt = merge(&tr.format, style);
            let mut text = tr.text.clone();
            if text.contains(OBJECT_PLACEHOLDER) {
                text.retain(|c| c != OBJECT_PLACEHOLDER);
                self.note(Kind::EmbeddedObject, "");
            }
            if text.is_empty() {
                continue;
            }
            if fmt.hidden {
                self.note(Kind::HiddenText, "");
            }
            let lines = lines_of(&text);
            for (i, line) in lines.iter().enumerate() {
                if i > 0 {
                    match breaks {
                        Breaks::Hard => push_merged(&mut out, Run::plain("\n")),
                        Breaks::Space => push_merged(&mut out, Run::plain(" ")),
                    }
                }
                self.styled(&mut out, line, &fmt, heading);
            }
        }
        out
    }

    /// Append `text` with `fmt` to `out`: equations, links, and emphasis whose edges are
    /// kept off the spaces (markdown does not open or close emphasis next to a space).
    fn styled(&mut self, out: &mut Vec<Run>, text: &str, fmt: &CharFormat, heading: bool) {
        if text.is_empty() {
            return;
        }
        if fmt.math {
            let run = self.math_run(text);
            push_merged(out, run);
            return;
        }
        let mut link_url: Option<String> = None;
        if fmt.hyperlink || fmt.link.is_some() {
            let trimmed = fmt.link.as_deref().unwrap_or_else(|| text.trim());
            match self.shared.links.classify(trimmed) {
                LinkKind::Page(target) => {
                    self.shared.summary.links_rewritten += 1;
                    // The text of the link is kept: `[[Plan|shown]]`. Text that is a way of
                    // writing the link (`Plan`, `Work/Plan`) is the link itself.
                    let target = self.shared.links.form_of(trimmed, text).unwrap_or(target);
                    // A typed or pasted address has no field code: the text is the address, not
                    // the words the link shows.
                    let shown = if fmt.link.is_some() { text } else { "" };
                    let core = shown.trim();
                    let lead = shown
                        .get(..shown.len() - shown.trim_start().len())
                        .unwrap_or("");
                    let trail = shown.get(shown.trim_end().len()..).unwrap_or("");
                    if !lead.is_empty() {
                        push_merged(out, Run::plain(lead));
                    }
                    push_merged(
                        out,
                        Run {
                            text: if core.is_empty() {
                                target.clone()
                            } else {
                                core.to_owned()
                            },
                            page_link: Some(target),
                            ..Run::default()
                        },
                    );
                    if !trail.is_empty() {
                        push_merged(out, Run::plain(trail));
                    }
                    return;
                }
                LinkKind::Outside => {
                    self.note(Kind::LinkOutside, clip(text.trim(), 120));
                    self.shared.summary.links_dropped += 1;
                }
                LinkKind::Other | LinkKind::Section if fmt.link.is_some() => {
                    link_url = fmt.link.clone();
                }
                LinkKind::Other if is_web_url(trimmed) => {
                    // Typed or pasted address: the text is the target (observed).
                    link_url = Some(trimmed.to_owned());
                }
                LinkKind::Other | LinkKind::Section => {
                    self.shared.summary.links_dropped += 1;
                    self.note(Kind::LinkDropped, "");
                }
            }
        }
        let mut base = Run {
            bold: fmt.bold && !heading,
            italic: fmt.italic,
            strike: fmt.strikethrough,
            underline: fmt.underline,
            script: if fmt.superscript {
                Script::Sup
            } else if fmt.subscript {
                Script::Sub
            } else {
                Script::None
            },
            highlight: fmt.highlight.map(rgb),
            link: link_url,
            ..Run::default()
        };
        // A black font is the automatic color; keep only a color someone chose.
        base.color = fmt
            .color
            .filter(|c| (c.0, c.1, c.2) != (0, 0, 0) && !heading)
            .map(rgb);
        if !heading {
            if let Some(size) = fmt.size {
                if self.base_size != Some(size) {
                    base.size_pt = Some((size.saturating_add(1) / 2).max(1));
                }
            }
            if let Some(font) = &fmt.font {
                if self.base_font.as_deref() != Some(font.as_str()) {
                    base.family = Some(font.clone());
                }
            }
        }
        let has_edge_marks = base.bold || base.italic || base.strike;
        if !has_edge_marks {
            push_text(
                out,
                Run {
                    text: text.to_owned(),
                    ..base
                },
            );
            return;
        }
        let core = text.trim();
        if core.is_empty() {
            push_text(out, Run::plain(text));
            return;
        }
        let lead = text
            .get(..text.len() - text.trim_start().len())
            .unwrap_or("");
        let trail = text.get(text.trim_end().len()..).unwrap_or("");
        let plain = Run {
            bold: false,
            italic: false,
            strike: false,
            underline: false,
            ..base.clone()
        };
        if !lead.is_empty() {
            push_text(
                out,
                Run {
                    text: lead.to_owned(),
                    ..plain.clone()
                },
            );
        }
        push_text(
            out,
            Run {
                text: core.to_owned(),
                ..base
            },
        );
        if !trail.is_empty() {
            push_text(
                out,
                Run {
                    text: trail.to_owned(),
                    ..plain
                },
            );
        }
    }

    /// One equation made of consecutive math runs: LaTeX when the structure decodes and
    /// NoteCraft can set it, else plain text and a report line. An equation that is the whole
    /// paragraph is set on a line of its own.
    fn math_segment(
        &mut self,
        runs: &[notecraft_onenote::tree::TextRun],
        marks: &[notecraft_onenote::tree::MathMark],
        whole: bool,
        out: &mut Vec<Run>,
    ) {
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        let text = text.replace(OBJECT_PLACEHOLDER, "");
        if text.trim().is_empty() {
            push_merged(out, Run::plain(text));
            return;
        }
        let math = if whole { Math::Display } else { Math::Inline };
        let src = if crate::math::has_markers(&text) {
            let pairs: Vec<(&str, Option<notecraft_onenote::tree::MathMark>)> = runs
                .iter()
                .enumerate()
                .map(|(i, r)| (r.text.as_str(), marks.get(i).copied()))
                .collect();
            crate::math::to_latex(&pairs)
        } else {
            let plain = crate::math::plain_text(&text);
            let plain = plain.trim();
            // Linear UnicodeMath (what the export writes for an equation inside a line of
            // text) is read back to LaTeX; anything else stays as it is.
            let linear =
                if !plain.contains('\\') && notecraft_markdown::math_linear::looks_linear(plain) {
                    notecraft_markdown::math_linear::unicodemath_to_latex(plain)
                } else {
                    None
                };
            linear.or_else(|| (!plain.is_empty()).then(|| plain.to_owned()))
        };
        let fits = src
            .as_ref()
            .is_some_and(|s| s.len() <= MAX_MATH_BYTES && !s.contains('$'));
        if let (true, Some(src)) = (fits && self.math_checks < MAX_MATH_CHECKS, &src) {
            self.math_checks += 1;
            if notecraft_markdown::math::typeset(src, math == Math::Display, 16.0, 0).is_ok() {
                self.shared.summary.equations += 1;
                push_merged(
                    out,
                    Run {
                        text: src.clone(),
                        math,
                        ..Run::default()
                    },
                );
                return;
            }
        }
        let shown = crate::math::plain_text(&text);
        self.note(Kind::EquationText, clip(shown.trim(), 80));
        push_merged(out, Run::plain(shown));
    }

    /// An equation run: LaTeX text NoteCraft can set, else plain text and a report line.
    fn math_run(&mut self, text: &str) -> Run {
        let src = text.trim();
        let fits = !src.is_empty() && src.len() <= MAX_MATH_BYTES && !src.contains('$');
        if fits && self.math_checks < MAX_MATH_CHECKS {
            self.math_checks += 1;
            if notecraft_markdown::math::typeset(src, false, 16.0, 0).is_ok() {
                return Run {
                    text: src.to_owned(),
                    math: Math::Inline,
                    ..Run::default()
                };
            }
        }
        self.note(Kind::EquationText, clip(src, 80));
        Run::plain(text)
    }

    /// The note tags of a paragraph: the `#slug ` run to put first, and the check box state.
    pub(crate) fn tag_info(&mut self, tags: &[NoteTag]) -> (Option<Run>, Option<bool>) {
        let mut slugs: Vec<String> = Vec::new();
        let mut todo: Option<bool> = None;
        for tag in tags {
            match self.shared.tags.resolve(tag) {
                Ok(used) => {
                    self.shared.summary.tags += 1;
                    if let Some(slug) = used.slug {
                        if !slugs.contains(&slug) {
                            slugs.push(slug);
                        }
                    }
                    if used.todo {
                        todo = Some(todo.map_or(used.completed, |c| c && used.completed));
                    }
                    if tag.due.is_some() {
                        self.note(Kind::FollowUp, "");
                    }
                }
                Err(Problem::Limit) => {
                    self.note(
                        Kind::TagLimit,
                        clip(tag.label.as_deref().unwrap_or("?"), 60),
                    );
                }
            }
        }
        for name in self.shared.tags.take_approximated() {
            self.note(Kind::TagIcon, clip(&name, 60));
        }
        let run = (!slugs.is_empty()).then(|| {
            let mut text = String::new();
            for slug in &slugs {
                text.push('#');
                text.push_str(slug);
                text.push(' ');
            }
            Run::plain(text)
        });
        (run, todo)
    }

    /// One paragraph of text as a block. `None` for a paragraph with nothing in it (blank
    /// lines are not kept, unless `keep_empty`). `in_list` paragraphs are never headings,
    /// code, or quotes, because a list item is only text.
    pub(crate) fn paragraph(
        &mut self,
        rt: &RichText,
        in_list: bool,
        keep_empty: bool,
    ) -> Option<Para> {
        let kind = style_kind(rt.style.as_deref());
        let (tag_run, todo) = self.tag_info(&rt.tags);
        let heading = matches!(kind, StyleKind::Heading(_)) && !in_list;
        if kind == StyleKind::Code && !in_list {
            let literal: String = rt
                .runs
                .iter()
                .map(|r| r.text.as_str())
                .collect::<String>()
                .chars()
                .map(|c| if is_break(c) { '\n' } else { c })
                .collect::<String>()
                .replace(OBJECT_PLACEHOLDER, "");
            let literal = if literal.is_empty() {
                rt.text.replace(OBJECT_PLACEHOLDER, "")
            } else {
                literal
            };
            if literal.trim().is_empty() && !keep_empty {
                return None;
            }
            return Some(Para {
                block: blk(BlockKind::Code {
                    info: String::new(),
                    fenced: true,
                    literal,
                }),
                align: None,
                todo,
            });
        }
        // A heading style inside a list keeps its bold, because the item has no heading mark.
        let breaks = if heading { Breaks::Space } else { Breaks::Hard };
        let quoted;
        let rt = if kind == StyleKind::Quote && !in_list && rt.style_format.is_some() {
            // The block is the quote; its gray italic look is not copied onto the runs.
            quoted = RichText {
                style_format: None,
                ..rt.clone()
            };
            &quoted
        } else {
            rt
        };
        let mut runs = self.text_runs(rt, heading, breaks);
        if let (StyleKind::Heading(_), true) = (kind, in_list) {
            if rt.style_format.as_ref().is_some_and(|f| f.bold) {
                for r in &mut runs {
                    r.bold = r.bold || r.is_plain() && !r.text.trim().is_empty();
                }
            }
        }
        let blank = runs.iter().all(|r| r.text.trim().is_empty() && !r.image);
        if blank && tag_run.is_none() && !keep_empty {
            return None;
        }
        if let Some(t) = tag_run {
            runs.insert(0, t);
        }
        let align = match rt.alignment {
            Some(1) => Some(Align::Center),
            Some(2) => Some(Align::Right),
            _ => None,
        };
        let block = match kind {
            StyleKind::Heading(level) if !in_list => blk(BlockKind::Heading { level, runs }),
            StyleKind::Quote if !in_list => blk(BlockKind::Quote {
                blocks: vec![blk(BlockKind::Paragraph { runs })],
            }),
            _ => blk(BlockKind::Paragraph { runs }),
        };
        Some(Para { block, align, todo })
    }
}

/// An address that is its own link text: `http://`, `https://`, or `mailto:`.
fn is_web_url(text: &str) -> bool {
    let lower = text.get(..8).unwrap_or(text).to_ascii_lowercase();
    !text.contains(char::is_whitespace)
        && (lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_style_names_map_and_others_are_plain() {
        assert_eq!(style_kind(Some("Heading 1")), StyleKind::Heading(1));
        assert_eq!(style_kind(Some(" heading 6 ")), StyleKind::Heading(6));
        assert_eq!(style_kind(Some("Heading 7")), StyleKind::Normal);
        assert_eq!(style_kind(Some("h2")), StyleKind::Heading(2));
        assert_eq!(style_kind(Some("Code")), StyleKind::Code);
        assert_eq!(style_kind(Some("Quote")), StyleKind::Quote);
        assert_eq!(style_kind(Some("Citation")), StyleKind::Quote);
        assert_eq!(style_kind(Some("blockquote")), StyleKind::Quote);
        assert_eq!(style_kind(Some("cite")), StyleKind::Quote);
        assert_eq!(style_kind(Some("code")), StyleKind::Code);
        assert_eq!(style_kind(Some("p")), StyleKind::Normal);
        assert_eq!(style_kind(Some("PageTitle")), StyleKind::Normal);
        assert_eq!(style_kind(Some("Normal")), StyleKind::Normal);
        assert_eq!(style_kind(Some("\u{dc}berschrift 1")), StyleKind::Normal);
        assert_eq!(style_kind(None), StyleKind::Normal);
        assert_eq!(style_kind(Some("hello")), StyleKind::Normal);
    }

    #[test]
    fn line_breaks_split_once_per_break() {
        assert_eq!(lines_of("a\r\nb\nc\u{b}d"), ["a", "b", "c", "d"]);
        assert_eq!(lines_of("abc"), ["abc"]);
        assert_eq!(lines_of("\n"), ["", ""]);
    }
}
