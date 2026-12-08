//! Equations as OneNote keeps them: LaTeX to and from the linear form (UnicodeMath) and a
//! small tree both forms share (docs/onenote-write.md section 22.5).
//!
//! NoteCraft stores a formula as LaTeX. OneNote shows a formula built up (a fraction over a
//! line, a root sign) and keeps it either as an object structure in the text of the paragraph
//! (docs/onenote-import.md section 13.9) or, for a construct the structure samples do not show,
//! as linear text written in UnicodeMath. This module parses the LaTeX NoteCraft writes into
//! [`MathNode`]s, writes those as UnicodeMath, reads that UnicodeMath back, and writes LaTeX.
//! The writer in `notecraft-onenote-export` builds the object structure from the same nodes.
//!
//! Only a fixed vocabulary is understood (fractions, roots, scripts, big operators, brackets,
//! matrices, accents, Greek letters, common symbols). Anything else is not guessed: the parsers
//! return `None` and the caller keeps the formula as text. All recursion and sizes are bounded.

/// Deepest nesting followed.
const MAX_DEPTH: usize = 24;
/// Most nodes in one formula.
const MAX_NODES: usize = 2_000;
/// Longest source read, in bytes.
const MAX_SOURCE: usize = 4096;

/// One piece of a formula.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MathNode {
    /// Letters, digits, and symbols. Letters are plain ASCII or plain Greek here; the italic
    /// math alphabets are made when the text is written.
    Text(String),
    /// Text that stays upright (`\text`, `\mathrm`).
    Upright(String),
    /// Numerator, denominator.
    Frac(Vec<MathNode>, Vec<MathNode>),
    /// Base, exponent.
    Sup(Vec<MathNode>, Vec<MathNode>),
    /// Base, index.
    Sub(Vec<MathNode>, Vec<MathNode>),
    /// Binomial coefficient: top, bottom.
    Binom(Vec<MathNode>, Vec<MathNode>),
    /// Root: optional degree, radicand.
    Sqrt(Option<Vec<MathNode>>, Vec<MathNode>),
    /// Big operator (sum, product, integral): sign, lower limit, upper limit, body.
    Nary(char, Vec<MathNode>, Vec<MathNode>, Vec<MathNode>),
    /// Brackets: opening, closing, content.
    Delim(char, char, Vec<MathNode>),
    /// A named function and its argument (empty when none follows).
    Func(String, Vec<MathNode>),
    /// Matrix rows of cells, with the brackets around it (`'\0'` for none; cases have an open
    /// brace and no closing one).
    Matrix(Vec<Vec<Vec<MathNode>>>, char, char),
    /// A combining mark over its content.
    Accent(char, Vec<MathNode>),
}

type Seq = Vec<MathNode>;

// ----- symbol tables -----

/// LaTeX commands for symbols and their characters (also the way back).
const SYMBOLS: &[(&str, char)] = &[
    ("pm", '\u{00B1}'),
    ("mp", '\u{2213}'),
    ("times", '\u{00D7}'),
    ("div", '\u{00F7}'),
    ("cdot", '\u{22C5}'),
    ("ast", '\u{2217}'),
    ("circ", '\u{2218}'),
    ("le", '\u{2264}'),
    ("leq", '\u{2264}'),
    ("ge", '\u{2265}'),
    ("geq", '\u{2265}'),
    ("ne", '\u{2260}'),
    ("neq", '\u{2260}'),
    ("approx", '\u{2248}'),
    ("equiv", '\u{2261}'),
    ("sim", '\u{223C}'),
    ("propto", '\u{221D}'),
    ("ll", '\u{226A}'),
    ("gg", '\u{226B}'),
    ("to", '\u{2192}'),
    ("rightarrow", '\u{2192}'),
    ("leftarrow", '\u{2190}'),
    ("leftrightarrow", '\u{2194}'),
    ("Rightarrow", '\u{21D2}'),
    ("Leftarrow", '\u{21D0}'),
    ("Leftrightarrow", '\u{21D4}'),
    ("mapsto", '\u{21A6}'),
    ("infty", '\u{221E}'),
    ("in", '\u{2208}'),
    ("notin", '\u{2209}'),
    ("subset", '\u{2282}'),
    ("subseteq", '\u{2286}'),
    ("supset", '\u{2283}'),
    ("cup", '\u{222A}'),
    ("cap", '\u{2229}'),
    ("emptyset", '\u{2205}'),
    ("forall", '\u{2200}'),
    ("exists", '\u{2203}'),
    ("neg", '\u{00AC}'),
    ("land", '\u{2227}'),
    ("lor", '\u{2228}'),
    ("partial", '\u{2202}'),
    ("nabla", '\u{2207}'),
    ("angle", '\u{2220}'),
    ("perp", '\u{22A5}'),
    ("ldots", '\u{2026}'),
    ("dots", '\u{2026}'),
    ("cdots", '\u{22EF}'),
    ("ell", '\u{2113}'),
    ("hbar", '\u{210F}'),
    ("prime", '\u{2032}'),
    ("degree", '\u{00B0}'),
];

/// Greek letters by LaTeX name, in the order of the Unicode block (alpha is index 0, the final
/// sigma is 17).
const GREEK: [&str; 25] = [
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
    "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "varsigma", "sigma", "tau", "upsilon",
    "phi", "chi", "psi", "omega",
];

/// Capital Greek letters that have a command (the others look like Latin capitals).
const GREEK_CAPS: &[(&str, char)] = &[
    ("Gamma", '\u{0393}'),
    ("Delta", '\u{0394}'),
    ("Theta", '\u{0398}'),
    ("Lambda", '\u{039B}'),
    ("Xi", '\u{039E}'),
    ("Pi", '\u{03A0}'),
    ("Sigma", '\u{03A3}'),
    ("Upsilon", '\u{03A5}'),
    ("Phi", '\u{03A6}'),
    ("Psi", '\u{03A8}'),
    ("Omega", '\u{03A9}'),
];

/// Variant letter commands written as the plain letter.
const GREEK_VARIANTS: &[(&str, &str)] = &[
    ("varepsilon", "epsilon"),
    ("vartheta", "theta"),
    ("varphi", "phi"),
    ("varrho", "rho"),
    ("varpi", "pi"),
];

/// Function names that take the next operand.
const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "log", "ln", "exp", "lim", "min", "max", "det", "gcd", "deg", "sup", "inf", "arg", "dim",
    "ker", "Pr",
];

/// Big operators: command, sign.
const NARY: &[(&str, char)] = &[
    ("sum", '\u{2211}'),
    ("prod", '\u{220F}'),
    ("int", '\u{222B}'),
    ("oint", '\u{222E}'),
    ("iint", '\u{222C}'),
    ("iiint", '\u{222D}'),
    ("bigcup", '\u{22C3}'),
    ("bigcap", '\u{22C2}'),
];

/// Accent commands and the combining mark they stand for.
const ACCENTS: &[(&str, char)] = &[
    ("hat", '\u{0302}'),
    ("widehat", '\u{0302}'),
    ("tilde", '\u{0303}'),
    ("widetilde", '\u{0303}'),
    ("bar", '\u{0304}'),
    ("overline", '\u{0305}'),
    ("vec", '\u{20D7}'),
    ("dot", '\u{0307}'),
    ("ddot", '\u{0308}'),
];

/// Letters of a blackboard bold alphabet that exist as their own characters.
const BLACKBOARD: &[(char, char)] = &[
    ('R', '\u{211D}'),
    ('N', '\u{2115}'),
    ('Z', '\u{2124}'),
    ('Q', '\u{211A}'),
    ('C', '\u{2102}'),
    ('P', '\u{2119}'),
];

fn symbol_char(name: &str) -> Option<char> {
    SYMBOLS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

fn symbol_name(c: char) -> Option<&'static str> {
    // The first name listed for a character is the one written.
    SYMBOLS.iter().find(|(_, s)| *s == c).map(|(n, _)| *n)
}

fn greek_lower(name: &str) -> Option<char> {
    let name = GREEK_VARIANTS
        .iter()
        .find(|(v, _)| *v == name)
        .map_or(name, |(_, n)| *n);
    let i = GREEK.iter().position(|g| *g == name)?;
    char::from_u32(0x03B1 + u32::try_from(i).ok()?)
}

fn greek_name(c: char) -> Option<&'static str> {
    let n = c as u32;
    if (0x03B1..=0x03C9).contains(&n) {
        return GREEK.get((n - 0x03B1) as usize).copied();
    }
    GREEK_CAPS.iter().find(|(_, g)| *g == c).map(|(n, _)| *n)
}

/// A math italic letter (Latin or Greek, small or capital) as its plain letter.
pub fn plain_letter(c: char) -> char {
    let n = c as u32;
    match n {
        0x1D434..=0x1D44D => char::from_u32(u32::from(b'A') + (n - 0x1D434)).unwrap_or(c),
        0x1D44E..=0x1D467 if n != 0x1D455 => {
            char::from_u32(u32::from(b'a') + (n - 0x1D44E)).unwrap_or(c)
        }
        0x210E => 'h',
        0x1D6FC..=0x1D714 => char::from_u32(0x03B1 + (n - 0x1D6FC)).unwrap_or(c),
        0x1D6E2..=0x1D6FA => char::from_u32(0x0391 + (n - 0x1D6E2)).unwrap_or(c),
        0x2212 => '-',
        _ => c,
    }
}

/// A plain letter as the math italic letter OneNote shows (digits, capitals Greek, and symbols
/// stay as they are).
pub fn italic_letter(c: char) -> char {
    let n = c as u32;
    match c {
        'h' => '\u{210E}',
        'a'..='z' => char::from_u32(0x1D44E + (n - u32::from(b'a'))).unwrap_or(c),
        'A'..='Z' => char::from_u32(0x1D434 + (n - u32::from(b'A'))).unwrap_or(c),
        '\u{03B1}'..='\u{03C9}' => char::from_u32(0x1D6FC + (n - 0x03B1)).unwrap_or(c),
        _ => c,
    }
}

/// Text as the characters OneNote writes: italic letters and the true minus sign.
pub fn italicize(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c == '-' {
                '\u{2212}'
            } else {
                italic_letter(c)
            }
        })
        .collect()
}

// ----- LaTeX reader -----

struct Reader {
    s: Vec<char>,
    i: usize,
    depth: usize,
    nodes: usize,
}

/// What ends a run of items.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Eof,
    Brace,
    Right,
    Cell,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn starts(&self, word: &str) -> bool {
        word.chars()
            .enumerate()
            .all(|(k, c)| self.s.get(self.i + k) == Some(&c))
    }

    fn bump_node(&mut self) -> Option<()> {
        self.nodes += 1;
        (self.nodes <= MAX_NODES).then_some(())
    }

    /// A command name after the backslash: letters, or one other character.
    fn command(&mut self) -> Option<String> {
        let first = self.peek()?;
        self.i += 1;
        if !first.is_ascii_alphabetic() {
            return Some(first.to_string());
        }
        let mut name = first.to_string();
        while let Some(c) = self.peek().filter(char::is_ascii_alphabetic) {
            name.push(c);
            self.i += 1;
        }
        Some(name)
    }

    /// Items up to `end` (not consumed).
    fn seq(&mut self, end: End) -> Option<Seq> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let mut out: Seq = Vec::new();
        loop {
            self.skip_space();
            let Some(c) = self.peek() else {
                if end == End::Eof || end == End::Cell {
                    break;
                }
                return None;
            };
            match (c, end) {
                ('}', End::Brace) => break,
                ('}', _) => return None,
                ('&', End::Cell) => break,
                ('&', _) => return None,
                ('\\', _) if self.s.get(self.i + 1) == Some(&'\\') => {
                    if end == End::Cell {
                        break;
                    }
                    return None;
                }
                ('\\', End::Right) if self.starts("\\right") => break,
                ('\\', End::Cell) if self.starts("\\end") => break,
                ('^' | '_', _) => return None,
                _ => {}
            }
            let item = self.item()?;
            out.extend(item);
        }
        self.depth -= 1;
        Some(out)
    }

    /// One item: an atom with the scripts after it.
    fn item(&mut self) -> Option<Seq> {
        self.bump_node()?;
        let base = self.atom()?;
        let mut sub: Option<Seq> = None;
        let mut sup: Option<Seq> = None;
        loop {
            self.skip_space();
            match self.peek() {
                Some('^') if sup.is_none() => {
                    self.i += 1;
                    sup = Some(self.arg()?);
                }
                Some('_') if sub.is_none() => {
                    self.i += 1;
                    sub = Some(self.arg()?);
                }
                Some('\'') => {
                    self.i += 1;
                    let prime = vec![MathNode::Text("\u{2032}".to_owned())];
                    sup = Some(match sup.take() {
                        Some(mut s) => {
                            s.extend(prime);
                            s
                        }
                        None => prime,
                    });
                }
                _ => break,
            }
        }
        // A big operator takes its limits as its own and the rest of the line as its body.
        if let [MathNode::Nary(sign, _, _, body)] = base.as_slice() {
            if body.is_empty() {
                let rest = self.body_after_nary()?;
                return Some(vec![MathNode::Nary(
                    *sign,
                    sub.unwrap_or_default(),
                    sup.unwrap_or_default(),
                    rest,
                )]);
            }
        }
        if sub.is_some() && sup.is_some() {
            let (sub, sup) = (sub.unwrap_or_default(), sup.unwrap_or_default());
            return Some(vec![MathNode::Sup(vec![MathNode::Sub(base, sub)], sup)]);
        }
        if let Some(s) = sub {
            return Some(vec![MathNode::Sub(base, s)]);
        }
        if let Some(s) = sup {
            return Some(vec![MathNode::Sup(base, s)]);
        }
        Some(base)
    }

    /// The body of a big operator: every item up to the end of the group.
    fn body_after_nary(&mut self) -> Option<Seq> {
        let end = if self.depth_end_is_brace() {
            End::Brace
        } else {
            End::Eof
        };
        // Stop at whatever closes the group this operator is in, without consuming it.
        let mut out = Vec::new();
        loop {
            self.skip_space();
            match self.peek() {
                None => break,
                Some('}') if end == End::Brace => break,
                Some('&') => break,
                Some('\\')
                    if self.starts("\\right") || self.starts("\\end") || self.starts("\\\\") =>
                {
                    break
                }
                Some(')' | ']') if self.closing_ahead() => break,
                _ => {}
            }
            out.extend(self.item()?);
        }
        Some(out)
    }

    fn depth_end_is_brace(&self) -> bool {
        // Count unmatched braces before this point: inside a brace group the body stops at `}`.
        let mut open = 0i32;
        let mut k = 0;
        while k < self.i {
            match self.s.get(k) {
                Some('\\') => k += 1,
                Some('{') => open += 1,
                Some('}') => open -= 1,
                _ => {}
            }
            k += 1;
        }
        open > 0
    }

    /// Whether a `)` or `]` here closes a bracket opened before the operator (so the body of
    /// the operator ends in front of it).
    fn closing_ahead(&self) -> bool {
        let Some(&c) = self.s.get(self.i) else {
            return false;
        };
        let open = if c == ')' { '(' } else { '[' };
        let mut balance = 0i32;
        for k in 0..self.i {
            match self.s.get(k) {
                Some(&o) if o == open => balance += 1,
                Some(&x) if x == c => balance -= 1,
                _ => {}
            }
        }
        balance > 0
    }

    /// The argument of a script or a command: a group, a command, or one character.
    fn arg(&mut self) -> Option<Seq> {
        self.skip_space();
        match self.peek()? {
            '{' => {
                self.i += 1;
                let inner = self.seq(End::Brace)?;
                self.i += 1;
                Some(inner)
            }
            '\\' => {
                self.bump_node()?;
                self.atom()
            }
            c if c.is_ascii_digit() => {
                self.i += 1;
                Some(vec![MathNode::Text(c.to_string())])
            }
            c if c.is_alphabetic() => {
                self.i += 1;
                Some(vec![MathNode::Text(c.to_string())])
            }
            '+' | '-' | '=' | '<' | '>' | '*' | '\'' | '/' | '|' | ',' | '.' | '(' | ')' | '['
            | ']' => {
                self.i += 1;
                Some(vec![MathNode::Text(
                    if self.s.get(self.i - 1) == Some(&'-') {
                        "-".to_owned()
                    } else {
                        self.s
                            .get(self.i - 1)
                            .map(char::to_string)
                            .unwrap_or_default()
                    },
                )])
            }
            _ => None,
        }
    }

    /// The text in braces after a command such as `\text`.
    fn raw_group(&mut self) -> Option<String> {
        self.skip_space();
        if self.peek()? != '{' {
            return None;
        }
        self.i += 1;
        let mut depth = 1;
        let mut out = String::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '{' => {
                    depth += 1;
                    out.push(c);
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(out);
                    }
                    out.push(c);
                }
                '\\' | '^' | '_' | '$' | '&' => return None,
                _ => out.push(c),
            }
        }
        None
    }

    fn atom(&mut self) -> Option<Seq> {
        let c = self.peek()?;
        match c {
            '{' => {
                self.i += 1;
                let inner = self.seq(End::Brace)?;
                self.i += 1;
                Some(inner)
            }
            '(' | '[' => {
                let close = if c == '(' { ')' } else { ']' };
                if self.matching(c, close) {
                    self.i += 1;
                    let inner = self.seq_until_close(close)?;
                    Some(vec![MathNode::Delim(c, close, inner)])
                } else {
                    self.i += 1;
                    Some(vec![MathNode::Text(c.to_string())])
                }
            }
            '0'..='9' => {
                let mut n = String::new();
                while let Some(d) = self.peek().filter(|d| d.is_ascii_digit() || *d == '.') {
                    if d == '.' && !self.s.get(self.i + 1).is_some_and(char::is_ascii_digit) {
                        break;
                    }
                    n.push(d);
                    self.i += 1;
                }
                Some(vec![MathNode::Text(n)])
            }
            '\\' => {
                self.i += 1;
                self.command_atom()
            }
            '+' | '-' | '=' | '<' | '>' | '*' | '/' | '|' | ',' | '.' | ';' | ':' | '!' | '?'
            | ')' | ']' => {
                self.i += 1;
                Some(vec![MathNode::Text(c.to_string())])
            }
            '~' => {
                self.i += 1;
                Some(vec![MathNode::Text(" ".to_owned())])
            }
            c if c.is_alphabetic() => {
                self.i += 1;
                Some(vec![MathNode::Text(c.to_string())])
            }
            _ => None,
        }
    }

    /// Whether `open` at the cursor has a matching `close` later.
    fn matching(&self, open: char, close: char) -> bool {
        let mut depth = 0i32;
        for &c in self.s.get(self.i..).unwrap_or(&[]) {
            if c == open {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return true;
                }
            }
        }
        false
    }

    /// Items up to the `close` that matches the bracket just read; consumes the `close`.
    fn seq_until_close(&mut self, close: char) -> Option<Seq> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let mut out = Vec::new();
        loop {
            self.skip_space();
            match self.peek() {
                None => return None,
                Some(c) if c == close => {
                    self.i += 1;
                    break;
                }
                Some('}' | '&') => return None,
                Some('\\') if self.s.get(self.i + 1) == Some(&'\\') => return None,
                Some('^' | '_') => return None,
                _ => {}
            }
            out.extend(self.item()?);
        }
        self.depth -= 1;
        Some(out)
    }

    fn command_atom(&mut self) -> Option<Seq> {
        let name = self.command()?;
        let n = name.as_str();
        let one = |t: String| Some(vec![MathNode::Text(t)]);
        match n {
            "frac" | "dfrac" | "tfrac" => {
                let a = self.arg()?;
                let b = self.arg()?;
                Some(vec![MathNode::Frac(a, b)])
            }
            "binom" | "dbinom" | "tbinom" => {
                let a = self.arg()?;
                let b = self.arg()?;
                Some(vec![MathNode::Binom(a, b)])
            }
            "sqrt" => {
                self.skip_space();
                let degree = if self.peek() == Some('[') {
                    self.i += 1;
                    let d = self.seq_until_close(']')?;
                    Some(d)
                } else {
                    None
                };
                let body = self.arg()?;
                Some(vec![MathNode::Sqrt(degree, body)])
            }
            "left" => {
                let open = self.delim_char()?;
                let inner = self.seq(End::Right)?;
                if !self.starts("\\right") {
                    return None;
                }
                self.i += "\\right".len();
                let close = self.delim_char()?;
                let ok = matches!(
                    (open, close),
                    ('(', ')') | ('[', ']') | ('|', '|') | ('{', '}') | ('\u{27E8}', '\u{27E9}')
                );
                ok.then(|| vec![MathNode::Delim(open, close, inner)])
            }
            "text" | "mathrm" | "textrm" | "mbox" => {
                let t = self.raw_group()?;
                Some(vec![MathNode::Upright(t)])
            }
            "operatorname" => {
                let t = self.raw_group()?;
                if t.is_empty() || !t.chars().all(|c| c.is_ascii_alphabetic()) {
                    return None;
                }
                let arg = self.func_arg()?;
                Some(vec![MathNode::Func(t, arg)])
            }
            "mathbb" => {
                let t = self.raw_group()?;
                let mut out = String::new();
                for c in t.chars() {
                    out.push(
                        BLACKBOARD
                            .iter()
                            .find(|(l, _)| *l == c)
                            .map_or(c, |(_, b)| *b),
                    );
                }
                one(out)
            }
            "mathbf" | "mathit" | "mathcal" | "boldsymbol" | "mathsf" | "mathtt" => {
                // The style is dropped; the content stays.
                self.arg()
            }
            "begin" => self.environment(),
            "," | ";" | ":" | " " | "quad" | "qquad" => one(" ".to_owned()),
            "!" => Some(Vec::new()),
            "{" | "}" => one(n.to_owned()),
            "%" | "#" | "&" | "$" => one(n.to_owned()),
            _ => {
                if let Some((_, sign)) = NARY.iter().find(|(c, _)| *c == n) {
                    return Some(vec![MathNode::Nary(
                        *sign,
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    )]);
                }
                if FUNCTIONS.contains(&n) {
                    let arg = if n == "lim" {
                        Vec::new()
                    } else {
                        self.func_arg()?
                    };
                    return Some(vec![MathNode::Func(n.to_owned(), arg)]);
                }
                if let Some((_, mark)) = ACCENTS.iter().find(|(c, _)| *c == n) {
                    let inner = self.arg()?;
                    return Some(vec![MathNode::Accent(*mark, inner)]);
                }
                if let Some(c) = greek_lower(n) {
                    return one(c.to_string());
                }
                if let Some((_, c)) = GREEK_CAPS.iter().find(|(g, _)| *g == n) {
                    return one(c.to_string());
                }
                symbol_char(n).and_then(|c| one(c.to_string()))
            }
        }
    }

    /// The operand of a function: the next item, with its scripts, if there is one.
    fn func_arg(&mut self) -> Option<Seq> {
        self.skip_space();
        match self.peek() {
            None | Some('}' | '&' | ')' | ']' | '+' | '-' | '=' | '<' | '>' | ',' | ';') => {
                Some(Vec::new())
            }
            Some('^' | '_') => Some(Vec::new()),
            Some('\\') if self.starts("\\right") || self.starts("\\end") || self.starts("\\\\") => {
                Some(Vec::new())
            }
            _ => self.item(),
        }
    }

    fn delim_char(&mut self) -> Option<char> {
        self.skip_space();
        let c = self.peek()?;
        self.i += 1;
        match c {
            '(' | ')' | '[' | ']' | '|' => Some(c),
            '\\' => {
                let name = self.command()?;
                match name.as_str() {
                    "{" => Some('{'),
                    "}" => Some('}'),
                    "langle" => Some('\u{27E8}'),
                    "rangle" => Some('\u{27E9}'),
                    "|" | "vert" => Some('|'),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn environment(&mut self) -> Option<Seq> {
        let env = self.raw_group()?;
        let (open, close) = match env.as_str() {
            "matrix" => ('\0', '\0'),
            "pmatrix" => ('(', ')'),
            "bmatrix" => ('[', ']'),
            "vmatrix" => ('|', '|'),
            "cases" => ('{', '\0'),
            _ => return None,
        };
        let mut rows: Vec<Vec<Seq>> = Vec::new();
        let mut row: Vec<Seq> = Vec::new();
        loop {
            let cell = self.seq(End::Cell)?;
            row.push(cell);
            self.skip_space();
            if self.peek() == Some('&') {
                self.i += 1;
            } else if self.starts("\\\\") {
                self.i += 2;
                rows.push(std::mem::take(&mut row));
            } else if self.starts("\\end") {
                self.i += 4;
                let name = self.raw_group()?;
                if name != env {
                    return None;
                }
                let all_empty = row.iter().all(Vec::is_empty);
                if !(all_empty && !rows.is_empty()) {
                    rows.push(row);
                }
                break;
            } else {
                return None;
            }
            if rows.len() > 64 {
                return None;
            }
        }
        if rows.is_empty() || rows.iter().any(|r| r.len() > 64) {
            return None;
        }
        Some(vec![MathNode::Matrix(rows, open, close)])
    }
}

/// Parse LaTeX math (the source between the dollar signs) into nodes. `None` when it uses
/// something this does not know or is too big.
pub fn parse_latex(src: &str) -> Option<Vec<MathNode>> {
    if src.len() > MAX_SOURCE || src.trim().is_empty() {
        return None;
    }
    let mut r = Reader {
        s: src.chars().collect(),
        i: 0,
        depth: 0,
        nodes: 0,
    };
    let nodes = r.seq(End::Eof)?;
    (r.i >= r.s.len() && !nodes.is_empty()).then_some(nodes)
}

// ----- UnicodeMath writer -----

/// Operators written as themselves in a text node, and the combining marks.
fn is_atomic(seq: &[MathNode]) -> bool {
    match seq {
        [MathNode::Text(t)] => {
            t.chars().count() == 1 || t.chars().all(|c| c.is_ascii_digit() || c == '.')
        }
        [MathNode::Upright(t)] => t.chars().count() == 1,
        [MathNode::Delim(..) | MathNode::Func(..) | MathNode::Matrix(..)] => true,
        _ => false,
    }
}

fn um_seq(seq: &[MathNode], out: &mut String) {
    for n in seq {
        um_node(n, out);
    }
}

/// An operand: bare when it is one atom, else in parentheses.
fn um_operand(seq: &[MathNode], out: &mut String) {
    if is_atomic(seq) && !matches!(seq, [MathNode::Delim(..)]) {
        um_seq(seq, out);
    } else {
        out.push('(');
        um_seq(seq, out);
        out.push(')');
    }
}

fn um_node(n: &MathNode, out: &mut String) {
    match n {
        MathNode::Text(t) => out.push_str(&italicize(t)),
        MathNode::Upright(t) => out.push_str(t),
        MathNode::Frac(a, b) => {
            out.push('(');
            um_seq(a, out);
            out.push_str(")/(");
            um_seq(b, out);
            out.push(')');
        }
        MathNode::Sup(b, e) => {
            um_base(b, out);
            out.push('^');
            um_operand(e, out);
        }
        MathNode::Sub(b, i) => {
            um_base(b, out);
            out.push('_');
            um_operand(i, out);
        }
        MathNode::Binom(a, b) => {
            out.push('(');
            um_seq(a, out);
            out.push('\u{00A6}');
            um_seq(b, out);
            out.push(')');
        }
        MathNode::Sqrt(degree, body) => {
            out.push('\u{221A}');
            out.push('(');
            if let Some(d) = degree {
                um_seq(d, out);
                out.push('&');
            }
            um_seq(body, out);
            out.push(')');
        }
        MathNode::Nary(sign, lo, hi, body) => {
            out.push(*sign);
            if !lo.is_empty() {
                out.push('_');
                um_operand(lo, out);
            }
            if !hi.is_empty() {
                out.push('^');
                um_operand(hi, out);
            }
            out.push('\u{2592}');
            um_operand(body, out);
        }
        MathNode::Delim(open, close, inner) => {
            out.push(*open);
            um_seq(inner, out);
            out.push(*close);
        }
        MathNode::Func(name, arg) => {
            out.push_str(name);
            out.push('\u{2061}');
            um_seq(arg, out);
        }
        MathNode::Matrix(rows, open, close) => {
            if *open != '\0' && *open != '{' {
                out.push(*open);
            }
            out.push(if *open == '{' { '\u{2588}' } else { '\u{25A0}' });
            out.push('(');
            for (ri, row) in rows.iter().enumerate() {
                if ri > 0 {
                    out.push('@');
                }
                for (ci, cell) in row.iter().enumerate() {
                    if ci > 0 {
                        out.push('&');
                    }
                    um_seq(cell, out);
                }
            }
            out.push(')');
            if *close != '\0' {
                out.push(*close);
            }
        }
        MathNode::Accent(mark, inner) => {
            for n in inner {
                match n {
                    MathNode::Text(t) => {
                        for c in t.chars() {
                            out.push(italic_letter(c));
                            out.push(*mark);
                        }
                    }
                    other => {
                        um_node(other, out);
                        out.push(*mark);
                    }
                }
            }
        }
    }
}

/// The base of a script: an operand that is not a group keeps its own form.
fn um_base(b: &[MathNode], out: &mut String) {
    if is_atomic(b) || matches!(b, [MathNode::Sub(..) | MathNode::Sup(..)]) {
        um_seq(b, out);
    } else {
        out.push('(');
        um_seq(b, out);
        out.push(')');
    }
}

/// UnicodeMath text for nodes.
pub fn to_unicodemath(nodes: &[MathNode]) -> String {
    let mut out = String::new();
    um_seq(nodes, &mut out);
    out
}

/// UnicodeMath for a LaTeX formula, or `None` when the LaTeX is not understood.
pub fn latex_to_unicodemath(src: &str) -> Option<String> {
    parse_latex(src).map(|n| to_unicodemath(&n))
}

// ----- UnicodeMath reader -----

struct Um {
    s: Vec<char>,
    i: usize,
    depth: usize,
    nodes: usize,
}

fn is_combining(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x20D0..=0x20FF)
}

impl Um {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn bump(&mut self) -> Option<()> {
        self.nodes += 1;
        (self.nodes <= MAX_NODES).then_some(())
    }

    /// Items up to `stop` (not consumed). `stop` of `'\0'` reads to the end.
    fn seq(&mut self, stops: &[char]) -> Option<Seq> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let mut out: Seq = Vec::new();
        while let Some(c) = self.peek() {
            if stops.contains(&c) {
                break;
            }
            self.bump()?;
            match c {
                '^' | '_' => {
                    self.i += 1;
                    let arg = self.operand()?;
                    let base = out.pop()?;
                    let base = vec![base];
                    out.push(if c == '^' {
                        MathNode::Sup(base, arg)
                    } else {
                        MathNode::Sub(base, arg)
                    });
                }
                '/' => {
                    self.i += 1;
                    let den = self.operand()?;
                    let num = out.pop()?;
                    let num = match num {
                        MathNode::Delim('(', ')', inner) => inner,
                        other => vec![other],
                    };
                    out.push(MathNode::Frac(num, den));
                }
                '\u{00A6}' => return None,
                c if is_combining(c) => {
                    self.i += 1;
                    let base = out.pop()?;
                    out.push(match base {
                        MathNode::Accent(m, inner) if m == c => MathNode::Accent(m, inner),
                        other => MathNode::Accent(c, vec![other]),
                    });
                }
                _ => {
                    let term = self.term()?;
                    out.extend(term);
                }
            }
        }
        self.depth -= 1;
        Some(out)
    }

    /// One operand: a parenthesized group (parentheses dropped) or one token.
    fn operand(&mut self) -> Option<Seq> {
        match self.peek()? {
            '(' => {
                self.i += 1;
                let inner = self.seq(&[')'])?;
                if self.peek()? != ')' {
                    return None;
                }
                self.i += 1;
                Some(inner)
            }
            _ => {
                let t = self.term()?;
                // A single token: a number, a letter, or one object.
                Some(t)
            }
        }
    }

    fn group_args(&mut self) -> Option<Vec<Seq>> {
        // After `(`: cells split by `&`.
        let mut cells = Vec::new();
        loop {
            cells.push(self.seq(&['&', ')', '@'])?);
            match self.peek()? {
                '&' => self.i += 1,
                _ => break,
            }
        }
        Some(cells)
    }

    fn term(&mut self) -> Option<Seq> {
        let c = self.peek()?;
        match c {
            '(' | '[' => {
                let close = if c == '(' { ')' } else { ']' };
                self.i += 1;
                let save = self.i;
                let inner = self.seq(&[close, '\u{00A6}'])?;
                match self.peek()? {
                    '\u{00A6}' if c == '(' => {
                        self.i += 1;
                        let bottom = self.seq(&[close])?;
                        self.i += 1;
                        Some(vec![MathNode::Binom(inner, bottom)])
                    }
                    ch if ch == close => {
                        self.i += 1;
                        Some(vec![MathNode::Delim(c, close, inner)])
                    }
                    _ => {
                        self.i = save;
                        None
                    }
                }
            }
            '|' => {
                self.i += 1;
                Some(vec![MathNode::Text("|".to_owned())])
            }
            '\u{221A}' => {
                self.i += 1;
                if self.peek() == Some('(') {
                    self.i += 1;
                    let first = self.seq(&['&', ')'])?;
                    let node = if self.peek()? == '&' {
                        self.i += 1;
                        let body = self.seq(&[')'])?;
                        MathNode::Sqrt(Some(first), body)
                    } else {
                        MathNode::Sqrt(None, first)
                    };
                    if self.peek()? != ')' {
                        return None;
                    }
                    self.i += 1;
                    Some(vec![node])
                } else {
                    let inner = self.term()?;
                    Some(vec![MathNode::Sqrt(None, inner)])
                }
            }
            '\u{25A0}' | '\u{2588}' => {
                self.i += 1;
                if self.peek()? != '(' {
                    return None;
                }
                self.i += 1;
                let mut rows: Vec<Vec<Seq>> = Vec::new();
                loop {
                    rows.push(self.group_args()?);
                    match self.peek()? {
                        '@' => self.i += 1,
                        ')' => {
                            self.i += 1;
                            break;
                        }
                        _ => return None,
                    }
                    if rows.len() > 64 {
                        return None;
                    }
                }
                let cases = c == '\u{2588}';
                Some(vec![MathNode::Matrix(
                    rows,
                    if cases { '{' } else { '\0' },
                    '\0',
                )])
            }
            c if NARY.iter().any(|(_, s)| *s == c) => {
                self.i += 1;
                let mut lo = Vec::new();
                let mut hi = Vec::new();
                loop {
                    match self.peek() {
                        Some('_') => {
                            self.i += 1;
                            lo = self.operand()?;
                        }
                        Some('^') => {
                            self.i += 1;
                            hi = self.operand()?;
                        }
                        _ => break,
                    }
                }
                let mut body = Vec::new();
                if self.peek() == Some('\u{2592}') {
                    self.i += 1;
                    body = self.operand()?;
                }
                Some(vec![MathNode::Nary(c, lo, hi, body)])
            }
            '\u{2061}' | '\u{2062}' | '\u{2063}' | '\u{200B}' => {
                self.i += 1;
                Some(Vec::new())
            }
            ')' | ']' | '}' | '@' | '&' | '\u{2592}' | '\\' | '{' => {
                // `{` opens cases only after a block sign, so a stray one is not guessed.
                self.i += 1;
                if c == '{' {
                    return Some(vec![MathNode::Text("{".to_owned())]);
                }
                None
            }
            c if c.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(d) = self.peek().filter(|d| d.is_ascii_digit() || *d == '.') {
                    if d == '.' && !self.s.get(self.i + 1).is_some_and(char::is_ascii_digit) {
                        break;
                    }
                    n.push(d);
                    self.i += 1;
                }
                Some(vec![MathNode::Text(n)])
            }
            c if c.is_alphabetic() => {
                // A run of ASCII letters that names a function is one.
                let mut word = String::new();
                let mut k = self.i;
                while let Some(&l) = self.s.get(k).filter(|l| l.is_ascii_alphabetic()) {
                    word.push(l);
                    k += 1;
                }
                if self.s.get(k) == Some(&'\u{2061}') && FUNCTIONS.contains(&word.as_str()) {
                    self.i = k + 1;
                    let arg = if self.peek().is_some_and(|c| {
                        !matches!(
                            c,
                            ')' | ']' | '+' | '=' | '<' | '>' | '^' | '_' | '/' | '&' | '@'
                        )
                    }) {
                        self.term_with_scripts()?
                    } else {
                        Vec::new()
                    };
                    return Some(vec![MathNode::Func(word, arg)]);
                }
                if word.len() > 1 && !word.chars().any(|c| !c.is_ascii_lowercase()) {
                    // Upright words are written as they are.
                    if self.s.get(self.i).is_some_and(char::is_ascii_alphabetic) {
                        self.i += word.len();
                        return Some(vec![MathNode::Upright(word)]);
                    }
                }
                self.i += 1;
                Some(vec![MathNode::Text(plain_letter(c).to_string())])
            }
            c => {
                self.i += 1;
                Some(vec![MathNode::Text(plain_letter(c).to_string())])
            }
        }
    }

    /// One token and the scripts that follow it (the argument of a function).
    fn term_with_scripts(&mut self) -> Option<Seq> {
        let mut t = self.term()?;
        while let Some(c @ ('^' | '_')) = self.peek() {
            self.i += 1;
            let arg = self.operand()?;
            let base = std::mem::take(&mut t);
            t = vec![if c == '^' {
                MathNode::Sup(base, arg)
            } else {
                MathNode::Sub(base, arg)
            }];
        }
        Some(t)
    }
}

/// Parse UnicodeMath text into nodes; `None` when it is not in the vocabulary of this module
/// (the caller keeps the text as it is).
pub fn parse_unicodemath(text: &str) -> Option<Vec<MathNode>> {
    if text.len() > MAX_SOURCE || text.trim().is_empty() {
        return None;
    }
    let mut p = Um {
        s: text.chars().collect(),
        i: 0,
        depth: 0,
        nodes: 0,
    };
    let nodes = p.seq(&[])?;
    (p.i >= p.s.len() && !nodes.is_empty()).then_some(nodes)
}

// ----- LaTeX writer -----

struct Tex {
    out: String,
    /// The last thing written was a command that a letter must not run into.
    command: bool,
}

impl Tex {
    fn raw(&mut self, s: &str) {
        if self.command && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.out.push(' ');
        }
        self.out.push_str(s);
        self.command = false;
    }

    fn cmd(&mut self, name: &str) {
        self.raw("\\");
        self.out.push_str(name);
        self.command = true;
    }

    fn text(&mut self, t: &str) {
        for c in t.chars() {
            if let Some(name) = greek_name(c) {
                self.cmd(name);
            } else if let Some(name) = symbol_name(c) {
                self.cmd(name);
            } else if let Some((l, _)) = BLACKBOARD.iter().find(|(_, b)| *b == c) {
                self.raw("\\mathbb{");
                self.out.push(*l);
                self.out.push('}');
            } else if matches!(c, '{' | '}' | '%' | '#' | '&' | '$') {
                self.raw("\\");
                self.out.push(c);
            } else if c == '\u{2212}' {
                self.raw("-");
            } else if let Some(n) = NARY.iter().find(|(_, s)| *s == c).map(|(n, _)| *n) {
                self.cmd(n);
            } else {
                let mut b = [0u8; 4];
                self.raw(c.encode_utf8(&mut b));
            }
        }
    }

    fn group(&mut self, seq: &[MathNode]) {
        self.raw("{");
        self.seq(seq);
        self.raw("}");
    }

    /// A script argument: bare for one character, else braces.
    fn script(&mut self, seq: &[MathNode]) {
        let mut probe = Tex {
            out: String::new(),
            command: false,
        };
        probe.seq(seq);
        if probe.out.chars().count() == 1 && !probe.out.starts_with('\\') {
            self.raw(&probe.out.clone());
        } else {
            self.group(seq);
        }
    }

    fn base(&mut self, seq: &[MathNode]) {
        match seq {
            [MathNode::Text(t)] if t.chars().count() == 1 => self.seq(seq),
            [MathNode::Delim(..) | MathNode::Sub(..) | MathNode::Sup(..) | MathNode::Func(..)] => {
                self.seq(seq)
            }
            [MathNode::Text(t)] if t.chars().all(|c| c.is_ascii_digit() || c == '.') => {
                self.seq(seq)
            }
            _ => self.group(seq),
        }
    }

    fn seq(&mut self, seq: &[MathNode]) {
        for n in seq {
            self.node(n);
        }
    }

    fn node(&mut self, n: &MathNode) {
        match n {
            MathNode::Text(t) => self.text(t),
            MathNode::Upright(t) => {
                self.raw("\\text{");
                self.out.push_str(t);
                self.out.push('}');
            }
            MathNode::Frac(a, b) => {
                self.cmd("frac");
                self.group(a);
                self.group(b);
            }
            MathNode::Sup(b, e) => {
                self.base(b);
                if matches!(e.as_slice(), [MathNode::Text(t)] if t == "\u{2032}") {
                    self.raw("'");
                    return;
                }
                self.raw("^");
                self.script(e);
            }
            MathNode::Sub(b, i) => {
                self.base(b);
                self.raw("_");
                self.script(i);
            }
            MathNode::Binom(a, b) => {
                self.cmd("binom");
                self.group(a);
                self.group(b);
            }
            MathNode::Sqrt(degree, body) => {
                self.cmd("sqrt");
                if let Some(d) = degree {
                    self.raw("[");
                    self.seq(d);
                    self.raw("]");
                }
                self.group(body);
            }
            MathNode::Nary(sign, lo, hi, body) => {
                self.text(&sign.to_string());
                if !lo.is_empty() {
                    self.raw("_");
                    self.script(lo);
                }
                if !hi.is_empty() {
                    self.raw("^");
                    self.script(hi);
                }
                if !body.is_empty() {
                    self.raw(" ");
                    self.seq(body);
                }
            }
            MathNode::Delim(open, close, inner) => match (open, close) {
                ('(', ')') | ('[', ']') => {
                    self.raw(&open.to_string());
                    self.seq(inner);
                    self.raw(&close.to_string());
                }
                _ => {
                    self.cmd("left");
                    self.delim(*open);
                    self.seq(inner);
                    self.cmd("right");
                    self.delim(*close);
                }
            },
            MathNode::Func(name, arg) => {
                if FUNCTIONS.contains(&name.as_str()) {
                    self.cmd(name);
                } else {
                    self.raw("\\operatorname{");
                    self.out.push_str(name);
                    self.out.push('}');
                    self.command = true;
                }
                if !arg.is_empty() {
                    self.raw(" ");
                    self.seq(arg);
                }
            }
            MathNode::Matrix(rows, open, close) => {
                let env = match (open, close) {
                    ('(', ')') => "pmatrix",
                    ('[', ']') => "bmatrix",
                    ('|', '|') => "vmatrix",
                    ('{', _) => "cases",
                    _ => "matrix",
                };
                self.raw("\\begin{");
                self.out.push_str(env);
                self.out.push('}');
                for (ri, row) in rows.iter().enumerate() {
                    if ri > 0 {
                        self.raw(" \\\\ ");
                    }
                    for (ci, cell) in row.iter().enumerate() {
                        if ci > 0 {
                            self.raw(" & ");
                        }
                        self.seq(cell);
                    }
                }
                self.raw("\\end{");
                self.out.push_str(env);
                self.out.push('}');
            }
            MathNode::Accent(mark, inner) => {
                let name = ACCENTS
                    .iter()
                    .find(|(_, m)| m == mark)
                    .map_or("hat", |(n, _)| *n);
                self.cmd(name);
                self.group(inner);
            }
        }
    }

    fn delim(&mut self, c: char) {
        match c {
            '{' => self.raw("\\{"),
            '}' => self.raw("\\}"),
            '\u{27E8}' => self.cmd("langle"),
            '\u{27E9}' => self.cmd("rangle"),
            c => self.raw(&c.to_string()),
        }
    }
}

/// LaTeX for nodes.
pub fn to_latex(nodes: &[MathNode]) -> String {
    let mut t = Tex {
        out: String::new(),
        command: false,
    };
    t.seq(nodes);
    t.out.trim().to_owned()
}

/// LaTeX for UnicodeMath text, or `None` when the text is not UnicodeMath this module reads.
pub fn unicodemath_to_latex(text: &str) -> Option<String> {
    parse_unicodemath(text).map(|n| to_latex(&n))
}

/// Whether text looks like UnicodeMath this module wrote: it has a construct sign that only
/// the linear form has.
pub fn looks_linear(text: &str) -> bool {
    text.contains(|c: char| {
        matches!(
            c,
            '\u{221A}'
                | '\u{2211}'
                | '\u{220F}'
                | '\u{222B}'
                | '\u{222E}'
                | '\u{2592}'
                | '\u{25A0}'
                | '\u{2588}'
                | '\u{00A6}'
                | '\u{2061}'
        )
    }) || text.contains(")/(")
        || text.contains(|c: char| is_combining(c))
}

#[cfg(test)]
#[path = "math_linear_tests.rs"]
mod tests;
