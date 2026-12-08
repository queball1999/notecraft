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

use super::refresh::mime_for;
use super::{Index, LinkRow, SectionRow, TagRow};

/// Most alias rows kept for one page.
const MAX_ALIASES: usize = 64;
/// Most attachment links recorded for one page.
const MAX_REFS: usize = 1_000;

fn to_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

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
    /// The note tags, page links, and aliases of the page. `None` keeps the rows built
    /// before, which the caller does only when [`Index::virtual_states`] says they are
    /// current for `hash`.
    pub facts: Option<PageFacts>,
    /// The attachments the page links to, as paths from the notebook folder
    /// (`<section path>/attachments/<name>`). Always the full list: the references are built
    /// again on every call, and a name that is not in the file list is skipped.
    pub attachment_links: Vec<String>,
}

/// What the engine reads from a page's markdown: its note tags, page links, and aliases.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageFacts {
    pub tags: Vec<TagRow>,
    pub links: Vec<LinkRow>,
    pub aliases: Vec<String>,
}

/// One attachment file of a notebook without page files (a file in the media cache).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualFile {
    /// Path from the notebook folder, `<section path>/attachments/<stored name>`.
    pub path: String,
    /// Path of the section that holds the file.
    pub section: String,
    pub size: i64,
    /// Modified time, milliseconds since the Unix epoch.
    pub modified: i64,
}

/// What the index holds for one page, so the caller knows what to build again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualState {
    pub id: String,
    pub title: String,
    /// The hash the full-text row was built from (`None` when there is none).
    pub text_hash: Option<i64>,
    /// The hash the tag rows were built from.
    pub tags_hash: Option<i64>,
    /// The hash the link rows were built from.
    pub links_hash: Option<i64>,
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

    /// What the index holds for each page: the hashes the text, tag, and link rows were built
    /// from.
    pub fn virtual_states(&self) -> rusqlite::Result<Vec<VirtualState>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, title, text_hash, tags_hash, links_hash FROM pages")?;
        let rows = stmt.query_map([], |row| {
            Ok(VirtualState {
                id: row.get(0)?,
                title: row.get(1)?,
                text_hash: row.get(2)?,
                tags_hash: row.get(3)?,
                links_hash: row.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// Replace the whole index with `sections`, `pages`, and the attachment `files`, in
    /// order. One transaction, so a failure leaves the index as it was. The text, tag, and
    /// link rows of a page that has none to give (`body` or `facts` is `None`) stay as they
    /// were; those of a page that is gone are dropped. Which page a link points to is not
    /// decided here: the engine resolves the stored links afterwards.
    pub fn replace_virtual(
        &mut self,
        sections: &[SectionRow],
        pages: &[VirtualPage],
        files: &[VirtualFile],
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        for table in ["sections", "pages", "attachments", "attachment_refs"] {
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
        for (table, column) in [
            ("tags", "page"),
            ("links", "source_page"),
            ("page_aliases", "page"),
        ] {
            let gone: Vec<String> = {
                let mut stmt = tx.prepare(&format!("SELECT DISTINCT {column} FROM {table}"))?;
                let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
                rows.flatten()
                    .filter(|id| !keep.contains(id.as_str()))
                    .collect()
            };
            for id in gone {
                tx.execute(&format!("DELETE FROM {table} WHERE {column} = ?1"), [&id])?;
            }
        }
        for (ord, p) in pages.iter().enumerate() {
            let size = p
                .body
                .as_ref()
                .map_or(0, |b| i64::try_from(b.len()).unwrap_or(0));
            tx.execute(
                "INSERT OR REPLACE INTO pages
                 (id, path, section, title, kind, level, ord, created, modified, size, hash,
                  collapsed, text_hash, tags_hash, links_hash)
                 VALUES (?1, ?2, ?3, ?4, 'markdown', ?5, ?6, ?7, ?7, ?8, ?9, ?10, ?9, ?9, ?9)",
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
            if let Some(facts) = &p.facts {
                tx.execute("DELETE FROM tags WHERE page = ?1", [&p.id])?;
                for row in &facts.tags {
                    tx.execute(
                        "INSERT INTO tags (page, tag, start_byte, end_byte, holder_start,
                                           holder_end, body, checked)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            p.id,
                            row.tag,
                            to_i64(row.start_byte),
                            to_i64(row.end_byte),
                            to_i64(row.holder_start),
                            to_i64(row.holder_end),
                            row.text,
                            row.checked.map(i64::from),
                        ],
                    )?;
                }
                tx.execute("DELETE FROM links WHERE source_page = ?1", [&p.id])?;
                tx.execute("DELETE FROM page_aliases WHERE page = ?1", [&p.id])?;
                for link in &facts.links {
                    tx.execute(
                        "INSERT INTO links (source_page, target_text, resolved_page, start_byte,
                                            end_byte)
                         VALUES (?1, ?2, NULL, ?3, ?4)",
                        params![
                            p.id,
                            link.target_text,
                            to_i64(link.start_byte),
                            to_i64(link.end_byte)
                        ],
                    )?;
                }
                for alias in facts.aliases.iter().take(MAX_ALIASES) {
                    tx.execute(
                        "INSERT INTO page_aliases (page, alias) VALUES (?1, ?2)",
                        params![p.id, alias],
                    )?;
                }
            }
        }
        for file in files {
            let name = file.path.rsplit('/').next().unwrap_or(&file.path);
            tx.execute(
                "INSERT OR REPLACE INTO attachments (path, size, mime, hash, section, modified)
                 VALUES (?1, ?2, ?3, NULL, ?4, ?5)",
                params![
                    file.path,
                    file.size,
                    mime_for(name),
                    file.section,
                    file.modified
                ],
            )?;
        }
        for page in pages {
            for path in page.attachment_links.iter().take(MAX_REFS) {
                tx.execute(
                    "INSERT OR IGNORE INTO attachment_refs (attachment, page)
                     SELECT path, ?2 FROM attachments WHERE path = ?1",
                    params![path, page.id],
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
            facts: None,
            attachment_links: Vec::new(),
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
                &[],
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
                &[],
            )
            .expect("replace");
        let known = index.page_hashes().expect("hashes");
        assert_eq!(known.len(), 2);
        index
            .replace_virtual(
                &[section("Work")],
                &[page("nb/Work/a", "Work", "Plan", 1, None)],
                &[],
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
