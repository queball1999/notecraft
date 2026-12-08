//! Page links and file links (docs/onenote-write.md section 24).
//!
//! A `[[Page]]` link of a NoteCraft page becomes a OneNote page link: the field code of a
//! hyperlink whose target is the `onenote:` form OneNote makes (`notecraft_onenote::observed::
//! links::onenote_target`), with the file name of the section, the title of the page, and the
//! GUIDs of the section and the page. The mapping needs those, so the caller hands in a
//! [`LinkMap`] of every page a link can point to. A link that points to nothing is written as
//! its source text (`[[Page]]`), which the import reads back as a link again.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use notecraft_markdown::{LinkIndex, LinkPage};
use notecraft_onenote::observed::links::onenote_target;

/// A page a link can point to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LinkTarget {
    /// The page id (any text that is unique in the map).
    pub id: String,
    /// Path from the notebook folder with `/` separators and the extension (`Work/Plan.md`):
    /// what `[[Section/Page]]` and `[[Page]]` are resolved against (docs/markdown.md 5.3).
    pub path: String,
    /// The title the page has in the OneNote file.
    pub title: String,
    /// The file name of the section the page is in (`Work.one`).
    pub section_file: String,
    /// The GUID of the section (the file identity), as text.
    pub section_guid: String,
    /// The GUID of the page, as text. A page that has none yet cannot be linked to.
    pub page_guid: Option<String>,
}

struct Built {
    index: LinkIndex,
    by_id: HashMap<String, usize>,
}

/// Every page of a notebook a link can point to. Cheap to clone (share it with an `Arc`).
#[derive(Default)]
pub struct LinkMap {
    pub pages: Vec<LinkTarget>,
    built: OnceLock<Built>,
}

impl std::fmt::Debug for LinkMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkMap")
            .field("pages", &self.pages.len())
            .finish()
    }
}

impl PartialEq for LinkMap {
    fn eq(&self, other: &Self) -> bool {
        self.pages == other.pages
    }
}

impl Eq for LinkMap {}

impl Clone for LinkMap {
    fn clone(&self) -> Self {
        Self::new(self.pages.clone())
    }
}

impl LinkMap {
    pub fn new(pages: Vec<LinkTarget>) -> Self {
        Self {
            pages,
            built: OnceLock::new(),
        }
    }

    pub fn shared(pages: Vec<LinkTarget>) -> Arc<Self> {
        Arc::new(Self::new(pages))
    }

    fn built(&self) -> &Built {
        self.built.get_or_init(|| Built {
            index: LinkIndex::new(
                self.pages
                    .iter()
                    .map(|p| LinkPage::new(p.id.clone(), p.path.clone()))
                    .collect(),
            ),
            by_id: self
                .pages
                .iter()
                .enumerate()
                .map(|(i, p)| (p.id.clone(), i))
                .collect(),
        })
    }

    /// The page `target`, written on the page at `from` (a path), points to, by the order of
    /// docs/markdown.md 5.3. `None` when it points to nothing.
    pub fn resolve(&self, target: &str, from: &str) -> Option<&LinkTarget> {
        let b = self.built();
        let page = b.index.resolve(target, from).page()?;
        self.pages.get(*b.by_id.get(&page.id)?)
    }

    /// The `onenote:` link to `target`, written on the page at `from`. `None` when the target
    /// points to nothing or to a page without a GUID.
    pub fn onenote_link(&self, target: &str, from: &str) -> Option<String> {
        let t = self.resolve(target, from)?;
        let page_guid = t.page_guid.as_deref()?;
        if t.section_guid.is_empty() {
            return None;
        }
        Some(onenote_target(
            &t.section_file,
            Some(&t.title),
            &t.section_guid,
            Some(page_guid),
        ))
    }
}

/// The source form of a page link, written when it points to nothing.
pub(crate) fn source_form(target: &str, shown: &str) -> String {
    if shown == target || shown.is_empty() {
        format!("[[{target}]]")
    } else {
        format!("[[{target}|{shown}]]")
    }
}

/// A local file link as a `file:` address, when `link` is an absolute path (a drive letter or a
/// leading slash). Such a link points outside the notebook, so it is an ordinary hyperlink.
pub(crate) fn file_address(link: &str) -> Option<String> {
    let t = link.trim().replace('\\', "/");
    let b = t.as_bytes();
    let drive = b.first().is_some_and(u8::is_ascii_alphabetic)
        && b.get(1) == Some(&b':')
        && b.get(2) == Some(&b'/');
    if drive {
        return Some(format!("file:///{t}"));
    }
    // A leading `//` is a network share: it is not followed.
    if t.starts_with('/') && !t.starts_with("//") {
        return Some(format!("file://{t}"));
    }
    None
}

/// The name an attachment has in the OneNote file: the last part of the link, decoded, without
/// the content-hash prefix `3f9a2c-` the attachment store puts in front. `None` when the link
/// has no usable name.
pub(crate) fn attachment_name(link: &str) -> Option<String> {
    let last = link.trim().rsplit(['/', '\\']).next()?;
    let decoded = percent_decode(last);
    let name = strip_hash_prefix(&decoded);
    let name: String = name
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c))
        .collect();
    let name = name.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

fn strip_hash_prefix(name: &str) -> &str {
    let b = name.as_bytes();
    if b.len() > 7
        && b.get(6) == Some(&b'-')
        && b.get(..6)
            .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
    {
        name.get(7..).unwrap_or(name)
    } else {
        name
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = bytes
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok());
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The extension of `name` with its dot (`.pdf`), when it has a short one.
pub(crate) fn extension_of(name: &str) -> Option<String> {
    let at = name.rfind('.')?;
    let ext = name.get(at..)?;
    (at > 0 && ext.len() > 1 && ext.len() <= 16).then(|| ext.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: &str, path: &str, title: &str, file: &str, sec: &str, page: &str) -> LinkTarget {
        LinkTarget {
            id: id.into(),
            path: path.into(),
            title: title.into(),
            section_file: file.into(),
            section_guid: sec.into(),
            page_guid: Some(page.into()),
        }
    }

    #[test]
    fn links_resolve_to_onenote_targets() {
        let map = LinkMap::new(vec![
            target(
                "a",
                "Work/Plan.md",
                "Plan",
                "Work.one",
                "{11111111-1111-4111-8111-111111111111}",
                "{22222222-2222-4222-8222-222222222222}",
            ),
            target(
                "b",
                "Home/Ideas.md",
                "Ideas",
                "Home.one",
                "{33333333-3333-4333-8333-333333333333}",
                "{44444444-4444-4444-8444-444444444444}",
            ),
        ]);
        let link = map.onenote_link("Ideas", "Work/Plan.md").unwrap();
        assert!(link.starts_with("onenote:Home.one#Ideas&section-id={33333333"));
        assert!(link.contains("&page-id={44444444-4444-4444-8444-444444444444}&end"));
        let link = map.onenote_link("Home/Ideas", "Work/Plan.md").unwrap();
        assert!(link.contains("Home.one"));
        assert!(map.onenote_link("Nope", "Work/Plan.md").is_none());
    }

    #[test]
    fn a_page_without_a_guid_is_not_linked() {
        let mut t = target("a", "A.md", "A", "S.one", "{x}", "{y}");
        t.page_guid = None;
        assert!(LinkMap::new(vec![t]).onenote_link("A", "").is_none());
    }

    #[test]
    fn file_links_and_names() {
        assert_eq!(
            file_address("C:/Users/me/50%25.txt").as_deref(),
            Some("file:///C:/Users/me/50%25.txt")
        );
        assert_eq!(
            file_address("/home/me/a.pdf").as_deref(),
            Some("file:///home/me/a.pdf")
        );
        assert!(file_address("//server/share/a.pdf").is_none());
        assert!(file_address("attachments/a.pdf").is_none());
        assert_eq!(
            attachment_name("attachments/3f9a2c-my%20budget%20%281%29.xlsx").as_deref(),
            Some("my budget (1).xlsx")
        );
        assert_eq!(
            attachment_name("attachments/readme.txt").as_deref(),
            Some("readme.txt")
        );
        assert_eq!(extension_of("a.tar.gz").as_deref(), Some(".gz"));
        assert!(extension_of("plain").is_none());
        assert_eq!(source_form("A", "A"), "[[A]]");
        assert_eq!(source_form("A", "shown"), "[[A|shown]]");
    }
}
