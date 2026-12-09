//! What the mapping produces: a notebook as folders, files, and bytes in memory. The engine
//! writes it to disk (docs/onenote-import.md section 11).

use std::sync::Arc;

use notecraft_markdown::TagSet;

/// Start of a placeholder that stands for the stored path of an attachment in a page's text
/// and canvas block. The writer stores the bytes, then replaces each placeholder with the link
/// the store returned (see [`replace_tokens`]).
pub const TOKEN_PREFIX: &str = "import-attachment-";
const TOKEN_SUFFIX: &str = "-end";

/// The placeholder for attachment number `n` of a page.
pub(crate) fn token(n: usize) -> String {
    format!("{TOKEN_PREFIX}{n}{TOKEN_SUFFIX}")
}

/// Replace every attachment placeholder in `text` with what `link` returns for it. A
/// placeholder `link` has no answer for is left as it is.
pub fn replace_tokens(text: &str, link: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(TOKEN_PREFIX) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let digits = from
            .get(TOKEN_PREFIX.len()..)
            .map(|r| r.bytes().take_while(u8::is_ascii_digit).count())
            .unwrap_or(0);
        let end = TOKEN_PREFIX.len() + digits;
        let whole_end = end + TOKEN_SUFFIX.len();
        let whole = from
            .get(..whole_end)
            .filter(|w| digits > 0 && w.ends_with(TOKEN_SUFFIX));
        match whole {
            Some(whole) => {
                match link(whole) {
                    Some(replacement) => out.push_str(&replacement),
                    None => out.push_str(whole),
                }
                rest = from.get(whole_end..).unwrap_or("");
            }
            None => {
                out.push_str(TOKEN_PREFIX);
                rest = from.get(TOKEN_PREFIX.len()..).unwrap_or("");
            }
        }
    }
    out.push_str(rest);
    out
}

/// A file a page needs next to it: a picture or an attached file.
#[derive(Clone, Debug)]
pub struct Attachment {
    /// The placeholder in the page text.
    pub token: String,
    /// The file name to store it under.
    pub name: String,
    pub data: Arc<Vec<u8>>,
}

/// One page of a section.
#[derive(Clone, Debug)]
pub struct ImportPage {
    /// The file name inside the section folder, with its extension.
    pub file: String,
    /// The page title.
    pub title: String,
    /// 0 for a page, 1 for a subpage, 2 for a sub-subpage.
    pub level: u8,
    /// The whole page file. Attachment placeholders are still in it.
    pub text: String,
    pub attachments: Vec<Attachment>,
    /// The GUID of the page in the OneNote file (its object space), when it has one.
    pub guid: Option<String>,
}

/// A section folder.
#[derive(Clone, Debug)]
pub struct ImportSection {
    /// The folder name, unique among its siblings.
    pub dir: String,
    /// The name OneNote showed.
    pub name: String,
    /// Tab color as 0xRRGGBB, when the file gave one.
    pub color: Option<u32>,
    /// The GUID of the section in the OneNote file, when it has one.
    pub guid: Option<String>,
    pub pages: Vec<ImportPage>,
}

/// A section group folder.
#[derive(Clone, Debug)]
pub struct ImportGroup {
    pub dir: String,
    pub name: String,
    pub children: Vec<ImportNode>,
}

#[derive(Clone, Debug)]
pub enum ImportNode {
    Section(ImportSection),
    Group(ImportGroup),
}

impl ImportNode {
    pub fn dir(&self) -> &str {
        match self {
            Self::Section(s) => &s.dir,
            Self::Group(g) => &g.dir,
        }
    }
}

/// What was done, in numbers (the same ones the report page shows).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub sections: usize,
    pub groups: usize,
    pub pages: usize,
    pub deleted_pages: usize,
    pub conflict_pages: usize,
    /// Pages skipped because they are password protected or could not be read.
    pub failed_pages: usize,
    /// Sections that could not be read (including password protected ones).
    pub skipped_sections: usize,
    pub tables: usize,
    /// Merged table cells (each stays one cell; observed, section 13.8).
    pub tables_merged: usize,
    /// Equations written as LaTeX that NoteCraft sets.
    pub equations: usize,
    /// File printouts: the file and its page pictures (observed, section 13.10).
    pub printouts: usize,
    pub pictures: usize,
    pub files: usize,
    /// Pictures and files the file refers to but holds no data for (not imported).
    pub missing_data: usize,
    pub lists_items: usize,
    pub tags: usize,
    pub custom_tags: usize,
    pub links_rewritten: usize,
    /// Links kept as text only (link text kept, target not known).
    pub links_dropped: usize,
    /// Reader warnings that went into the report.
    pub warnings: usize,
}

/// The imported notebook.
#[derive(Clone, Debug)]
pub struct Imported {
    /// The notebook's display name.
    pub name: String,
    /// Top level sections and groups, in order. The first is the import report.
    pub nodes: Vec<ImportNode>,
    /// The tag gallery with the custom tags the notebook needs. The engine adopts it.
    pub tags: TagSet,
    /// The slugs of the custom tags the import added.
    pub custom_tags: Vec<String>,
    pub summary: Summary,
    /// Whether the report lists anything besides the standing notes.
    pub has_findings: bool,
    /// Pages and sections that are not in the new notebook because they could not be read
    /// (password protected, damaged, or content the file does not hold), in notebook order.
    /// Each is also on the report page. A non-empty list makes the import a partial result.
    pub unread: Vec<Unread>,
}

/// A page or section the import could not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unread {
    /// `Section / Page title` for a page, the section name for a section.
    pub what: String,
    /// Whether it is a whole section (else a page).
    pub section: bool,
    /// Why, as the reader said it.
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_replaced_and_unknown_ones_stay() {
        let text =
            "![a](import-attachment-1-end) [b](import-attachment-12-end) import-attachment-x";
        let out = replace_tokens(text, &|t| {
            (t == "import-attachment-1-end").then(|| "attachments/ab-a.png".to_owned())
        });
        assert_eq!(
            out,
            "![a](attachments/ab-a.png) [b](import-attachment-12-end) import-attachment-x"
        );
    }

    #[test]
    fn a_cut_token_is_plain_text() {
        let out = replace_tokens("import-attachment-", &|_| Some("x".to_owned()));
        assert_eq!(out, "import-attachment-");
        let out = replace_tokens("import-attachment-7", &|_| Some("x".to_owned()));
        assert_eq!(out, "import-attachment-7");
    }
}
