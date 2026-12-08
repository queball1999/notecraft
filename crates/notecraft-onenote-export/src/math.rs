//! Equations: NoteCraft's LaTeX to the runs OneNote keeps a built-up equation in
//! (docs/onenote-write.md section 22.5, docs/onenote-import.md section 13.9).
//!
//! A built-up equation is the text of one paragraph with three marker characters (U+FDD0 starts
//! an object, U+FDEE ends an argument, U+FDEF ends the object), cut into runs, and one entry
//! per run that says which object the run belongs to. The kinds seen in the maintainer's sample
//! are written as that structure: superscript, subscript, sum, brackets, a stack inside
//! brackets (binomial), a function name, and a fraction. Everything else (roots, matrices,
//! accents, other big operators) is written as linear UnicodeMath text inside the structure,
//! because no sample shows how OneNote keeps those as objects.

use notecraft_markdown::math_linear::{italicize, parse_latex, to_unicodemath, MathNode};
use notecraft_onenote::tree::{CharFormat, MathMark, TextRun};

const OBJ_START: char = '\u{FDD0}';
const ARG_SEP: char = '\u{FDEE}';
const OBJ_END: char = '\u{FDEF}';

/// Kind code of text outside any object (observed).
const KIND_TEXT: u32 = 0x9000_0000;
const KIND_DELIM: u32 = 0x0D;
const KIND_FRAC: u32 = 0x10;
const KIND_FUNC: u32 = 0x11;
const KIND_SUM: u32 = 0x15;
const KIND_STACK: u32 = 0x1B;
const KIND_SUB: u32 = 0x1D;
const KIND_SUP: u32 = 0x1F;

/// The character formatting of the runs of an equation, as the maintainer's file has it (math
/// font, math flag, the embedded object flag, the invariant language); function names are
/// upright, everything else is flagged italic.
fn format(upright: bool) -> CharFormat {
    CharFormat {
        italic: !upright,
        font: Some("Cambria Math".to_owned()),
        math: true,
        embedded_object: true,
        language: Some(0x0001_007F),
        charset: Some(0),
        ..CharFormat::default()
    }
}

/// An item of the equation: text or an object with arguments.
enum Item {
    Text(String),
    Obj {
        kind: u32,
        ch: u16,
        ch2: Option<u16>,
        args: Vec<Vec<Item>>,
    },
}

/// What was built.
pub(crate) struct Built {
    pub runs: Vec<TextRun>,
    pub marks: Vec<MathMark>,
    /// Some part of the equation is linear text, not an object.
    pub linear: bool,
}

fn obj(kind: u32, ch: char, ch2: Option<char>, args: Vec<Vec<Item>>) -> Item {
    Item::Obj {
        kind,
        ch: ch as u32 as u16,
        ch2: ch2.map(|c| c as u32 as u16),
        args,
    }
}

fn items(seq: &[MathNode], linear: &mut bool) -> Vec<Item> {
    let mut out = Vec::new();
    for n in seq {
        node(n, linear, &mut out);
    }
    out
}

fn text_of(seq: &[MathNode], linear: &mut bool) -> Vec<Item> {
    items(seq, linear)
}

fn node(n: &MathNode, linear: &mut bool, out: &mut Vec<Item>) {
    match n {
        MathNode::Text(t) => out.push(Item::Text(italicize(t))),
        MathNode::Upright(t) => out.push(Item::Text(t.clone())),
        MathNode::Frac(a, b) => out.push(obj(
            KIND_FRAC,
            '/',
            None,
            vec![text_of(a, linear), text_of(b, linear)],
        )),
        MathNode::Sup(b, e) => out.push(obj(
            KIND_SUP,
            '^',
            None,
            vec![items(b, linear), items(e, linear)],
        )),
        MathNode::Sub(b, i) => out.push(obj(
            KIND_SUB,
            '_',
            None,
            vec![items(b, linear), items(i, linear)],
        )),
        MathNode::Binom(a, b) => {
            let stack = obj(
                KIND_STACK,
                '\u{A6}',
                None,
                vec![items(a, linear), items(b, linear)],
            );
            out.push(obj(KIND_DELIM, '(', Some(')'), vec![vec![stack]]));
        }
        MathNode::Delim(open, close, inner) => match (open, close) {
            ('(', ')') | ('[', ']') | ('|', '|') => out.push(obj(
                KIND_DELIM,
                *open,
                Some(*close),
                vec![items(inner, linear)],
            )),
            _ => {
                *linear = true;
                out.push(Item::Text(open.to_string()));
                out.extend(items(inner, linear));
                out.push(Item::Text(close.to_string()));
            }
        },
        MathNode::Func(name, arg) => out.push(obj(
            KIND_FUNC,
            '\u{2061}',
            None,
            vec![vec![Item::Text(name.clone())], items(arg, linear)],
        )),
        MathNode::Nary('\u{2211}', lo, hi, body) => out.push(obj(
            KIND_SUM,
            '\u{2211}',
            None,
            vec![items(lo, linear), items(hi, linear), items(body, linear)],
        )),
        other => {
            // No sample shows this construct as an object: linear text.
            *linear = true;
            out.push(Item::Text(to_unicodemath(std::slice::from_ref(other))));
        }
    }
}

enum Ev {
    Start(MathMark),
    Text(String),
    Sep,
    End,
}

fn events(items: &[Item], out: &mut Vec<Ev>) {
    for it in items {
        match it {
            Item::Text(t) => out.push(Ev::Text(t.clone())),
            Item::Obj {
                kind,
                ch,
                ch2,
                args,
            } => {
                out.push(Ev::Start(MathMark {
                    kind: *kind,
                    args: u32::try_from(args.len()).ok(),
                    ch: Some(*ch),
                    ch2: *ch2,
                }));
                for (i, a) in args.iter().enumerate() {
                    events(a, out);
                    out.push(if i + 1 < args.len() { Ev::Sep } else { Ev::End });
                }
            }
        }
    }
}

/// Cut the events into runs, each with its entry (observed rules: a start marker is a run of
/// its own; text runs on until a separator or end marker, which ends the run, or the next start
/// marker; a run belongs to the innermost object it ends in, with the number of the argument
/// when that is not the first).
fn runs_of(evs: Vec<Ev>) -> Built {
    let mut runs: Vec<TextRun> = Vec::new();
    let mut marks: Vec<MathMark> = Vec::new();
    // Kind and current argument number of each open object.
    let mut stack: Vec<(u32, u32)> = Vec::new();
    let mut buf = String::new();
    let mut push = |text: String, mark: MathMark, runs: &mut Vec<TextRun>| {
        let upright = mark.kind == KIND_FUNC;
        runs.push(TextRun {
            text,
            format: format(upright),
        });
        marks.push(mark);
    };
    let inside = |stack: &[(u32, u32)]| match stack.last() {
        Some(&(kind, arg)) => MathMark {
            kind,
            args: (arg > 0).then_some(arg),
            ch: None,
            ch2: None,
        },
        None => MathMark {
            kind: KIND_TEXT,
            args: None,
            ch: None,
            ch2: None,
        },
    };
    for ev in evs {
        match ev {
            Ev::Text(t) => buf.push_str(&t),
            Ev::Start(mark) => {
                if !buf.is_empty() {
                    let m = inside(&stack);
                    push(std::mem::take(&mut buf), m, &mut runs);
                }
                stack.push((mark.kind, 0));
                push(OBJ_START.to_string(), mark, &mut runs);
            }
            Ev::Sep => {
                buf.push(ARG_SEP);
                let m = inside(&stack);
                push(std::mem::take(&mut buf), m, &mut runs);
                if let Some(top) = stack.last_mut() {
                    top.1 += 1;
                }
            }
            Ev::End => {
                buf.push(OBJ_END);
                let m = inside(&stack);
                push(std::mem::take(&mut buf), m, &mut runs);
                stack.pop();
            }
        }
    }
    if !buf.is_empty() {
        let m = inside(&stack);
        push(buf, m, &mut runs);
    }
    Built {
        runs,
        marks,
        linear: false,
    }
}

/// The built-up form of a LaTeX formula, or `None` when the LaTeX is not understood (the
/// caller keeps it as text and reports it).
pub(crate) fn build(latex: &str) -> Option<Built> {
    let nodes = parse_latex(latex)?;
    let mut linear = false;
    let it = items(&nodes, &mut linear);
    let mut evs = Vec::new();
    events(&it, &mut evs);
    let mut built = runs_of(evs);
    built.linear = linear;
    (!built.runs.is_empty()).then_some(built)
}

/// The linear form (UnicodeMath) of a LaTeX formula, one run, for an equation inside a line of
/// text. `None` when the LaTeX is not understood.
pub(crate) fn linear_text(latex: &str) -> Option<String> {
    let nodes = parse_latex(latex)?;
    Some(to_unicodemath(&nodes))
}

/// The run format of an equation written as one linear run.
pub(crate) fn linear_format() -> CharFormat {
    format(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The runs of an equation as `text kind args` lines, markers shown as `<`, `|`, `>`.
    fn show(b: &Built) -> Vec<String> {
        b.runs
            .iter()
            .zip(&b.marks)
            .map(|(r, m)| {
                let t: String = r
                    .text
                    .chars()
                    .map(|c| match c {
                        OBJ_START => '<',
                        ARG_SEP => '|',
                        OBJ_END => '>',
                        c => notecraft_markdown::math_linear::plain_letter(c),
                    })
                    .collect();
                format!("{t} {:#x} {:?}", m.kind, m.args)
            })
            .collect()
    }

    #[test]
    fn a_superscript_and_text_follow_the_observed_runs() {
        // The third equation of the sample: A = pi r^2.
        let b = build("A=\\pi r^2").unwrap();
        assert!(!b.linear);
        assert_eq!(
            show(&b),
            vec![
                "A=\u{3c0} 0x90000000 None",
                "< 0x1f Some(2)",
                "r| 0x1f None",
                "2> 0x1f Some(1)"
            ]
        );
        assert_eq!(b.marks[1].ch, Some(0x5E));
        // The sample has the plain math text as "A=pi" in one run.
    }

    #[test]
    fn a_fraction_in_a_function_has_the_observed_kinds() {
        let b = build("\\cos \\frac{n\\pi x}{L}").unwrap();
        let kinds: Vec<u32> = b.marks.iter().map(|m| m.kind).collect();
        assert_eq!(kinds, vec![0x11, 0x11, 0x10, 0x10, 0x10, 0x11]);
        assert_eq!(b.marks[0].ch, Some(0x2061));
        assert_eq!(b.marks[0].args, Some(2));
        assert_eq!(b.marks[5].args, Some(1));
        // Function runs are upright, the others flagged italic.
        assert!(!b.runs[0].format.italic);
        assert!(b.runs[2].format.italic);
        assert!(b.runs.iter().all(|r| r.format.math));
    }

    #[test]
    fn a_binomial_is_brackets_around_a_stack() {
        let b = build("\\binom{n}{k}").unwrap();
        let kinds: Vec<u32> = b.marks.iter().map(|m| m.kind).collect();
        assert_eq!(kinds, vec![0x0D, 0x1B, 0x1B, 0x1B, 0x0D]);
        assert_eq!(b.marks[0].ch, Some(0x28));
        assert_eq!(b.marks[0].ch2, Some(0x29));
        assert_eq!(b.marks[1].ch, Some(0xA6));
    }

    #[test]
    fn an_unobserved_construct_is_linear_text_inside_the_structure() {
        let b = build("\\frac{\\sqrt{x}}{2}").unwrap();
        assert!(b.linear);
        let text: String = b.runs.iter().map(|r| r.text.as_str()).collect();
        assert!(text.contains('\u{221A}'));
        let all = build("\\sqrt{x}").unwrap();
        assert!(all.linear);
        assert_eq!(all.runs.len(), 1);
        assert_eq!(all.marks[0].kind, KIND_TEXT);
    }

    #[test]
    fn the_sample_equation_is_reproduced_run_for_run() {
        // (x+a)^n = sum_{k=0}^{n} binom(n,k) x^k a^(n-k), the first equation of the sample.
        let b = build("(x+a)^n=\\sum_{k=0}^{n}\\binom{n}{k}x^k a^{n-k}").unwrap();
        assert!(!b.linear);
        let got: Vec<(u32, Option<u32>)> = b.marks.iter().map(|m| (m.kind, m.args)).collect();
        let want: Vec<(u32, Option<u32>)> = vec![
            (0x1f, Some(2)),
            (0x0d, Some(1)),
            (0x0d, None),
            (0x1f, None),
            (0x1f, Some(1)),
            (0x9000_0000, None),
            (0x15, Some(3)),
            (0x15, None),
            (0x15, Some(1)),
            (0x0d, Some(1)),
            (0x1b, Some(2)),
            (0x1b, None),
            (0x1b, Some(1)),
            (0x0d, None),
            (0x1f, Some(2)),
            (0x1f, None),
            (0x1f, Some(1)),
            (0x1f, Some(2)),
            (0x1f, None),
            (0x1f, Some(1)),
            (0x15, Some(2)),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn what_is_not_latex_is_not_built() {
        assert!(build("\\unknown{x}").is_none());
        assert!(build("").is_none());
    }
}
