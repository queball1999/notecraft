//! Equations: the linear structure OneNote keeps in the text of a math paragraph, as LaTeX
//! (docs/onenote-import.md section 13.9, all (observed)).
//!
//! A built-up equation is stored as text with three marker characters: U+FDD0 starts a math
//! object, U+FDEE ends one argument and starts the next, and U+FDEF ends the object. The run
//! that holds the starting marker is a run of its own, and the file gives that run a kind code
//! and an operator character (the same array that holds one entry per text run). Only the
//! kinds seen in the maintainer's samples are decoded; an equation with any other kind, or a
//! structure that does not parse, stays plain text (the caller reports it).

use notecraft_onenote::tree::MathMark;

/// Starts a math object.
pub(crate) const OBJ_START: char = '\u{FDD0}';
/// Ends an argument and starts the next one.
pub(crate) const ARG_SEP: char = '\u{FDEE}';
/// Ends an object.
pub(crate) const OBJ_END: char = '\u{FDEF}';

/// Deepest nesting of objects followed.
const MAX_DEPTH: usize = 24;
/// Most nodes in one equation.
const MAX_NODES: usize = 2_000;

/// The kind of a math object (observed kind code and operator character).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ObjKind {
    /// `^`: base and exponent.
    Superscript,
    /// `_`: base and index.
    Subscript,
    /// The summation sign: lower limit, upper limit, and the summed expression.
    Sum,
    /// Brackets around one argument; the characters are in the mark.
    Delimiter(char, char),
    /// Two arguments one above the other with no line (binomial coefficient form).
    Stack,
    /// A function name and its argument (function apply, U+2061).
    Function,
    /// A fraction: numerator and denominator.
    Fraction,
}

fn kind_of(mark: &MathMark) -> Option<ObjKind> {
    let ch = mark.ch?;
    match (mark.kind, ch) {
        (0x1F, 0x5E) => Some(ObjKind::Superscript),
        (0x1D, 0x5F) => Some(ObjKind::Subscript),
        (0x15, 0x2211) => Some(ObjKind::Sum),
        (0x0D, open) => {
            let close = mark.ch2?;
            let pair = (
                char::from_u32(u32::from(open))?,
                char::from_u32(u32::from(close))?,
            );
            matches!(pair, ('(', ')') | ('[', ']') | ('|', '|'))
                .then_some(ObjKind::Delimiter(pair.0, pair.1))
        }
        (0x1B, 0xA6) => Some(ObjKind::Stack),
        (0x11, 0x2061) => Some(ObjKind::Function),
        (0x10, 0x2F) => Some(ObjKind::Fraction),
        _ => None,
    }
}

fn arity(kind: ObjKind) -> usize {
    match kind {
        ObjKind::Sum => 3,
        ObjKind::Delimiter(..) => 1,
        _ => 2,
    }
}

#[derive(Clone, Debug)]
enum Node {
    Text(String),
    Obj(ObjKind, Vec<Vec<Node>>),
}

/// Whether the text has any structure marker.
pub(crate) fn has_markers(text: &str) -> bool {
    text.contains([OBJ_START, ARG_SEP, OBJ_END])
}

/// The text with the markers taken out and Unicode math letters turned into plain letters:
/// the readable form of an equation that could not be decoded. Objects read as `(a, b)`.
pub(crate) fn plain_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            OBJ_START => out.push('('),
            ARG_SEP => out.push_str(", "),
            OBJ_END => out.push(')'),
            other => out.push(other),
        }
    }
    out.chars().map(plain_letter).collect()
}

/// A letter of the math alphabets as an ordinary letter (the rest unchanged).
fn plain_letter(c: char) -> char {
    match c as u32 {
        0x1D434..=0x1D44D => ascii_offset('A', c as u32 - 0x1D434),
        0x1D44E..=0x1D467 if c as u32 != 0x1D455 => ascii_offset('a', c as u32 - 0x1D44E),
        0x210E => 'h',
        _ => c,
    }
}

fn ascii_offset(base: char, n: u32) -> char {
    char::from_u32(base as u32 + n).unwrap_or(base)
}

/// LaTeX for the text of one math node; `None` for a character that cannot be written safely.
fn latex_text(text: &str, out: &mut String) -> Option<()> {
    for c in text.chars() {
        let n = c as u32;
        match c {
            '\\' | '{' | '}' | '$' | '%' | '&' | '#' | '~' | '^' | '_' => return None,
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            '\u{2212}' => out.push('-'),
            '\u{221E}' => out.push_str("\\infty "),
            '\u{00B1}' => out.push_str("\\pm "),
            '\u{00D7}' => out.push_str("\\times "),
            '\u{00F7}' => out.push_str("\\div "),
            '\u{00B7}' | '\u{22C5}' => out.push_str("\\cdot "),
            '\u{2264}' => out.push_str("\\le "),
            '\u{2265}' => out.push_str("\\ge "),
            '\u{2260}' => out.push_str("\\ne "),
            '\u{2248}' => out.push_str("\\approx "),
            '\u{2192}' => out.push_str("\\to "),
            '\u{2208}' => out.push_str("\\in "),
            '\u{2202}' => out.push_str("\\partial "),
            '\u{2207}' => out.push_str("\\nabla "),
            '\u{2061}' | '\u{2062}' | '\u{2063}' | '\u{200B}' => {}
            // Math italic Latin letters are the default letter shape of LaTeX math.
            _ if (0x1D434..=0x1D467).contains(&n) && n != 0x1D455 => out.push(plain_letter(c)),
            '\u{210E}' => out.push('h'),
            // Math italic Greek, small (alpha to omega) and capital.
            _ if (0x1D6FC..=0x1D714).contains(&n) => greek(n - 0x1D6FC, false, out)?,
            _ if (0x1D6E2..=0x1D6FA).contains(&n) => greek(n - 0x1D6E2, true, out)?,
            // Plain Greek.
            _ if (0x03B1..=0x03C9).contains(&n) && n != 0x03C2 => greek(n - 0x03B1, false, out)?,
            _ if (0x0391..=0x03A9).contains(&n) && n != 0x03A2 => greek(n - 0x0391, true, out)?,
            _ => return None,
        }
    }
    Some(())
}

/// Greek letter number `i` (alpha is 0, with the final sigma slot at 17), as a command. A
/// capital that looks like a Latin capital is written as that letter.
fn greek(i: u32, capital: bool, out: &mut String) -> Option<()> {
    const NAMES: [&str; 25] = [
        "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
        "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "varsigma", "sigma", "tau", "upsilon",
        "phi", "chi", "psi", "omega",
    ];
    let name = *NAMES.get(i as usize)?;
    let latin = match name {
        "alpha" => Some('A'),
        "beta" => Some('B'),
        "epsilon" => Some('E'),
        "zeta" => Some('Z'),
        "eta" => Some('H'),
        "iota" => Some('I'),
        "kappa" => Some('K'),
        "mu" => Some('M'),
        "nu" => Some('N'),
        "omicron" => Some('O'),
        "rho" => Some('P'),
        "tau" => Some('T'),
        "chi" => Some('X'),
        _ => None,
    };
    if capital {
        if let Some(l) = latin {
            out.push(l);
            return Some(());
        }
        if name == "varsigma" {
            return None;
        }
    } else if name == "omicron" {
        out.push('o');
        return Some(());
    }
    out.push('\\');
    if capital {
        let mut cs = name.chars();
        out.extend(cs.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(cs.as_str());
    } else {
        out.push_str(name);
    }
    out.push(' ');
    Some(())
}

/// The marker characters of the text split into tokens; `marks` gives the entry of the run
/// that holds each starting marker.
enum Tok {
    Start(MathMark),
    Sep,
    End,
    Text(String),
}

fn tokens(runs: &[(&str, Option<MathMark>)]) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    for (text, mark) in runs {
        let mut buf = String::new();
        for c in text.chars() {
            match c {
                OBJ_START => {
                    // The starting marker is a run of its own, with its kind in the file.
                    if text.chars().count() != 1 {
                        return None;
                    }
                    out.push(Tok::Start((*mark)?));
                }
                ARG_SEP | OBJ_END => {
                    if !buf.is_empty() {
                        out.push(Tok::Text(std::mem::take(&mut buf)));
                    }
                    out.push(if c == ARG_SEP { Tok::Sep } else { Tok::End });
                }
                c => buf.push(c),
            }
        }
        if !buf.is_empty() {
            out.push(Tok::Text(buf));
        }
        if out.len() > MAX_NODES * 3 {
            return None;
        }
    }
    Some(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    nodes: usize,
}

impl Parser {
    /// A sequence of text and objects, up to a separator or end marker (not consumed).
    fn seq(&mut self, depth: usize) -> Option<Vec<Node>> {
        if depth > MAX_DEPTH {
            return None;
        }
        let mut out = Vec::new();
        while let Some(tok) = self.toks.get(self.pos) {
            self.nodes += 1;
            if self.nodes > MAX_NODES {
                return None;
            }
            match tok {
                Tok::Sep | Tok::End => break,
                Tok::Text(t) => {
                    out.push(Node::Text(t.clone()));
                    self.pos += 1;
                }
                Tok::Start(mark) => {
                    let kind = kind_of(mark)?;
                    self.pos += 1;
                    let mut args = vec![self.seq(depth + 1)?];
                    loop {
                        match self.toks.get(self.pos) {
                            Some(Tok::Sep) => {
                                self.pos += 1;
                                args.push(self.seq(depth + 1)?);
                            }
                            Some(Tok::End) => {
                                self.pos += 1;
                                break;
                            }
                            _ => return None,
                        }
                    }
                    if args.len() != arity(kind) {
                        return None;
                    }
                    out.push(Node::Obj(kind, args));
                }
            }
        }
        Some(out)
    }
}

const KNOWN_FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "log", "ln", "exp", "lim", "min", "max", "det", "gcd", "deg", "sup", "inf",
];

fn latex_seq(nodes: &[Node], out: &mut String) -> Option<()> {
    for n in nodes {
        match n {
            Node::Text(t) => latex_text(t, out)?,
            Node::Obj(kind, args) => latex_obj(*kind, args, out)?,
        }
    }
    Some(())
}

fn group(nodes: &[Node], out: &mut String) -> Option<()> {
    out.push('{');
    latex_seq(nodes, out)?;
    out.push('}');
    Some(())
}

fn latex_obj(kind: ObjKind, args: &[Vec<Node>], out: &mut String) -> Option<()> {
    let arg = |i: usize| args.get(i).map(Vec::as_slice);
    match kind {
        ObjKind::Superscript | ObjKind::Subscript => {
            let mark = if kind == ObjKind::Superscript {
                '^'
            } else {
                '_'
            };
            // A base made of a bracket group stays a group (`{(x+a)}^n`).
            out.push('{');
            latex_seq(arg(0)?, out)?;
            out.push('}');
            out.push(mark);
            group(arg(1)?, out)
        }
        ObjKind::Sum => {
            out.push_str("\\sum_");
            group(arg(0)?, out)?;
            out.push('^');
            group(arg(1)?, out)?;
            out.push(' ');
            latex_seq(arg(2)?, out)
        }
        ObjKind::Delimiter(open, close) => {
            let inner = arg(0)?;
            // A binomial coefficient: brackets around a stack of two.
            if let ([Node::Obj(ObjKind::Stack, parts)], '(') = (inner, open) {
                out.push_str("\\binom");
                group(parts.first()?, out)?;
                return group(parts.get(1)?, out);
            }
            out.push_str("\\left");
            out.push(open);
            latex_seq(inner, out)?;
            out.push_str("\\right");
            out.push(close);
            Some(())
        }
        ObjKind::Stack => {
            out.push_str("\\genfrac{}{}{0pt}{}");
            group(arg(0)?, out)?;
            group(arg(1)?, out)
        }
        ObjKind::Fraction => {
            out.push_str("\\frac");
            group(arg(0)?, out)?;
            group(arg(1)?, out)
        }
        ObjKind::Function => {
            let mut name = String::new();
            for n in arg(0)? {
                match n {
                    Node::Text(t) => name.push_str(t.trim()),
                    Node::Obj(..) => return None,
                }
            }
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            if KNOWN_FUNCTIONS.contains(&name.as_str()) {
                out.push('\\');
                out.push_str(&name);
                out.push(' ');
            } else {
                out.push_str("\\operatorname{");
                out.push_str(&name);
                out.push_str("} ");
            }
            latex_seq(arg(1)?, out)
        }
    }
}

/// LaTeX for the equation made of `runs` (text and the file's entry for each run), or `None`
/// when a structure kind is not known, the structure does not parse, or a character cannot
/// be written.
pub(crate) fn to_latex(runs: &[(&str, Option<MathMark>)]) -> Option<String> {
    let toks = tokens(runs)?;
    let mut p = Parser {
        toks,
        pos: 0,
        nodes: 0,
    };
    let nodes = p.seq(0)?;
    if p.pos != p.toks.len() {
        return None;
    }
    let mut out = String::new();
    latex_seq(&nodes, &mut out)?;
    let out = out.trim().to_owned();
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(kind: u32, args: u32, ch: u16, ch2: Option<u16>) -> MathMark {
        MathMark {
            kind,
            args: Some(args),
            ch: Some(ch),
            ch2,
        }
    }

    fn plain(kind: u32) -> Option<MathMark> {
        Some(MathMark {
            kind,
            ..MathMark::default()
        })
    }

    /// A superscript object `x^2` with the runs the file has: the start marker, the first
    /// argument with its separator, and the second argument with the end marker.
    fn sup() -> Vec<(&'static str, Option<MathMark>)> {
        vec![
            ("\u{FDD0}", Some(mark(0x1F, 2, 0x5E, None))),
            ("x\u{FDEE}", plain(0x1F)),
            ("2\u{FDEF}", plain(0x1F)),
        ]
    }

    #[test]
    fn a_superscript_is_a_group_with_a_caret() {
        assert_eq!(to_latex(&sup()).as_deref(), Some("{x}^{2}"));
    }

    #[test]
    fn text_around_an_object_stays_and_italic_letters_become_letters() {
        let mut runs = vec![("\u{1D434}=\u{1D70B}", plain(0x9000_0000))];
        runs.push(("\u{FDD0}", Some(mark(0x1F, 2, 0x5E, None))));
        runs.push(("\u{1D45F}\u{FDEE}", plain(0x1F)));
        runs.push(("2\u{FDEF}", plain(0x1F)));
        assert_eq!(to_latex(&runs).as_deref(), Some("A=\\pi {r}^{2}"),);
    }

    #[test]
    fn brackets_around_a_stack_are_a_binomial() {
        let runs = vec![
            ("\u{FDD0}", Some(mark(0x0D, 1, 0x28, Some(0x29)))),
            ("\u{FDD0}", Some(mark(0x1B, 2, 0xA6, None))),
            ("n\u{FDEE}", plain(0x1B)),
            ("k\u{FDEF}", plain(0x1B)),
            ("\u{FDEF}", plain(0x0D)),
        ];
        assert_eq!(to_latex(&runs).as_deref(), Some("\\binom{n}{k}"));
    }

    #[test]
    fn a_sum_has_limits_and_a_body_and_a_function_has_a_name() {
        let runs = vec![
            ("\u{FDD0}", Some(mark(0x15, 3, 0x2211, None))),
            ("k=0\u{FDEE}", plain(0x15)),
            ("n\u{FDEE}", plain(0x15)),
            ("\u{FDD0}", Some(mark(0x11, 2, 0x2061, None))),
            ("cos\u{FDEE}", plain(0x11)),
            ("x\u{FDEF}", plain(0x11)),
            ("\u{FDEF}", plain(0x15)),
        ];
        assert_eq!(to_latex(&runs).as_deref(), Some("\\sum_{k=0}^{n} \\cos x"));
    }

    #[test]
    fn a_fraction_and_an_unknown_function_name() {
        let runs = vec![
            ("\u{FDD0}", Some(mark(0x10, 2, 0x2F, None))),
            ("a\u{FDEE}", plain(0x10)),
            ("b\u{FDEF}", plain(0x10)),
        ];
        assert_eq!(to_latex(&runs).as_deref(), Some("\\frac{a}{b}"));
        let runs = vec![
            ("\u{FDD0}", Some(mark(0x11, 2, 0x2061, None))),
            ("foo\u{FDEE}", plain(0x11)),
            ("x\u{FDEF}", plain(0x11)),
        ];
        assert_eq!(to_latex(&runs).as_deref(), Some("\\operatorname{foo} x"));
    }

    #[test]
    fn unknown_kinds_and_broken_structure_are_not_guessed() {
        // A kind code the samples do not show.
        let runs = vec![
            ("\u{FDD0}", Some(mark(0x07, 2, 0x221A, None))),
            ("a\u{FDEE}", plain(0x07)),
            ("b\u{FDEF}", plain(0x07)),
        ];
        assert_eq!(to_latex(&runs), None);
        // A start marker with no entry.
        assert_eq!(to_latex(&[("\u{FDD0}", None), ("x\u{FDEF}", None)]), None);
        // A missing end marker, and a wrong argument count.
        assert_eq!(
            to_latex(&[
                ("\u{FDD0}", Some(mark(0x1F, 2, 0x5E, None))),
                ("x\u{FDEE}", None),
                ("2", None),
            ]),
            None
        );
        assert_eq!(
            to_latex(&[
                ("\u{FDD0}", Some(mark(0x1F, 2, 0x5E, None))),
                ("x\u{FDEF}", None),
            ]),
            None
        );
        // A character that LaTeX would read as a command.
        assert_eq!(to_latex(&[("a\\b", None)]), None);
    }

    #[test]
    fn nesting_is_bounded() {
        let mut runs = Vec::new();
        for _ in 0..40 {
            runs.push(("\u{FDD0}", Some(mark(0x0D, 1, 0x28, Some(0x29)))));
        }
        runs.push(("x", None));
        for _ in 0..40 {
            runs.push(("\u{FDEF}", None));
        }
        assert_eq!(to_latex(&runs), None);
    }

    #[test]
    fn the_plain_form_has_no_markers() {
        let t = "\u{FDD0}\u{1D465}\u{FDEE}2\u{FDEF}";
        assert_eq!(plain_text(t), "(x, 2)");
        assert!(has_markers(t));
        assert!(!has_markers("x+y"));
    }
}
