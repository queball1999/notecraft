//! Page ids for `notecraft://` links (docs/markdown.md sections 3.1 and 5.5): finding the
//! page a link names, giving a page an id when something links to it by URL, and the offer to
//! turn a pasted link to a page of the same notebook into a `[[Page]]` link.

use notecraft_markdown::{parse_frontmatter, NoteCraftUrl};
use notecraft_storage::{read_page_file, PageKind};

use super::page_ids::{has_id, text_with_stamps};
use super::saving::SaveOutcome;
use super::Session;

/// Pages looked through (by reading their first bytes) when the index does not know an id.
const MAX_SCANNED_PAGES: usize = 20_000;
/// Bytes read from the start of a page to find its frontmatter id.
const HEAD_BYTES: usize = 16 * 1024;

/// The `notecraft.id` of a page text, trimmed, if it has one.
pub(crate) fn frontmatter_id(text: &str) -> Option<String> {
    let fm = parse_frontmatter(text)?;
    let id = fm.notecraft("id")?.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

/// A pasted `notecraft://` link to a page of the notebook shown, offered as a page link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlPasteOffer {
    /// The page the URL was pasted into.
    pub page: String,
    /// The page the URL points to.
    pub target: String,
    /// Where the URL text sits in the page source, counted from the start of the page body
    /// (after the frontmatter, which a first save may grow), and the text itself.
    pub start: usize,
    pub end: usize,
    pub url: String,
}

/// Where the body of a page text starts: after the frontmatter, if it has one.
pub(crate) fn body_start(text: &str) -> usize {
    parse_frontmatter(text).map_or(0, |fm| fm.span.end.min(text.len()))
}

impl Session {
    /// Whether page `id` is in the tree of an open notebook.
    pub(crate) fn page_in_tree(&self, id: &str) -> bool {
        self.notebooks
            .iter()
            .any(|nb| nb.section_of_page(id).is_some())
    }

    /// The session id of the page of notebook `notebook` whose frontmatter `notecraft.id` is
    /// `fm_id`. Pages already in memory are looked at first, then the notebook index, then
    /// (for pages the index has not read yet) the start of each page file, at most
    /// [`MAX_SCANNED_PAGES`] of them.
    pub fn find_page_by_frontmatter_id(&self, notebook: &str, fm_id: &str) -> Option<String> {
        let prefix = format!("{notebook}/");
        let found = self.page_sources.iter().find_map(|(id, (_, text))| {
            let wanted = id.starts_with(&prefix)
                && frontmatter_id(text).as_deref() == Some(fm_id)
                && self.page_in_tree(id);
            wanted.then(|| id.clone())
        });
        if found.is_some() {
            return found;
        }
        let root = self.notebook_roots.get(notebook)?;
        #[cfg(not(target_arch = "wasm32"))]
        {
            use notecraft_storage::index::Index;
            let db = notecraft_storage::index_path(root);
            if db.is_file() {
                let rows = Index::open(&db)
                    .and_then(|index| index.frontmatter_ids())
                    .unwrap_or_default();
                let hit = rows
                    .into_iter()
                    .filter(|(_, _, id)| id == fm_id)
                    .map(|(_, path, _)| format!("{prefix}{path}"))
                    .find(|id| self.page_in_tree(id));
                if hit.is_some() {
                    return hit;
                }
            }
        }
        let nb = self.notebooks.iter().find(|nb| nb.id == notebook)?;
        let mut scanned = 0;
        for section in nb.all_sections() {
            for page in &section.pages {
                scanned += 1;
                if scanned > MAX_SCANNED_PAGES {
                    return None;
                }
                let rel = page.id.strip_prefix(&prefix)?;
                if head_id(&root.join(rel)).as_deref() == Some(fm_id) {
                    return Some(page.id.clone());
                }
            }
        }
        None
    }

    /// The notebook id and the frontmatter page id for page `page_id`, adding an id first
    /// when the page has none (docs/markdown.md section 3.1: an id is added when something
    /// links to the page by URL, even for a `.md` page). The id goes in through the one save
    /// path: a `.notecraft` page is stamped like any first save, and a `.md` page gets only
    /// `notecraft.id` in its frontmatter. Returns the page's session id as well, which changes
    /// when the save turns a `.md` page that has ink into a `.notecraft` page.
    pub fn ensure_page_link_ids(
        &mut self,
        page_id: &str,
    ) -> Result<(String, String, String), String> {
        let (notebook, _, _) = self
            .page_location(page_id)
            .ok_or("this page is not in a notebook folder")?;
        if self.loose.contains_key(&notebook) {
            return Err("a page opened on its own, outside a notebook, cannot be linked to".into());
        }
        if self.page_text(page_id).is_none() {
            let path = self
                .page_file_path(page_id)
                .ok_or("this page has no file yet")?;
            let result = read_page_file(&path);
            self.apply_load_result(page_id, result);
        }
        let text = self
            .page_text(page_id)
            .ok_or("the page could not be read")?
            .to_owned();
        if let Some(id) = frontmatter_id(&text) {
            return Ok((notebook, id, page_id.to_owned()));
        }
        if self.is_read_only(page_id) {
            return Err("the page is read-only, so it cannot be given an id".into());
        }
        if self.saving.conflicts.contains_key(page_id) {
            return Err("the page changed outside NoteCraft; settle that first".into());
        }
        if self.kind_of_page(page_id) == Some(PageKind::Markdown) {
            let id = self
                .ids
                .next(page_id)
                .filter(|id| !id.trim().is_empty())
                .ok_or("this build cannot make page ids")?;
            let stamped = text_with_stamps(&text, None, Some(&id), false);
            if !has_id(parse_frontmatter(&stamped).as_ref()) {
                return Err("the page frontmatter cannot take an id".into());
            }
            self.follow_text_change(page_id, &stamped);
            self.set_page_source(page_id, stamped);
        }
        self.mark_page_dirty(page_id);
        let saved_as = match self.save_page(page_id) {
            SaveOutcome::Saved | SaveOutcome::Unchanged => page_id.to_owned(),
            SaveOutcome::Promoted { new_id } => new_id,
            SaveOutcome::Conflict => {
                return Err("the page changed outside NoteCraft; settle that first".into())
            }
            SaveOutcome::Failed(reason) => {
                return Err(format!("the page cannot be saved: {reason}"))
            }
            _ => return Err("the page cannot be saved".into()),
        };
        let id = self
            .page_text(&saved_as)
            .and_then(frontmatter_id)
            .ok_or("the page could not be given an id")?;
        Ok((notebook, id, saved_as))
    }

    /// The `notecraft://` URL of page `page_id`; see [`Self::ensure_page_link_ids`].
    pub fn page_link_url(&mut self, page_id: &str) -> Result<(String, String), String> {
        let (notebook, id, page) = self.ensure_page_link_ids(page_id)?;
        Ok((NoteCraftUrl::for_page(&notebook, &id).to_url(), page))
    }

    /// The offer to turn a pasted link into a page link, while it still applies: the page it
    /// was pasted into is shown and the URL is still in the text where it was pasted.
    pub fn url_paste_offer(&self) -> Option<&UrlPasteOffer> {
        let offer = self.url_paste.as_ref()?;
        self.url_paste_span(offer)?;
        Some(offer)
    }

    /// Where the URL of `offer` is in the page text now, if it is still there and the offer
    /// still applies.
    pub(crate) fn url_paste_span(&self, offer: &UrlPasteOffer) -> Option<std::ops::Range<usize>> {
        if self.selection.page.as_deref() != Some(offer.page.as_str())
            || !self.page_in_tree(&offer.target)
        {
            return None;
        }
        let text = self.page_text(&offer.page)?;
        let base = body_start(text);
        let (start, end) = (base + offer.start, base + offer.end);
        (text.get(start..end) == Some(offer.url.as_str())).then_some(start..end)
    }

    pub(crate) fn offer_url_paste(&mut self, offer: UrlPasteOffer) {
        self.url_paste = Some(offer);
        self.mark_changed();
    }

    /// Drop the offer. Returns whether there was one.
    pub fn dismiss_url_paste(&mut self) -> bool {
        let was = self.url_paste.take().is_some();
        if was {
            self.mark_changed();
        }
        was
    }
}

/// The frontmatter id found in the first bytes of the file at `path`.
fn head_id(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    let mut head = Vec::with_capacity(HEAD_BYTES);
    std::fs::File::open(path)
        .ok()?
        .take(HEAD_BYTES as u64)
        .read_to_end(&mut head)
        .ok()?;
    // A cut in the middle of a character is not a problem for the frontmatter at the start.
    let text = String::from_utf8_lossy(&head);
    frontmatter_id(&text)
}
