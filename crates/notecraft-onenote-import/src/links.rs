//! `onenote:` links to pages of the imported notebook become `[[Page]]` links
//! (docs/markdown.md section 5; docs/onenote-import.md section 5, decision 9).
//!
//! The specifications do not give the form of an `onenote:` URL. [MS-ONE] 2.2.58 says only that
//! a page's NotebookManagementEntityGuid "can be used to construct a hyperlink to a page". So a
//! link is matched by looking for that GUID anywhere in the URL, in any of its text forms. This
//! is unverified against real files until the sample corpus is in (tests README).

use std::collections::HashMap;

/// What a link turned out to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LinkKind {
    /// Not an `onenote:` link.
    Other,
    /// A page of the imported notebook: the `[[...]]` target.
    Page(String),
    /// An `onenote:` link to a section (no page id): NoteCraft has no section link, so it
    /// stays an ordinary link whose address is written back as it is (docs/onenote-write.md
    /// section 24.6).
    Section,
    /// An `onenote:` link that names nothing in this notebook.
    Outside,
}

#[derive(Default)]
pub(crate) struct PageLinks {
    by_guid: HashMap<String, String>,
    /// The ways a link to the page can be written (`Plan`, `Work/Plan`), by GUID: link text
    /// that is one of them is kept as the target, so `[[Work/Plan]]` comes back as written.
    forms: HashMap<String, Vec<String>>,
}

/// A GUID in text form as lowercase hex with no braces or dashes, or `None`.
fn normalize(guid: &str) -> Option<String> {
    let hex: String = guid
        .chars()
        .filter(|c| !matches!(c, '{' | '}' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hex)
}

/// Every GUID written as 8-4-4-4-12 hex digits in `text`, normalized.
fn guids_in(text: &str) -> Vec<String> {
    const PARTS: [usize; 5] = [8, 4, 4, 4, 12];
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() && found.len() < 64 {
        let mut at = i;
        let mut ok = true;
        for (n, len) in PARTS.iter().enumerate() {
            if n > 0 {
                if bytes.get(at) != Some(&b'-') {
                    ok = false;
                    break;
                }
                at += 1;
            }
            let part = bytes.get(at..at + len);
            if !part.is_some_and(|p| p.iter().all(u8::is_ascii_hexdigit)) {
                ok = false;
                break;
            }
            at += len;
        }
        if ok {
            if let Some(g) = text.get(i..at).and_then(normalize) {
                found.push(g);
            }
            i = at;
        } else {
            i += 1;
        }
    }
    found
}

impl PageLinks {
    /// Remember another way to write a link to the page with `guid`.
    pub(crate) fn add_form(&mut self, guid: &str, form: String) {
        if let Some(key) = normalize(guid) {
            self.forms.entry(key).or_default().push(form);
        }
    }

    /// The form of the link to the page `url` names that `shown` spells, when it is one.
    pub(crate) fn form_of(&self, url: &str, shown: &str) -> Option<String> {
        let shown = shown.trim();
        guids_in(url).into_iter().find_map(|g| {
            self.forms
                .get(&g)?
                .iter()
                .find(|f| f.eq_ignore_ascii_case(shown))
                .cloned()
        })
    }

    /// Remember that the page with `guid` is written as `[[target]]`.
    pub(crate) fn insert(&mut self, guid: &str, target: String) {
        if let Some(key) = normalize(guid) {
            self.by_guid.entry(key).or_insert(target);
        }
    }

    pub(crate) fn classify(&self, url: &str) -> LinkKind {
        let url = url.trim();
        let is_onenote = url
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("onenote:"));
        if !is_onenote {
            return LinkKind::Other;
        }
        for g in guids_in(url) {
            if let Some(target) = self.by_guid.get(&g) {
                return LinkKind::Page(target.clone());
            }
        }
        match notecraft_onenote::observed::links::parse_onenote(url) {
            Some(t) if t.section_id.is_some() && t.page_id.is_none() => LinkKind::Section,
            _ => LinkKind::Outside,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links() -> PageLinks {
        let mut links = PageLinks::default();
        links.insert("{11111111-2222-3333-4444-555555555555}", "Plan".to_owned());
        links
    }

    #[test]
    fn a_link_with_a_known_page_guid_resolves() {
        let url = "onenote:https://x/Plan.one#Plan&section-id={AAAAAAAA-0000-0000-0000-000000000000}&page-id={11111111-2222-3333-4444-555555555555}&end";
        assert_eq!(links().classify(url), LinkKind::Page("Plan".to_owned()));
        let upper = "ONENOTE:#p&page-id={11111111-2222-3333-4444-555555555555}";
        assert_eq!(links().classify(upper), LinkKind::Page("Plan".to_owned()));
    }

    #[test]
    fn unknown_guids_are_outside_and_other_urls_are_not_ours() {
        assert_eq!(
            links().classify("onenote:#x&page-id={99999999-2222-3333-4444-555555555555}"),
            LinkKind::Outside
        );
        assert_eq!(links().classify("onenote:#no-guid"), LinkKind::Outside);
        assert_eq!(
            links().classify("onenote:A.one#section-id={99999999-2222-3333-4444-555555555555}&end"),
            LinkKind::Section
        );
        assert_eq!(links().classify("https://example.com/"), LinkKind::Other);
        assert_eq!(links().classify(""), LinkKind::Other);
    }

    #[test]
    fn guid_scan_is_bounded_and_safe_on_odd_text() {
        let many = "{11111111-2222-3333-4444-555555555555}".repeat(1000);
        assert!(guids_in(&many).len() <= 64);
        assert!(guids_in("\u{e9}\u{e9}-----").is_empty());
    }
}
