use super::*;

/// LaTeX, its UnicodeMath (as `\u{...}` free text where ASCII), and the LaTeX it comes back as.
/// The UnicodeMath column spells italic letters as plain letters: the test maps them first.
const CASES: &[(&str, &str, &str)] = &[
    ("a+b", "a+b", "a+b"),
    ("\\frac{a}{b}", "(a)/(b)", "\\frac{a}{b}"),
    ("\\frac{x+1}{2}", "(x+1)/(2)", "\\frac{x+1}{2}"),
    ("x^2", "x^2", "x^2"),
    ("x^{2n}", "x^(2n)", "x^{2n}"),
    ("x_i", "x_i", "x_i"),
    ("x_i^2", "x_i^2", "x_i^2"),
    ("a_{n+1}", "a_(n+1)", "a_{n+1}"),
    ("(x+a)^n", "(x+a)^n", "(x+a)^n"),
    ("e^{-x}", "e^(-x)", "e^{-x}"),
    ("10^3", "10^3", "10^3"),
    ("\\sqrt{x}", "\u{221A}(x)", "\\sqrt{x}"),
    ("\\sqrt{a+b}", "\u{221A}(a+b)", "\\sqrt{a+b}"),
    ("\\sqrt[3]{x}", "\u{221A}(3&x)", "\\sqrt[3]{x}"),
    ("\\alpha+\\beta", "\u{03B1}+\u{03B2}", "\\alpha+\\beta"),
    ("\\pi r^2", "\u{03C0}r^2", "\\pi r^2"),
    ("\\Omega", "\u{03A9}", "\\Omega"),
    (
        "\\sum_{k=0}^{n} x_k",
        "\u{2211}_(k=0)^n\u{2592}(x_k)",
        "\\sum_{k=0}^n x_k",
    ),
    (
        "\\int_0^1 f(x) dx",
        "\u{222B}_0^1\u{2592}(f(x)dx)",
        "\\int_0^1 f(x)dx",
    ),
    (
        "\\prod_{i=1}^{n} i",
        "\u{220F}_(i=1)^n\u{2592}i",
        "\\prod_{i=1}^n i",
    ),
    ("\\binom{n}{k}", "(n\u{00A6}k)", "\\binom{n}{k}"),
    ("\\cos x", "cos\u{2061}x", "\\cos x"),
    ("\\sin x^2", "sin\u{2061}x^2", "\\sin x^2"),
    (
        "\\lim_{x \\to 0} x",
        "lim\u{2061}_(x\u{2192}0)x",
        "\\lim_{x\\to0}x",
    ),
    ("a \\le b", "a\u{2264}b", "a\\le b"),
    ("x \\in A", "x\u{2208}A", "x\\in A"),
    ("\\infty", "\u{221E}", "\\infty"),
    ("a \\times b", "a\u{00D7}b", "a\\times b"),
    ("x - y", "x\u{2212}y", "x-y"),
    (
        "\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}",
        "(\u{25A0}(a&b@c&d))",
        "(\\begin{matrix}a & b \\\\ c & d\\end{matrix})",
    ),
    ("\\hat{x}", "x\u{0302}", "\\hat{x}"),
    ("f'(x)", "f^\u{2032}(x)", "f'(x)"),
    ("\\frac{1}{2}\\pi", "(1)/(2)\u{03C0}", "\\frac{1}{2}\\pi"),
    (
        "\\frac{\\sqrt{a}}{b}",
        "(\u{221A}(a))/(b)",
        "\\frac{\\sqrt{a}}{b}",
    ),
];

/// UnicodeMath with the italic letters made plain, so the table reads as ASCII.
fn plain(s: &str) -> String {
    s.chars().map(plain_letter).collect()
}

#[test]
fn latex_to_unicodemath_for_a_table_of_cases() {
    for (latex, um, _) in CASES {
        let got = latex_to_unicodemath(latex).unwrap_or_else(|| format!("NONE for {latex}"));
        assert_eq!(plain(&got), plain(um), "latex {latex}");
    }
}

#[test]
fn unicodemath_back_to_latex_for_the_same_table() {
    for (latex, _, back) in CASES {
        let um = latex_to_unicodemath(latex).unwrap_or_default();
        let got = unicodemath_to_latex(&um).unwrap_or_else(|| format!("NONE for {um}"));
        assert_eq!(got, *back, "latex {latex} via {um}");
    }
}

#[test]
fn the_tree_reaches_a_fixed_point() {
    // Writing the LaTeX that comes back and reading it again changes nothing more.
    for (latex, _, _) in CASES {
        let once = unicodemath_to_latex(&latex_to_unicodemath(latex).unwrap_or_default());
        let Some(once) = once else { continue };
        let twice = parse_latex(&once).map(|n| to_latex(&n));
        assert_eq!(twice.as_deref(), Some(once.as_str()), "latex {latex}");
    }
}

#[test]
fn italic_letters_follow_the_math_alphabet() {
    assert_eq!(italicize("x"), "\u{1D465}");
    assert_eq!(italicize("A"), "\u{1D434}");
    assert_eq!(italicize("h"), "\u{210E}");
    assert_eq!(italicize("\u{03C0}"), "\u{1D70B}");
    assert_eq!(italicize("\u{03A9}"), "\u{03A9}");
    assert_eq!(italicize("1-2"), "1\u{2212}2");
    for c in ['a', 'z', 'A', 'Z', 'h', '\u{03B1}', '\u{03C9}'] {
        assert_eq!(plain_letter(italic_letter(c)), c);
    }
}

#[test]
fn what_is_not_understood_is_not_guessed() {
    for bad in [
        "\\unknowncommand{x}",
        "\\frac{a}",
        "{",
        "x^",
        "\\left( x",
        "a & b",
        "\\begin{weird} x \\end{weird}",
        "",
    ] {
        assert_eq!(parse_latex(bad), None, "{bad}");
    }
    assert_eq!(parse_unicodemath("\u{221A}("), None);
    assert_eq!(parse_unicodemath(""), None);
}

#[test]
fn nesting_and_size_are_bounded() {
    let deep = format!("{}x{}", "\\frac{".repeat(60), "}{1}".repeat(60));
    assert_eq!(parse_latex(&deep), None);
    let long = "x+".repeat(3000);
    assert_eq!(parse_latex(&long), None);
    let um = "(".repeat(100);
    assert_eq!(parse_unicodemath(&um), None);
}

#[test]
fn text_that_is_not_linear_is_told_apart() {
    assert!(looks_linear("(a)/(b)"));
    assert!(looks_linear("\u{221A}(x)"));
    assert!(!looks_linear("a+b"));
    assert!(!looks_linear("\\frac{a}{b}"));
}
