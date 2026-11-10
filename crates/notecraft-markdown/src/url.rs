//! `notecraft://` links (docs/markdown.md section 5.5): `notecraft://open?notebook=<id>&page=<id>`.
//!
//! [`NoteCraftUrl::parse`] reads one URL leniently and within bounds: the scheme and host are
//! matched ignoring case, a fragment and unknown parameters are ignored, the first value of a
//! parameter wins, and percent-escapes are decoded (a bad escape stays literal text). Anything
//! that cannot name a notebook gives `None`, never an error or a panic. [`find_urls`] finds
//! the URLs written in a piece of page text so the canvas can draw them as links.

use crate::block::Span;

/// The start of every NoteCraft URL, in lower case.
pub const SCHEME_PREFIX: &str = "notecraft://";
/// Longest URL read, in bytes. A longer one is not a link.
pub const MAX_URL_BYTES: usize = 1024;
/// Longest notebook or page id read, in characters (the same cap as `notebook.toml`).
pub const MAX_ID_CHARS: usize = 128;
/// Most URLs [`find_urls`] returns for one piece of text.
pub const MAX_URLS: usize = 1000;

/// Where a `notecraft://open` link points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteCraftUrl {
    /// The notebook id (`id` in `.notecraft/notebook.toml`).
    pub notebook: String,
    /// The page id (`notecraft.id` in the page frontmatter), or `None` for the notebook alone.
    pub page: Option<String>,
}

impl NoteCraftUrl {
    /// A URL for a page.
    pub fn for_page(notebook: &str, page: &str) -> Self {
        Self {
            notebook: notebook.to_owned(),
            page: Some(page.to_owned()),
        }
    }

    /// Read `text` (surrounding white space ignored) as a NoteCraft URL.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.len() > MAX_URL_BYTES {
            return None;
        }
        let rest = text.get(SCHEME_PREFIX.len()..).filter(|_| {
            text.get(..SCHEME_PREFIX.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(SCHEME_PREFIX))
        })?;
        let rest = rest.split('#').next().unwrap_or("");
        let (host, query) = rest.split_once('?')?;
        if !host.trim_matches('/').eq_ignore_ascii_case("open") {
            return None;
        }
        let mut notebook: Option<Option<String>> = None;
        let mut page: Option<Option<String>> = None;
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let slot = if key.eq_ignore_ascii_case("notebook") {
                &mut notebook
            } else if key.eq_ignore_ascii_case("page") {
                &mut page
            } else {
                continue;
            };
            if slot.is_none() {
                *slot = Some(decode_id(value));
            }
        }
        // A page value that is present but unusable makes the whole link unusable: opening
        // the notebook instead would hide the problem.
        let page = match page {
            None => None,
            Some(None) => return None,
            Some(Some(page)) => Some(page),
        };
        Some(Self {
            notebook: notebook??,
            page,
        })
    }

    /// The URL text, with every character outside letters, digits, and `-._~` escaped.
    pub fn to_url(&self) -> String {
        let mut out = String::from(SCHEME_PREFIX);
        out.push_str("open?notebook=");
        encode_into(&mut out, &self.notebook);
        if let Some(page) = &self.page {
            out.push_str("&page=");
            encode_into(&mut out, page);
        }
        out
    }
}

/// Escape `text` for a query value.
fn encode_into(out: &mut String, text: &str) {
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(hex_digit(byte >> 4));
            out.push(hex_digit(byte & 0x0f));
        }
    }
}

fn hex_digit(nibble: u8) -> char {
    char::from_digit(u32::from(nibble), 16)
        .unwrap_or('0')
        .to_ascii_uppercase()
}

fn hex_value(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}

/// A query value decoded and checked as an id: valid UTF-8, no control characters, 1 to
/// [`MAX_ID_CHARS`] characters once trimmed.
fn decode_id(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        let escaped = (byte == b'%')
            .then(|| {
                let high = hex_value(*bytes.get(i + 1)?)?;
                let low = hex_value(*bytes.get(i + 2)?)?;
                Some(high << 4 | low)
            })
            .flatten();
        match escaped {
            Some(decoded) => {
                out.push(decoded);
                i += 3;
            }
            None => {
                out.push(byte);
                i += 1;
            }
        }
    }
    let text = String::from_utf8(out).ok()?;
    let text = text.trim();
    let ok = !text.is_empty()
        && text.chars().count() <= MAX_ID_CHARS
        && !text.chars().any(char::is_control);
    ok.then(|| text.to_owned())
}

/// A NoteCraft URL written in a piece of text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlSpan {
    /// Byte range of the URL text.
    pub span: Span,
    pub url: NoteCraftUrl,
}

/// Whether `c` ends a URL written in running text.
fn ends_url(c: char) -> bool {
    c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\'' | '`' | ')' | ']')
}

/// Every NoteCraft URL in `text`, in order, at most [`MAX_URLS`]. A URL ends at white space or
/// a closing bracket or quote; sentence punctuation after it is left out. `xnotecraft://` is
/// not a NoteCraft URL.
pub fn find_urls(text: &str) -> Vec<UrlSpan> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    while out.len() < MAX_URLS {
        let Some(found) = bytes.get(from..).and_then(|rest| {
            rest.windows(SCHEME_PREFIX.len())
                .position(|w| w.eq_ignore_ascii_case(SCHEME_PREFIX.as_bytes()))
        }) else {
            break;
        };
        let start = from + found;
        from = start + SCHEME_PREFIX.len();
        let word_before = text
            .get(..start)
            .and_then(|head| head.chars().next_back())
            .is_some_and(char::is_alphanumeric);
        if word_before || !text.is_char_boundary(start) {
            continue;
        }
        let tail = text.get(start..).unwrap_or("");
        let mut end = tail.find(ends_url).unwrap_or(tail.len());
        end = end.min(MAX_URL_BYTES + 1);
        while !tail.is_char_boundary(end) {
            end -= 1;
        }
        let candidate = tail
            .get(..end)
            .unwrap_or("")
            .trim_end_matches(['.', ',', ';', ':', '!', '?']);
        if let Some(url) = NoteCraftUrl::parse(candidate) {
            let span = Span::new(start, start + candidate.len());
            from = span.end;
            out.push(UrlSpan { span, url });
        }
    }
    out
}

/// Whether `text` is one NoteCraft URL and nothing else (as pasted from Copy Link to Page).
pub fn is_url(text: &str) -> bool {
    NoteCraftUrl::parse(text).is_some()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Option<NoteCraftUrl> {
        NoteCraftUrl::parse(text)
    }

    #[test]
    fn a_page_url_reads_back() {
        let url = parse("notecraft://open?notebook=nb_1&page=pg_01J9Z4B2M7XR").unwrap();
        assert_eq!(url.notebook, "nb_1");
        assert_eq!(url.page.as_deref(), Some("pg_01J9Z4B2M7XR"));
    }

    #[test]
    fn building_and_parsing_round_trip_awkward_ids() {
        for (notebook, page) in [
            ("nb_1", "pg_1"),
            ("dir-0123456789abcdef", "pg_A"),
            ("a b&c=d?e#f", "p%q/r\\s"),
            ("caf\u{e9}", "\u{4e2d}\u{6587}"),
        ] {
            let url = NoteCraftUrl::for_page(notebook, page);
            let text = url.to_url();
            assert!(text.is_ascii(), "{text}");
            assert!(!text.contains(' '), "{text}");
            assert_eq!(parse(&text), Some(url), "{text}");
        }
    }

    #[test]
    fn a_notebook_alone_is_a_url() {
        let url = parse("notecraft://open?notebook=nb_1").unwrap();
        assert_eq!(url.page, None);
        assert_eq!(url.to_url(), "notecraft://open?notebook=nb_1");
    }

    #[test]
    fn reading_is_lenient() {
        let wanted = Some(NoteCraftUrl::for_page("n", "p"));
        for text in [
            "  notecraft://open?notebook=n&page=p  ",
            "NoteCraft://OPEN?Notebook=n&PAGE=p",
            "notecraft://open/?page=p&notebook=n",
            "notecraft://open?notebook=n&page=p&extra=1&notebook=other",
            "notecraft://open?notebook=n&page=p#section",
            "notecraft://open?x&&notebook=n&=&page=p",
        ] {
            assert_eq!(parse(text), wanted, "{text}");
        }
        // A bad escape stays literal.
        assert_eq!(
            parse("notecraft://open?notebook=100%&page=%zz").map(|u| (u.notebook, u.page)),
            Some(("100%".to_owned(), Some("%zz".to_owned())))
        );
    }

    #[test]
    fn things_that_are_not_links_are_refused() {
        let long = format!("notecraft://open?notebook={}", "a".repeat(MAX_URL_BYTES));
        let long_id = format!("notecraft://open?notebook={}", "a".repeat(MAX_ID_CHARS + 1));
        for text in [
            "",
            "notecraft://",
            "notecraft://open",
            "notecraft://open?",
            "notecraft://open?page=p",
            "notecraft://open?notebook=",
            "notecraft://open?notebook=%20%20",
            "notecraft://open?notebook=n&page=",
            "notecraft://open?notebook=n&page=%00",
            "notecraft://open?notebook=%ff%fe",
            "notecraft://close?notebook=n",
            "notecraft:open?notebook=n",
            "https://open?notebook=n",
            "xnotecraft://open?notebook=n",
            "notecraft://open?notebook=a\nb",
            long.as_str(),
            long_id.as_str(),
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
        // A short slice of the scheme must not panic at a character boundary.
        assert_eq!(parse("notecraf\u{e9}//open?notebook=n"), None);
        assert_eq!(parse("\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"), None);
    }

    #[test]
    fn urls_are_found_in_text() {
        let text = "See notecraft://open?notebook=a&page=b, or (notecraft://open?notebook=c). \
                    Not xnotecraft://open?notebook=d or notecraft://open?page=only.";
        let found = find_urls(text);
        let urls: Vec<(&str, Option<&str>)> = found
            .iter()
            .map(|f| (f.url.notebook.as_str(), f.url.page.as_deref()))
            .collect();
        assert_eq!(urls, [("a", Some("b")), ("c", None)]);
        assert_eq!(
            text.get(found[0].span.start..found[0].span.end),
            Some("notecraft://open?notebook=a&page=b")
        );
        assert_eq!(
            text.get(found[1].span.start..found[1].span.end),
            Some("notecraft://open?notebook=c")
        );
    }

    #[test]
    fn finding_is_bounded_and_survives_hostile_text() {
        let many = "notecraft://open?notebook=n ".repeat(MAX_URLS * 2);
        assert_eq!(find_urls(&many).len(), MAX_URLS);
        let long = format!("notecraft://open?notebook={}", "n".repeat(100_000));
        assert!(find_urls(&long).is_empty());
        let odd = "\u{e9}notecraft://open?notebook=\u{e9}\u{1f600}notecraft://notecraft://";
        let _ = find_urls(odd);
        assert!(find_urls("").is_empty());
    }

    #[test]
    fn is_url_wants_the_whole_text() {
        assert!(is_url("notecraft://open?notebook=n&page=p\n"));
        assert!(!is_url("see notecraft://open?notebook=n&page=p"));
    }
}
