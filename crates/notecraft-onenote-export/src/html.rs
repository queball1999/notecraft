//! Simple HTML to markdown, for the HTML blocks of a page (docs/onenote-write.md section 22.4).
//!
//! OneNote has no HTML. A block that only uses the tags below is turned into the markdown the
//! rest of the mapping already knows how to write (bold, italic, links, pictures, tables), so
//! it shows in OneNote the way a browser would show it. Any other tag, a tag that does not
//! close, or a tag the converter cannot read makes the whole block stay plain text.
//!
//! Known tags: `b`, `strong`, `i`, `em`, `u`, `s`, `strike`, `del`, `sup`, `sub`, `code`, `br`,
//! `p`, `a`, `img`, `hr`, `h1` to `h6`, and `table` with `thead`, `tbody`, `tfoot`, `tr`, `td`,
//! `th`. Comments are skipped. The converter is lenient and bounded.

/// Most tokens read from one block.
const MAX_TOKENS: usize = 20_000;
/// Deepest nesting of inline tags.
const MAX_NEST: usize = 32;
/// Most cells in one table.
const MAX_CELLS: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Text(String),
    Open(String, Vec<(String, String)>),
    Close(String),
}

/// Decode the entities a page is likely to hold.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(rest.get(..at).unwrap_or(""));
        let tail = rest.get(at..).unwrap_or("");
        let end = tail.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let name = tail.get(1..e)?;
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                _ => {
                    let num = name.strip_prefix('#')?;
                    let code = match num.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => num.parse::<u32>().ok()?,
                    };
                    char::from_u32(code).filter(|c| !c.is_control())?
                }
            };
            Some((c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = tail.get(e + 1..).unwrap_or("");
            }
            None => {
                out.push('&');
                rest = tail.get(1..).unwrap_or("");
            }
        }
    }
    out.push_str(rest);
    out
}

fn tokenize(src: &str) -> Option<Vec<Tok>> {
    let mut toks = Vec::new();
    let mut rest = src;
    while !rest.is_empty() {
        if toks.len() > MAX_TOKENS {
            return None;
        }
        let Some(lt) = rest.find('<') else {
            toks.push(Tok::Text(decode(rest)));
            break;
        };
        if lt > 0 {
            toks.push(Tok::Text(decode(rest.get(..lt)?)));
        }
        let tail = rest.get(lt..)?;
        if let Some(body) = tail.strip_prefix("<!--") {
            let end = body.find("-->")?;
            rest = body.get(end + 3..)?;
            continue;
        }
        let gt = tail.find('>')?;
        let inner = tail.get(1..gt)?.trim();
        rest = tail.get(gt + 1..)?;
        if let Some(name) = inner.strip_prefix('/') {
            let name = name.trim().to_ascii_lowercase();
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
                return None;
            }
            toks.push(Tok::Close(name));
            continue;
        }
        let self_closing = inner.ends_with('/');
        let inner = inner.trim_end_matches('/').trim();
        let name_end = inner
            .find(|c: char| c.is_whitespace())
            .unwrap_or(inner.len());
        let name = inner.get(..name_end)?.to_ascii_lowercase();
        if name.is_empty()
            || !name.chars().next()?.is_ascii_alphabetic()
            || !name.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return None;
        }
        let attrs = parse_attrs(inner.get(name_end..)?)?;
        toks.push(Tok::Open(name.clone(), attrs));
        if self_closing && !matches!(name.as_str(), "br" | "img" | "hr") {
            toks.push(Tok::Close(name));
        }
    }
    Some(toks)
}

fn parse_attrs(mut s: &str) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    loop {
        s = s.trim_start();
        if s.is_empty() {
            return Some(out);
        }
        let name_end = s
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(s.len());
        let name = s.get(..name_end)?.to_ascii_lowercase();
        if name.is_empty() || out.len() >= 16 {
            return None;
        }
        s = s.get(name_end..)?.trim_start();
        let Some(after) = s.strip_prefix('=') else {
            out.push((name, String::new()));
            continue;
        };
        let after = after.trim_start();
        let (value, tail) = match after.chars().next() {
            Some(q @ ('"' | '\'')) => {
                let body = after.get(1..)?;
                let end = body.find(q)?;
                (body.get(..end)?, body.get(end + 1..)?)
            }
            _ => {
                let end = after
                    .find(|c: char| c.is_whitespace())
                    .unwrap_or(after.len());
                (after.get(..end)?, after.get(end..)?)
            }
        };
        out.push((name, decode(value)));
        s = tail;
    }
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// Text as markdown: whitespace folded, markdown characters escaped.
fn escape(text: &str, in_code: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        if !in_code
            && matches!(
                c,
                '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '~' | '$' | '|'
            )
        {
            out.push('\\');
        }
        out.push(c);
    }
    if space {
        out.push(' ');
    }
    out
}

fn url_text(url: &str) -> String {
    let mut out = String::new();
    for c in url.trim().chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' | ')' | '<' | '>' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[derive(Default)]
struct Table {
    rows: Vec<Vec<String>>,
    row: Option<Vec<String>>,
    cell: Option<String>,
    cells: usize,
}

#[derive(Default)]
struct Conv {
    blocks: Vec<String>,
    cur: String,
    heading: Option<usize>,
    /// Closing text of each open inline tag.
    stack: Vec<(String, String)>,
    table: Option<Table>,
    in_code: usize,
}

impl Conv {
    fn buf(&mut self) -> Option<&mut String> {
        match &mut self.table {
            Some(t) => t.cell.as_mut(),
            None => Some(&mut self.cur),
        }
    }

    fn put(&mut self, text: &str) {
        if let Some(b) = self.buf() {
            b.push_str(text);
        }
    }

    fn flush(&mut self) {
        if self.table.is_some() {
            return;
        }
        let text = self.cur.trim().to_owned();
        self.cur.clear();
        if text.is_empty() {
            self.heading = None;
            return;
        }
        let block = match self.heading.take() {
            Some(n) => format!("{} {text}", "#".repeat(n)),
            None => {
                // A paragraph that starts like another block is escaped.
                if text.starts_with(['#', '>', '-', '+', '=']) {
                    format!("\\{text}")
                } else {
                    text
                }
            }
        };
        self.blocks.push(block);
    }

    fn end_cell(&mut self) {
        if let Some(t) = &mut self.table {
            if let Some(c) = t.cell.take() {
                if let Some(r) = &mut t.row {
                    r.push(c.trim().to_owned());
                }
            }
        }
    }

    fn end_row(&mut self) {
        self.end_cell();
        if let Some(t) = &mut self.table {
            if let Some(r) = t.row.take() {
                t.rows.push(r);
            }
        }
    }

    fn end_table(&mut self) {
        self.end_row();
        let Some(t) = self.table.take() else {
            return;
        };
        let cols = t.rows.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 {
            return;
        }
        let line = |r: &[String]| {
            let cells: Vec<String> = (0..cols)
                .map(|i| r.get(i).map_or(String::new(), |c| c.replace('\n', " ")))
                .collect();
            format!("| {} |", cells.join(" | "))
        };
        let mut out = Vec::new();
        for (i, r) in t.rows.iter().enumerate() {
            out.push(line(r));
            if i == 0 {
                out.push(format!("|{}|", vec![" --- "; cols].join("|")));
            }
        }
        self.blocks.push(out.join("\n"));
    }

    fn open(&mut self, name: &str, attrs: &[(String, String)]) -> Option<()> {
        let inline = |c: &mut Conv, open: &str, close: &str| -> Option<()> {
            if c.stack.len() >= MAX_NEST {
                return None;
            }
            c.put(open);
            c.stack.push((name.to_owned(), close.to_owned()));
            Some(())
        };
        match name {
            "b" | "strong" => inline(self, "**", "**")?,
            "i" | "em" => inline(self, "*", "*")?,
            "u" => inline(self, "<u>", "</u>")?,
            "s" | "strike" | "del" => inline(self, "~~", "~~")?,
            "sup" => inline(self, "<sup>", "</sup>")?,
            "sub" => inline(self, "<sub>", "</sub>")?,
            "code" => {
                inline(self, "`", "`")?;
                self.in_code += 1;
            }
            "a" => {
                let close = match attr(attrs, "href").filter(|h| !h.trim().is_empty()) {
                    Some(h) => format!("]({})", url_text(h)),
                    None => String::new(),
                };
                let open = if close.is_empty() { "" } else { "[" };
                inline(self, open, &close)?;
            }
            "img" => {
                let src = attr(attrs, "src").filter(|s| !s.trim().is_empty())?;
                let alt = escape(attr(attrs, "alt").unwrap_or(""), false);
                let md = format!("![{}]({})", alt.trim(), url_text(src));
                self.put(&md);
            }
            "br" => {
                if self.table.is_some() {
                    self.put(" ");
                } else {
                    self.put("\\\n");
                }
            }
            "p" => self.flush(),
            "hr" => {
                self.flush();
                self.blocks.push("---".to_owned());
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush();
                self.heading = name.get(1..).and_then(|n| n.parse::<usize>().ok());
            }
            "table" => {
                if self.table.is_some() {
                    return None;
                }
                self.flush();
                self.table = Some(Table::default());
            }
            "thead" | "tbody" | "tfoot" => {
                self.table.as_ref()?;
            }
            "tr" => {
                self.table.as_ref()?;
                self.end_row();
                if let Some(t) = &mut self.table {
                    t.row = Some(Vec::new());
                }
            }
            "td" | "th" => {
                self.table.as_ref()?;
                self.end_cell();
                if let Some(t) = &mut self.table {
                    t.cells += 1;
                    if t.cells > MAX_CELLS {
                        return None;
                    }
                    if t.row.is_none() {
                        t.row = Some(Vec::new());
                    }
                    t.cell = Some(String::new());
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn close(&mut self, name: &str) -> Option<()> {
        match name {
            "b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "sup" | "sub" | "code"
            | "a" => {
                let (open, close) = self.stack.pop()?;
                if open != name {
                    return None;
                }
                if name == "code" {
                    self.in_code = self.in_code.saturating_sub(1);
                }
                self.put(&close);
            }
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.flush(),
            "td" | "th" => self.end_cell(),
            "tr" => self.end_row(),
            "thead" | "tbody" | "tfoot" => {}
            "table" => self.end_table(),
            "br" | "img" | "hr" => {}
            _ => return None,
        }
        Some(())
    }
}

/// The markdown for an HTML block, or `None` when the block uses anything this does not know.
pub(crate) fn to_markdown(html: &str) -> Option<String> {
    let toks = tokenize(html)?;
    // A block with no tag at all is plain text already.
    if !toks.iter().any(|t| matches!(t, Tok::Open(..))) {
        return None;
    }
    let mut c = Conv::default();
    for t in toks {
        match t {
            Tok::Text(text) => {
                if c.table.as_ref().is_some_and(|t| t.cell.is_none()) {
                    continue;
                }
                let escaped = escape(&text, c.in_code > 0);
                c.put(&escaped);
            }
            Tok::Open(name, attrs) => c.open(&name, &attrs)?,
            Tok::Close(name) => c.close(&name)?,
        }
    }
    if !c.stack.is_empty() {
        return None;
    }
    c.end_table();
    c.flush();
    Some(c.blocks.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_tags_become_markdown() {
        assert_eq!(
            to_markdown("<p>A <b>bold</b>, <i>italic</i> and <u>under</u> word.</p>").as_deref(),
            Some("A **bold**, *italic* and <u>under</u> word.")
        );
    }

    #[test]
    fn links_images_and_breaks() {
        let md = to_markdown(
            "<p>See <a href=\"https://example.org/a b\">the site</a><br>next <img src=\"p.png\" alt=\"pic\"></p>",
        )
        .unwrap();
        assert_eq!(
            md,
            "See [the site](https://example.org/a%20b)\\\nnext ![pic](p.png)"
        );
    }

    #[test]
    fn paragraphs_split_blocks() {
        assert_eq!(
            to_markdown("<p>one</p><p>two &amp; three</p>").as_deref(),
            Some("one\n\ntwo & three")
        );
    }

    #[test]
    fn a_table_becomes_a_markdown_table() {
        let md = to_markdown(
            "<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td><b>2</b></td></tr></table>",
        )
        .unwrap();
        assert_eq!(md, "| A | B |\n| --- | --- |\n| 1 | **2** |");
    }

    #[test]
    fn unknown_tags_and_unclosed_tags_stay_text() {
        assert_eq!(to_markdown("<div>x</div>"), None);
        assert_eq!(to_markdown("<script>x</script>"), None);
        assert_eq!(to_markdown("<b>never closed"), None);
        assert_eq!(to_markdown("<b>x</i>"), None);
        assert_eq!(to_markdown("plain text"), None);
        assert_eq!(to_markdown("<p>1 < 2"), None);
    }

    #[test]
    fn markdown_characters_in_text_are_escaped() {
        assert_eq!(
            to_markdown("<p>a*b_c [d]</p>").as_deref(),
            Some("a\\*b\\_c \\[d\\]")
        );
    }

    #[test]
    fn hostile_input_is_bounded() {
        let deep = "<b>".repeat(100);
        assert_eq!(to_markdown(&deep), None);
        let many = "<p>x</p>".repeat(30_000);
        assert_eq!(to_markdown(&many), None);
    }
}
