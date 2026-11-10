//! The pseudo-locale `en-XA`: accented letters, about 35 percent longer, in brackets.

/// An accented look-alike for an ASCII letter; other characters stay.
fn accent(c: char) -> char {
    match c {
        'a' => '\u{e5}',
        'b' => '\u{180}',
        'c' => '\u{e7}',
        'd' => '\u{f0}',
        'e' => '\u{e9}',
        'f' => '\u{191}',
        'g' => '\u{11d}',
        'h' => '\u{125}',
        'i' => '\u{ee}',
        'j' => '\u{135}',
        'k' => '\u{137}',
        'l' => '\u{13c}',
        'm' => '\u{1e3f}',
        'n' => '\u{f1}',
        'o' => '\u{f6}',
        'p' => '\u{fe}',
        'q' => '\u{51}',
        'r' => '\u{155}',
        's' => '\u{161}',
        't' => '\u{163}',
        'u' => '\u{fb}',
        'v' => '\u{1e7d}',
        'w' => '\u{175}',
        'x' => '\u{1e8b}',
        'y' => '\u{fd}',
        'z' => '\u{17e}',
        'A' => '\u{c5}',
        'B' => '\u{181}',
        'C' => '\u{c7}',
        'D' => '\u{d0}',
        'E' => '\u{c9}',
        'F' => '\u{191}',
        'G' => '\u{11c}',
        'H' => '\u{124}',
        'I' => '\u{ce}',
        'J' => '\u{134}',
        'K' => '\u{136}',
        'L' => '\u{13b}',
        'M' => '\u{1e3e}',
        'N' => '\u{d1}',
        'O' => '\u{d6}',
        'P' => '\u{de}',
        'Q' => '\u{51}',
        'R' => '\u{154}',
        'S' => '\u{160}',
        'T' => '\u{162}',
        'U' => '\u{db}',
        'V' => '\u{1e7c}',
        'W' => '\u{174}',
        'X' => '\u{1e8a}',
        'Y' => '\u{dd}',
        'Z' => '\u{17d}',
        other => other,
    }
}

/// Pseudo-localizes finished text: accents every letter, appends filler that makes the text
/// about a third longer, and wraps it in brackets so a clipped end is easy to see. Newlines
/// stay, so multi-line tooltips keep their shape; the filler goes at the end of each line.
pub fn pseudo_localize(text: &str) -> String {
    const FILLER: &str = "\u{f6}\u{e5}";
    let lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    let mut out = String::with_capacity(text.len() * 2 + 4);
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            out.push('[');
        }
        out.extend(line.chars().map(accent));
        let letters = line.chars().filter(|c| !c.is_whitespace()).count();
        let extra = (letters * 35).div_ceil(100);
        out.extend(FILLER.chars().cycle().take(extra));
        if i == last {
            out.push(']');
        } else {
            out.push('\n');
        }
    }
    out
}
