//! An index of a notebook whose pages are not files (a notebook stored in OneNote format,
//! docs/onenote-write.md section 3.7).
//!
//! The folder scan cannot see such pages, so the engine hands over the tree it holds in
//! memory: the sections and groups, and each page with its plain text. The rows are the same
//! ones a folder refresh writes (`sections`, `pages`, `fts_pages`), so search reads them the
//! same way. A page row is keyed by the page id and its `path` is a name that only has to be
//! unique inside the notebook.

use std::collections::HashSet;

use rusqlite::params;

use super::{Index, SectionRow};

/// One page of a notebook without page files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualPage {
    /// `<notebook id>/<path>`, the id the engine uses.
    pub id: String,
    /// A name unique in the notebook (the `pages.path` column).
    pub path: String,
    /// Path of the section that holds the page.
    pub section: String,
    pub title: String,
    pub level: u8,
    pub collapsed: bool,
    /// Last change, milliseconds since the Unix epoch (0 when unknown).
    pub modified: i64,
    /// Hash of the page text this row stands for. The full-text row is kept while it does
    /// not change.
    pub hash: i64,
    /// The plain text of the page. `None` keeps the full-text row built before, which the
    /// caller does only when `hash` is the one [`Index::page_hashes`] reports for the page.
    pub body: Option<String>,
}

impl Index {
    /// The `(page id, hash, title)` of every page whose text is built, so the caller can
    /// leave the full-text row of an unchanged page alone.
    pub fn page_hashes(&self) -> rusqlite::Result<Vec<(String, i64, String)>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, text_hash, title FROM pages WHERE text_hash IS NOT NULL")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        rows.collect()
    }

    /// Replace the whole index with `sections` and `pages`, in order. One transaction, so a
    /// failure leaves the index as it was. Links, tags, and attachments are cleared: nothing
    /// fills them for such a notebook.
    pub fn replace_virtual(
        &mut self,
        sections: &[SectionRow],
        pages: &[VirtualPage],
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        for table in [
            "sections",
            "pages",
            "links",
            "tags",
            "attachments",
            "attachment_refs",
            "page_aliases",
        ] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        for (ord, s) in sections.iter().enumerate() {
            tx.execute(
                "INSERT OR REPLACE INTO sections (path, parent, name, kind, color, ord)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    s.path,
                    s.parent,
                    s.name,
                    s.kind,
                    s.color.map(i64::from),
                    i64::try_from(ord).unwrap_or(i64::MAX)
                ],
            )?;
        }
        // Full-text rows of pages that are gone go; the rest stay unless a body is given.
        let keep: HashSet<&str> = pages.iter().map(|p| p.id.as_str()).collect();
        let stale: Vec<String> = {
            let mut stmt = tx.prepare("SELECT DISTINCT page FROM fts_pages")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.flatten()
                .filter(|id| !keep.contains(id.as_str()))
                .collect()
        };
        for id in stale {
            tx.execute("DELETE FROM fts_pages WHERE page = ?1", [&id])?;
        }
        for (ord, p) in pages.iter().enumerate() {
            let size = p
                .body
                .as_ref()
                .map_or(0, |b| i64::try_from(b.len()).unwrap_or(0));
            tx.execute(
                "INSERT OR REPLACE INTO pages
                 (id, path, section, title, kind, level, ord, created, modified, size, hash,
                  collapsed, text_hash)
                 VALUES (?1, ?2, ?3, ?4, 'markdown', ?5, ?6, ?7, ?7, ?8, ?9, ?10, ?9)",
                params![
                    p.id,
                    p.path,
                    p.section,
                    p.title,
                    i64::from(p.level),
                    i64::try_from(ord).unwrap_or(i64::MAX),
                    p.modified,
                    size,
                    p.hash,
                    i64::from(p.collapsed),
                ],
            )?;
            if let Some(body) = &p.body {
                tx.execute("DELETE FROM fts_pages WHERE page = ?1", [&p.id])?;
                tx.execute(
                    "INSERT INTO fts_pages (page, title, body) VALUES (?1, ?2, ?3)",
                    params![p.id, p.title, body],
                )?;
            }
        }
        tx.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::TextScope;

    fn section(path: &str) -> SectionRow {
        SectionRow {
            path: path.to_owned(),
            parent: String::new(),
            name: path.to_owned(),
            kind: "section".to_owned(),
            color: Some(0x11_2233),
        }
    }

    fn page(id: &str, section: &str, title: &str, hash: i64, body: Option<&str>) -> VirtualPage {
        VirtualPage {
            id: id.to_owned(),
            path: id.to_owned(),
            section: section.to_owned(),
            title: title.to_owned(),
            level: 0,
            collapsed: false,
            modified: 5,
            hash,
            body: body.map(str::to_owned),
        }
    }

    #[test]
    fn a_virtual_index_is_searched_like_a_folder_index() {
        let mut index = Index::open_in_memory().expect("index");
        index
            .replace_virtual(
                &[section("Work"), section("Home")],
                &[
                    page("nb/Work/a", "Work", "Plan", 1, Some("the tent is red")),
                    page("nb/Home/b", "Home", "List", 2, Some("milk and bread")),
                ],
            )
            .expect("replace");
        let hits = index
            .search_text("tent", TextScope::All, 10)
            .expect("search");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "nb/Work/a");
        let scoped = index
            .search_text("milk", TextScope::Section("Work"), 10)
            .expect("search");
        assert!(scoped.is_empty());
        let side = index.sidebar().expect("sidebar");
        assert_eq!(side.sections.len(), 2);
        assert_eq!(side.pages.len(), 2);
        assert!(index.pages_needing_text().expect("needing").is_empty());
    }

    #[test]
    fn an_unchanged_page_keeps_its_text_and_a_removed_page_loses_it() {
        let mut index = Index::open_in_memory().expect("index");
        index
            .replace_virtual(
                &[section("Work")],
                &[
                    page("nb/Work/a", "Work", "Plan", 1, Some("alpha text")),
                    page("nb/Work/b", "Work", "Other", 2, Some("beta text")),
                ],
            )
            .expect("replace");
        let known = index.page_hashes().expect("hashes");
        assert_eq!(known.len(), 2);
        index
            .replace_virtual(
                &[section("Work")],
                &[page("nb/Work/a", "Work", "Plan", 1, None)],
            )
            .expect("replace");
        assert_eq!(
            index
                .search_text("alpha", TextScope::All, 10)
                .expect("s")
                .len(),
            1
        );
        assert!(index
            .search_text("beta", TextScope::All, 10)
            .expect("s")
            .is_empty());
    }
}
