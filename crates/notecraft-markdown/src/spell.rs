//! Spell checking (PR 3.4, docs/architecture.md section 14).
//!
//! A pure-Rust checker with a bundled English (US) word list (SCOWL, `assets/dictionaries/en_US/`),
//! so it runs the same on every platform and in the browser, with no `unsafe` bindings to an OS
//! spell checker. Three pieces:
//!
//! - [`Speller`] says whether a word is spelled right (the word list, the user's own words, and
//!   the words ignored this session) and suggests corrections;
//! - [`scan_text`] finds the checkable words of plain text, and [`scan_markdown`] those of
//!   markdown source, leaving out code spans and blocks, links, images, page links, HTML,
//!   equations, tags, URLs, and addresses;
//! - [`word_at`] finds the word around a byte offset of page source, for the suggestion menu.
//!
//! What is checked is deliberately cautious, so a red line is almost always a real typo: words
//! with digits, underscores, or non-ASCII letters, one-letter words, all-capital words,
//! mixed-case words (`iPhone`), and capitalized words that are not at the start of a sentence
//! (probably names) are never flagged. Everything is bounded: words are at most
//! [`MAX_WORD_BYTES`] long, a scan returns at most [`MAX_WORDS`] words, and suggestions are
//! computed only on demand.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::OnceLock;

/// The bundled word list: lowercase words, one per line, most common first (SCOWL sizes 10 to
/// 70, English and American).
const WORDS: &str = include_str!("../../../assets/dictionaries/en_US/words.txt");

/// Longest word that is checked, in bytes. Longer runs are not words.
pub const MAX_WORD_BYTES: usize = 40;
/// Most words one scan returns.
pub const MAX_WORDS: usize = 50_000;
/// Most suggestions offered.
pub const MAX_SUGGESTIONS: usize = 5;
/// Most words in the user dictionary.
pub const MAX_USER_WORDS: usize = 10_000;
/// Longest word that gets suggestions (the search grows with the length).
const MAX_SUGGEST_BYTES: usize = 20;
/// Longest word that is searched two edits away.
const MAX_EDIT2_BYTES: usize = 12;

/// Contractions whose first part is not a word by itself.
const CONTRACTIONS: &[&str] = &[
    "ain't",
    "aren't",
    "can't",
    "couldn't",
    "daren't",
    "didn't",
    "doesn't",
    "don't",
    "hadn't",
    "hasn't",
    "haven't",
    "isn't",
    "mayn't",
    "mightn't",
    "mustn't",
    "needn't",
    "oughtn't",
    "shan't",
    "shouldn't",
    "wasn't",
    "weren't",
    "won't",
    "wouldn't",
    "o'clock",
    "ma'am",
    "y'all",
    "ne'er",
    "e'er",
    "'em",
];

/// The word list as a map from word to its place in the list (lower is more common).
fn dictionary() -> &'static HashMap<&'static str, u32> {
    static DICTIONARY: OnceLock<HashMap<&'static str, u32>> = OnceLock::new();
    DICTIONARY.get_or_init(|| {
        let mut map = HashMap::with_capacity(WORDS.len() / 9);
        for (rank, word) in WORDS.lines().enumerate() {
            let word = word.trim();
            if !word.is_empty() {
                map.insert(word, u32::try_from(rank).unwrap_or(u32::MAX));
            }
        }
        map
    })
}

/// How many words the bundled list holds.
pub fn dictionary_len() -> usize {
    dictionary().len()
}

/// A word the scanner found, and whether it starts a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// Where the word is in the scanned text.
    pub range: Range<usize>,
    /// It follows the start of the text, a blank line, a list or heading marker, a table pipe,
    /// or `.`, `!`, `?`, or `:`. A capitalized word is only checked there.
    pub sentence_start: bool,
}

/// The checker: the bundled word list plus the user's words and the words ignored this session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Speller {
    user: BTreeSet<String>,
    ignored: BTreeSet<String>,
}

/// A word as the list spells it: lowercase, with a straight apostrophe.
fn normal(word: &str) -> String {
    word.replace('\u{2019}', "'").to_ascii_lowercase()
}

impl Speller {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether `word` is spelled right. Words this checker does not judge count as right (see
    /// the module docs). `sentence_start` says the word starts a sentence.
    pub fn is_correct(&self, word: &str, sentence_start: bool) -> bool {
        if !checkable(word) {
            return true;
        }
        let uppers = word.chars().filter(char::is_ascii_uppercase).count();
        let capitalized = uppers == 1 && word.starts_with(|c: char| c.is_ascii_uppercase());
        if uppers > 1 || (uppers == 1 && !capitalized) {
            return true;
        }
        let lower = normal(word);
        if self.user.contains(&lower) || self.ignored.contains(&lower) {
            return true;
        }
        if capitalized && !sentence_start {
            // Probably a name.
            return true;
        }
        known(&lower)
    }

    /// Up to [`MAX_SUGGESTIONS`] corrections for `word`, closest and most common first. The
    /// capital letter of a capitalized word is kept.
    pub fn suggestions(&self, word: &str) -> Vec<String> {
        let lower = normal(word);
        if lower.len() < 2
            || lower.len() > MAX_SUGGEST_BYTES
            || !lower.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
        {
            return Vec::new();
        }
        let rank_of = |candidate: &str| -> Option<u32> {
            if self.user.contains(candidate) {
                return Some(0);
            }
            if matches!(candidate, "a" | "i") {
                return Some(1);
            }
            known_rank(candidate)
        };
        // Candidate -> (cost, rank). A swapped pair of letters is the most common typo, so it
        // costs less than any other single edit.
        let mut found: HashMap<String, (u8, u32)> = HashMap::new();
        let mut offer = |candidate: String, cost: u8, rank: u32| {
            let entry = found.entry(candidate).or_insert((cost, rank));
            if cost < entry.0 {
                *entry = (cost, rank);
            }
        };
        let near = edits1(&lower);
        for (candidate, cost) in &near {
            if *candidate != lower {
                if let Some(rank) = rank_of(candidate) {
                    offer(candidate.clone(), *cost, rank);
                }
            }
        }
        for at in 2..lower.len() {
            if let (Some(left), Some(right)) = (lower.get(..at - 1), lower.get(at - 1..)) {
                let both = [left, right]
                    .iter()
                    .all(|part| part.len() >= 2 || matches!(*part, "a" | "i"));
                if both {
                    if let (Some(a), Some(b)) = (rank_of(left), rank_of(right)) {
                        offer(format!("{left} {right}"), 2, a.max(b).saturating_add(1));
                    }
                }
            }
        }
        if lower.len() <= MAX_EDIT2_BYTES {
            for (first, first_cost) in &near {
                for (candidate, cost) in edits1(first) {
                    if candidate != lower {
                        if let Some(rank) = rank_of(&candidate) {
                            // Past the one-edit results; one more edit at most.
                            offer(candidate, first_cost + cost + 1, rank);
                        }
                    }
                }
            }
        }
        let mut ranked: Vec<(String, (u8, u32))> = found.into_iter().collect();
        ranked.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let capital = word.starts_with(|c: char| c.is_ascii_uppercase());
        ranked
            .into_iter()
            .take(MAX_SUGGESTIONS)
            .map(|(text, _)| if capital { capitalize(&text) } else { text })
            .collect()
    }

    /// Add `word` to the user dictionary. Returns whether it was new (and fit).
    pub fn add_word(&mut self, word: &str) -> bool {
        let lower = normal(word.trim());
        if !is_word_like(&lower) || self.user.len() >= MAX_USER_WORDS {
            return false;
        }
        self.user.insert(lower)
    }

    /// Take `word` out of the user dictionary.
    pub fn remove_word(&mut self, word: &str) -> bool {
        self.user.remove(&normal(word.trim()))
    }

    /// Ignore `word` for the rest of the session (every case).
    pub fn ignore_word(&mut self, word: &str) -> bool {
        let lower = normal(word.trim());
        is_word_like(&lower) && self.ignored.insert(lower)
    }

    /// The user's words, sorted.
    pub fn user_words(&self) -> impl Iterator<Item = &str> {
        self.user.iter().map(String::as_str)
    }

    /// Replace the user dictionary (restoring the saved one). Words that are not words and
    /// words past the limit are dropped.
    pub fn set_user_words<I, S>(&mut self, words: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.user.clear();
        for word in words {
            if self.user.len() >= MAX_USER_WORDS {
                break;
            }
            let lower = normal(word.as_ref().trim());
            if is_word_like(&lower) {
                self.user.insert(lower);
            }
        }
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_ascii_uppercase().to_string() + chars.as_str()
    })
}

/// A string of ASCII letters, with apostrophes inside, of a length that is checked.
fn is_word_like(word: &str) -> bool {
    (2..=MAX_WORD_BYTES).contains(&word.len())
        && word.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'')
        && word.bytes().any(|b| b.is_ascii_alphabetic())
}

/// Words the checker judges: 2 to [`MAX_WORD_BYTES`] bytes of ASCII letters and apostrophes.
fn checkable(word: &str) -> bool {
    let word = word.replace('\u{2019}', "'");
    is_word_like(&word)
}

/// The place of `lower` in the word list, counting contractions and words with a clitic.
fn known_rank(lower: &str) -> Option<u32> {
    if let Some(rank) = dictionary().get(lower) {
        return Some(*rank);
    }
    if CONTRACTIONS.contains(&lower) {
        return Some(u32::MAX / 2);
    }
    let (stem, tail) = lower.split_once('\'')?;
    if matches!(tail, "s" | "ll" | "re" | "ve" | "d" | "m") {
        return dictionary().get(stem).map(|rank| rank.saturating_add(1));
    }
    None
}

fn known(lower: &str) -> bool {
    known_rank(lower).is_some()
}

/// Every string one edit from `word` with its cost: two letters swapped costs 1; a letter
/// deleted, changed, or added costs 2 (letters are `a` to `z` and the apostrophe).
fn edits1(word: &str) -> Vec<(String, u8)> {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz'";
    let bytes = word.as_bytes();
    let n = bytes.len();
    let mut out = Vec::with_capacity(54 * n + 26);
    let build = |parts: &[&[u8]], cost: u8| -> Option<(String, u8)> {
        let text = String::from_utf8(parts.iter().flat_map(|p| p.iter().copied()).collect());
        text.ok().map(|t| (t, cost))
    };
    for i in 0..=n {
        let (head, tail) = bytes.split_at(i);
        if let Some((_, rest)) = tail.split_first() {
            out.extend(build(&[head, rest], 2));
            if let [a, b, rest2 @ ..] = tail {
                out.extend(build(&[head, &[*b, *a], rest2], 1));
            }
            for &c in LETTERS {
                out.extend(build(&[head, &[c], rest], 2));
            }
        }
        for &c in LETTERS {
            out.extend(build(&[head, &[c], tail], 2));
        }
    }
    out
}

// Scanning

/// The checkable words of plain text (rendered text, a table cell). Nothing in it is markup.
pub fn scan_text(text: &str) -> Vec<Word> {
    Scanner::new(text, false).run()
}

/// The checkable words of markdown source: code spans and blocks, links and images, page
/// links, HTML and comments, equations, note tags, URLs, and addresses are left out.
pub fn scan_markdown(text: &str) -> Vec<Word> {
    Scanner::new(text, true).run()
}

/// The misspelled words of `text` (markdown source when `markdown`), as byte ranges.
pub fn misspellings(speller: &Speller, text: &str, markdown: bool) -> Vec<Range<usize>> {
    let words = if markdown {
        scan_markdown(text)
    } else {
        scan_text(text)
    };
    words
        .into_iter()
        .filter(|w| {
            text.get(w.range.clone())
                .is_some_and(|word| !speller.is_correct(word, w.sentence_start))
        })
        .map(|w| w.range)
        .collect()
}

/// The word of page source at (or just before) byte `offset`. Looks at a window of the page
/// around the offset, so it stays fast on a long page.
pub fn word_at(text: &str, offset: usize) -> Option<Word> {
    const BEFORE: usize = 64 * 1024;
    const AFTER: usize = 4 * 1024;
    let mut start = offset.saturating_sub(BEFORE);
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    // Begin at the start of a line so a marker is read as one.
    if let Some(line) = text.get(..start).and_then(|t| t.rfind('\n')) {
        start = line + 1;
    } else {
        start = 0;
    }
    let mut end = (offset + AFTER).min(text.len());
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    let window = text.get(start..end)?;
    scan_markdown(window)
        .into_iter()
        .map(|w| Word {
            range: w.range.start + start..w.range.end + start,
            ..w
        })
        .find(|w| w.range.start <= offset && offset <= w.range.end)
}

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    markdown: bool,
    /// The last character that was not white space (`None` at a sentence start by structure).
    prev: Option<char>,
    in_fence: bool,
    out: Vec<Word>,
}

impl<'a> Scanner<'a> {
    fn new(text: &'a str, markdown: bool) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            at: 0,
            markdown,
            prev: None,
            in_fence: false,
            out: Vec::new(),
        }
    }

    fn byte(&self, i: usize) -> u8 {
        self.bytes.get(i).copied().unwrap_or(0)
    }

    fn char_at(&self, i: usize) -> Option<char> {
        self.text.get(i..)?.chars().next()
    }

    fn char_before(&self, i: usize) -> Option<char> {
        self.text.get(..i)?.chars().next_back()
    }

    fn line_end(&self, i: usize) -> usize {
        self.text
            .get(i..)
            .and_then(|t| t.find('\n'))
            .map_or(self.text.len(), |n| i + n)
    }

    /// How many times byte `b` repeats from `from`.
    fn run_of(&self, from: usize, b: u8) -> usize {
        self.bytes
            .get(from..)
            .map_or(0, |t| t.iter().take_while(|x| **x == b).count())
    }

    fn at_line_start(&self) -> bool {
        self.at == 0 || self.byte(self.at - 1) == b'\n'
    }

    fn run(mut self) -> Vec<Word> {
        let len = self.text.len();
        while self.at < len && self.out.len() < MAX_WORDS {
            if self.markdown && self.at_line_start() && self.line_start() {
                continue;
            }
            let Some(c) = self.char_at(self.at) else {
                break;
            };
            let step = c.len_utf8();
            match c {
                '\\' if self.markdown => {
                    // An escape protects the punctuation after it; a letter after it is a word.
                    let escaped = self
                        .char_at(self.at + step)
                        .filter(char::is_ascii_punctuation)
                        .map_or(0, char::len_utf8);
                    self.at += step + escaped;
                    self.prev = Some('x');
                }
                '`' if self.markdown => self.code_span(),
                '[' if self.markdown => self.link(),
                '<' if self.markdown => self.html(),
                '$' if self.markdown => self.math(),
                '|' => {
                    self.prev = None;
                    self.at += step;
                }
                '#' if self.hashtag() => {}
                c if c.is_alphanumeric() || c == '_' => self.token(),
                c => {
                    if !c.is_whitespace() {
                        self.prev = Some(c);
                    }
                    self.at += step;
                }
            }
        }
        self.out
    }

    /// Handle what a line starts with: a code fence, a blank line, or a block marker. Returns
    /// true when the whole line was consumed.
    fn line_start(&mut self) -> bool {
        let end = self.line_end(self.at);
        let line = self.text.get(self.at..end).unwrap_or("");
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            self.in_fence = !self.in_fence;
            self.at = end + 1;
            self.prev = None;
            return true;
        }
        if self.in_fence {
            self.at = end + 1;
            return true;
        }
        if trimmed.trim().is_empty() {
            self.prev = None;
            self.at = end + 1;
            return true;
        }
        // Step over the leading spaces and a block marker, if any.
        let indent = line.len() - trimmed.len();
        let marker = block_marker(trimmed);
        if marker > 0 || indent > 0 {
            self.at += indent + marker;
            if marker > 0 {
                self.prev = None;
            }
            return marker == 0 && indent == 0;
        }
        false
    }

    fn code_span(&mut self) {
        let start = self.at;
        let run = self.run_of(start, b'`');
        let limit = (start + run + 2000).min(self.text.len());
        let mut i = start + run;
        while i < limit {
            if self.byte(i) == b'`' {
                let close = self.run_of(i, b'`');
                if close == run {
                    self.at = i + close;
                    self.prev = Some('x');
                    return;
                }
                i += close;
            } else {
                i += 1;
            }
        }
        self.at = start + run;
        self.prev = Some('`');
    }

    /// `[[page link]]`, `[text](target)`, `[text][ref]`; a lone bracket is punctuation.
    fn link(&mut self) {
        let start = self.at;
        if self.byte(start + 1) == b'[' {
            if let Some(n) = self.find_within(start + 2, b"]]", 1024) {
                self.at = n + 2;
                self.prev = Some('x');
                return;
            }
        }
        if let Some(close) = self.matching(start, b'[', b']', 1024) {
            let next = self.byte(close + 1);
            let end = match next {
                b'(' => self.matching(close + 1, b'(', b')', 2048),
                b'[' => self.matching(close + 1, b'[', b']', 256),
                _ => None,
            };
            if let Some(end) = end {
                self.at = end + 1;
                self.prev = Some('x');
                return;
            }
        }
        self.prev = Some('[');
        self.at += 1;
    }

    /// The index of the bracket that closes the one at `open`, within `limit` bytes.
    fn matching(&self, open: usize, up: u8, down: u8, limit: usize) -> Option<usize> {
        let mut depth = 0usize;
        let end = (open + limit).min(self.text.len());
        let mut i = open;
        while i < end {
            let b = self.byte(i);
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == up {
                depth += 1;
            } else if b == down {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            } else if b == b'\n' && self.byte(i + 1) == b'\n' {
                return None;
            }
            i += 1;
        }
        None
    }

    fn find_within(&self, from: usize, needle: &[u8], limit: usize) -> Option<usize> {
        let end = (from + limit).min(self.text.len());
        let hay = self.bytes.get(from..end)?;
        if hay.contains(&b'\n') {
            let line = hay.iter().position(|b| *b == b'\n').unwrap_or(hay.len());
            return find_bytes(hay.get(..line)?, needle).map(|n| from + n);
        }
        find_bytes(hay, needle).map(|n| from + n)
    }

    /// HTML tags, comments, and autolinks.
    fn html(&mut self) {
        let start = self.at;
        if self
            .text
            .get(start..)
            .is_some_and(|t| t.starts_with("<!--"))
        {
            let end = self
                .text
                .get(start + 4..)
                .and_then(|t| t.find("-->"))
                .map_or(self.text.len(), |n| start + 4 + n + 3);
            self.at = end;
            self.prev = Some('x');
            return;
        }
        let next = self.byte(start + 1);
        if next.is_ascii_alphabetic() || next == b'/' {
            let limit = (start + 512).min(self.text.len());
            if let Some(n) = self.bytes.get(start..limit).and_then(|h| {
                let line = h.iter().position(|b| *b == b'\n').unwrap_or(h.len());
                h.get(..line)?.iter().position(|b| *b == b'>')
            }) {
                self.at = start + n + 1;
                self.prev = Some('x');
                return;
            }
        }
        self.prev = Some('<');
        self.at += 1;
    }

    /// `$inline$` and `$$display$$` equations.
    fn math(&mut self) {
        let start = self.at;
        if self.byte(start + 1) == b'$' {
            if let Some(n) = self.find_within_any(start + 2, b"$$", 8192) {
                self.at = n + 2;
                self.prev = Some('x');
                return;
            }
        } else {
            let first = self.byte(start + 1);
            if first != 0 && !first.is_ascii_whitespace() && !first.is_ascii_digit() {
                let limit = (start + 1024).min(self.text.len());
                let line_end = self.line_end(start).min(limit);
                if let Some(h) = self.bytes.get(start + 1..line_end) {
                    let mut k = 0;
                    while let Some(n) = h.get(k..).and_then(|t| t.iter().position(|b| *b == b'$')) {
                        let close = k + n;
                        let before = if close > 0 {
                            h.get(close - 1).copied()
                        } else {
                            None
                        };
                        if before.is_some_and(|b| !b.is_ascii_whitespace() && b != b'\\') {
                            self.at = start + 1 + close + 1;
                            self.prev = Some('x');
                            return;
                        }
                        k = close + 1;
                    }
                }
            }
        }
        self.prev = Some('$');
        self.at += 1;
    }

    fn find_within_any(&self, from: usize, needle: &[u8], limit: usize) -> Option<usize> {
        let end = (from + limit).min(self.text.len());
        find_bytes(self.bytes.get(from..end)?, needle).map(|n| from + n)
    }

    /// `#name` after white space is a note tag or a hash tag, not a word.
    fn hashtag(&mut self) -> bool {
        let start = self.at;
        let before_ok = start == 0
            || self
                .char_before(start)
                .is_some_and(|c| c.is_whitespace() || c == '(');
        if !before_ok || !self.byte(start + 1).is_ascii_alphabetic() {
            return false;
        }
        let mut i = start + 1;
        while self.byte(i).is_ascii_alphanumeric() || matches!(self.byte(i), b'_' | b'-') {
            i += 1;
        }
        self.at = i;
        self.prev = Some('x');
        true
    }

    /// A run of letters, digits, and underscores, with apostrophes inside.
    fn token(&mut self) {
        let start = self.at;
        if self.looks_like_url(start) {
            let mut i = start;
            while let Some(c) = self.char_at(i) {
                if c.is_whitespace() || (self.markdown && matches!(c, '>' | ')')) {
                    break;
                }
                i += c.len_utf8();
            }
            self.at = i.max(start + 1);
            self.prev = Some('x');
            return;
        }
        let mut i = start;
        while let Some(c) = self.char_at(i) {
            let inner_apostrophe = (c == '\'' || c == '\u{2019}')
                && i > start
                && self
                    .char_at(i + c.len_utf8())
                    .is_some_and(char::is_alphabetic);
            if c.is_alphanumeric() || c == '_' || inner_apostrophe {
                i += c.len_utf8();
            } else {
                break;
            }
        }
        self.at = i;
        let word = self.text.get(start..i).unwrap_or("");
        let sentence_start = self.prev.is_none_or(|c| matches!(c, '.' | '!' | '?' | ':'));
        self.prev = Some('x');
        if !checkable(word) || self.glued(start, i) {
            return;
        }
        self.out.push(Word {
            range: start..i,
            sentence_start,
        });
    }

    /// The word is part of an address, a path, a file name, an identifier, or a hyphenated
    /// compound with a short piece.
    fn glued(&self, start: usize, end: usize) -> bool {
        let before = self.char_before(start);
        let after = self.char_at(end);
        let before2 = before.and_then(|b| self.char_before(start - b.len_utf8()));
        let after2 = after.and_then(|a| self.char_at(end + a.len_utf8()));
        let alnum = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        if before.is_some_and(|c| matches!(c, '@' | '/' | '\\' | '#' | '$' | '%' | '&' | '=')) {
            return true;
        }
        if after.is_some_and(|c| matches!(c, '@' | '/' | '\\' | '=' | '(')) {
            return true;
        }
        if (before == Some('.') && alnum(before2)) || (after == Some('.') && alnum(after2)) {
            return true;
        }
        let short = end - start <= 3;
        short && ((before == Some('-') && alnum(before2)) || (after == Some('-') && alnum(after2)))
    }

    fn looks_like_url(&self, at: usize) -> bool {
        if self.char_before(at).is_some_and(char::is_alphanumeric) {
            return false;
        }
        let rest = self.text.get(at..).unwrap_or("");
        let lower: String = rest
            .chars()
            .take(8)
            .collect::<String>()
            .to_ascii_lowercase();
        [
            "http://", "https://", "ftp://", "mailto:", "www.", "file://",
        ]
        .iter()
        .any(|p| lower.starts_with(p))
    }
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Bytes of a block marker at the start of a (trimmed) line: heading hashes, a bullet, a
/// number, a quote mark, and a task box. 0 when the line has none.
fn block_marker(line: &str) -> usize {
    let bytes = line.as_bytes();
    let mut i = 0;
    while bytes.get(i) == Some(&b'>') {
        i += 1;
        while bytes.get(i) == Some(&b' ') {
            i += 1;
        }
    }
    let hashes = bytes
        .get(i..)
        .map_or(0, |t| t.iter().take_while(|b| **b == b'#').count());
    if (1..=6).contains(&hashes) && bytes.get(i + hashes) == Some(&b' ') {
        return i + hashes + 1;
    }
    if matches!(bytes.get(i), Some(b'-' | b'*' | b'+')) && bytes.get(i + 1) == Some(&b' ') {
        i += 2;
        if line.get(i..).is_some_and(|t| {
            t.starts_with("[ ] ") || t.starts_with("[x] ") || t.starts_with("[X] ")
        }) {
            i += 4;
        }
        return i;
    }
    let digits = bytes
        .get(i..)
        .map_or(0, |t| t.iter().take_while(|b| b.is_ascii_digit()).count());
    if (1..=9).contains(&digits)
        && matches!(bytes.get(i + digits), Some(b'.' | b')'))
        && bytes.get(i + digits + 1) == Some(&b' ')
    {
        return i + digits + 2;
    }
    i
}
