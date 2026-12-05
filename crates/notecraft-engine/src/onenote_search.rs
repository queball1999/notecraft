//! Search in a notebook stored in OneNote format (docs/onenote-write.md section 12).
//!
//! The folder scan cannot see such pages, so the index is built from the tree the engine
//! holds: the sections and groups as the session shows them, and the text of every page. The
//! rows are the ones a folder refresh writes, so `search::search` reads them unchanged. The
//! file lives where a folder index lives (`<notebook folder>/.notecraft/index.sqlite`).

use std::path::Path;

use notecraft_model::{Notebook, SectionNode};
use notecraft_storage::index::{Index, SectionRow, VirtualPage};
use notecraft_storage::index_path;

use crate::onenote_store::hash_bytes;
use crate::search::page_search_text;

/// A hash as the signed number the index column holds.
fn signed(hash: u64) -> i64 {
    i64::from_ne_bytes(hash.to_ne_bytes())
}

/// Fold `bytes` into `state`.
fn fold(state: u64, bytes: &[u8]) -> u64 {
    state.rotate_left(5) ^ hash_bytes(bytes)
}

/// What [`sync_index`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncOutcome {
    /// Fingerprint of the tree and texts that were indexed; hand it back as `last` to skip the
    /// work while nothing changed.
    pub fingerprint: u64,
    /// Pages in the index.
    pub pages: usize,
    /// Pages whose search text was built in this run.
    pub text_built: usize,
    /// The index was already current (`last` matched), so nothing was read or written.
    pub unchanged: bool,
}

/// Bring the index of the notebook at `root` in line with `notebook`. `text_of` gives the
/// markdown of a page by id. With `last` set to the fingerprint of the previous run the call
/// returns at once when nothing changed and the index file is still there.
pub fn sync_index<'a>(
    root: &Path,
    notebook: &Notebook,
    last: Option<u64>,
    text_of: &dyn Fn(&str) -> Option<&'a str>,
) -> Result<SyncOutcome, String> {
    let prefix = format!("{}/", notebook.id);
    let path_of = |id: &str| id.strip_prefix(&prefix).unwrap_or(id).to_owned();
    let mut sections: Vec<SectionRow> = Vec::new();
    let mut pages: Vec<(VirtualPage, &'a str)> = Vec::new();
    let mut state = fold(0, notebook.id.as_bytes());
    collect(
        &notebook.sections,
        "",
        &path_of,
        text_of,
        &mut sections,
        &mut pages,
        &mut state,
    );
    let db = index_path(root);
    if last == Some(state) && db.is_file() {
        return Ok(SyncOutcome {
            fingerprint: state,
            pages: pages.len(),
            text_built: 0,
            unchanged: true,
        });
    }
    if let Some(dir) = db.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut index = Index::open(&db).map_err(|e| e.to_string())?;
    let known: std::collections::HashMap<String, (i64, String)> = index
        .page_hashes()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(id, hash, title)| (id, (hash, title)))
        .collect();
    let mut built = 0;
    let rows: Vec<VirtualPage> = pages
        .into_iter()
        .map(|(mut page, text)| {
            let same = known
                .get(&page.id)
                .is_some_and(|(hash, title)| *hash == page.hash && *title == page.title);
            if !same {
                let (_, body) = page_search_text(text);
                page.body = Some(body);
                built += 1;
            }
            page
        })
        .collect();
    index
        .replace_virtual(&sections, &rows)
        .map_err(|e| e.to_string())?;
    Ok(SyncOutcome {
        fingerprint: state,
        pages: rows.len(),
        text_built: built,
        unchanged: false,
    })
}

fn collect<'a>(
    nodes: &[SectionNode],
    parent: &str,
    path_of: &dyn Fn(&str) -> String,
    text_of: &dyn Fn(&str) -> Option<&'a str>,
    sections: &mut Vec<SectionRow>,
    pages: &mut Vec<(VirtualPage, &'a str)>,
    state: &mut u64,
) {
    for node in nodes {
        match node {
            SectionNode::Section(sec) => {
                let path = path_of(&sec.id);
                *state = fold(*state, path.as_bytes());
                *state = fold(*state, sec.name.as_bytes());
                *state = fold(*state, &sec.color.to_le_bytes());
                sections.push(SectionRow {
                    path: path.clone(),
                    parent: parent.to_owned(),
                    name: sec.name.clone(),
                    kind: "section".to_owned(),
                    color: Some(sec.color),
                });
                for page in &sec.pages {
                    let text = text_of(&page.id).unwrap_or("");
                    let hash = signed(hash_bytes(text.as_bytes()));
                    *state = fold(*state, page.id.as_bytes());
                    *state = fold(*state, page.title.as_bytes());
                    *state = fold(*state, &[page.level, u8::from(page.collapsed)]);
                    *state = fold(*state, &hash.to_le_bytes());
                    pages.push((
                        VirtualPage {
                            id: page.id.clone(),
                            path: page.id.clone(),
                            section: path.clone(),
                            title: page.title.clone(),
                            level: page.level,
                            collapsed: page.collapsed,
                            modified: 0,
                            hash,
                            body: None,
                        },
                        text,
                    ));
                }
            }
            SectionNode::Group(group) => {
                let path = path_of(&group.id);
                *state = fold(*state, path.as_bytes());
                *state = fold(*state, group.name.as_bytes());
                sections.push(SectionRow {
                    path: path.clone(),
                    parent: parent.to_owned(),
                    name: group.name.clone(),
                    kind: "group".to_owned(),
                    color: None,
                });
                collect(
                    &group.children,
                    &path,
                    path_of,
                    text_of,
                    sections,
                    pages,
                    state,
                );
            }
        }
    }
}

/// Index the notebook folder `root` (stored in OneNote format) without a session: read it
/// through the store and build the index from what was read. Used by the command line.
pub fn index_folder(root: &Path) -> Result<SyncOutcome, String> {
    let loaded =
        crate::onenote_store::open(root, &Default::default()).map_err(|e| e.to_string())?;
    let texts = &loaded.book.texts;
    sync_index(root, &loaded.notebook, None, &|id| {
        texts.get(id).map(String::as_str)
    })
}
