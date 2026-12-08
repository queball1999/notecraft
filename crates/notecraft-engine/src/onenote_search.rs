//! Search in a notebook stored in OneNote format (docs/onenote-write.md sections 13 and 23).
//!
//! The folder scan cannot see such pages, so the index is built from the tree the engine
//! holds: the sections and groups as the session shows them, and the text of every page. The
//! rows are the ones a folder refresh writes, so `search::search` reads them unchanged: the
//! sections, pages, and full text, and since section 23 the note tags, the page links (and
//! which page each one points to), and the attachments the pages carry (the files of the media
//! cache, found by name and type). The file is the notebook's index file (`meta::index_path`,
//! which for a notebook stored in OneNote format is in the app data folder, not the notebook).

use std::path::Path;

use notecraft_model::{Notebook, SectionNode};
use notecraft_storage::index::{Index, PageFacts, SectionRow, VirtualFile, VirtualPage};
use notecraft_storage::index_path;

use crate::link_index::{page_link_facts, resolve_stored_links};
use crate::onenote_store::{hash_bytes, media_dir};
use crate::search::{attachment_links, page_search_text};
use crate::tags_index::rows_for_text;

/// How deep the `attachments` folder of a section is listed (as a folder index does).
const ATTACHMENT_DEPTH: usize = 4;
/// Most attachment files listed.
const MAX_FILES: usize = 100_000;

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
    /// Pages whose note tags and page links were read in this run.
    pub facts_built: usize,
    /// Attachment files listed.
    pub files: usize,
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
    let files = attachment_files(root, &sections);
    for file in &files {
        state = fold(state, file.path.as_bytes());
        state = fold(state, &file.size.to_le_bytes());
        state = fold(state, &file.modified.to_le_bytes());
    }
    let db = index_path(root);
    if last == Some(state) && db.is_file() {
        return Ok(SyncOutcome {
            fingerprint: state,
            pages: pages.len(),
            text_built: 0,
            facts_built: 0,
            files: files.len(),
            unchanged: true,
        });
    }
    if let Some(dir) = db.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut index = Index::open(&db).map_err(|e| e.to_string())?;
    let known: std::collections::HashMap<String, notecraft_storage::index::VirtualState> = index
        .virtual_states()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|state| (state.id.clone(), state))
        .collect();
    let (mut built, mut facts_built) = (0, 0);
    let rows: Vec<VirtualPage> = pages
        .into_iter()
        .map(|(mut page, text)| {
            let seen = known.get(&page.id);
            let same_text =
                seen.is_some_and(|s| s.text_hash == Some(page.hash) && s.title == page.title);
            if !same_text {
                let (_, body) = page_search_text(text);
                page.body = Some(body);
                built += 1;
            }
            // The tags and links are read again for a page whose text changed, and for a page
            // an older index never read them for.
            let facts_current = seen
                .is_some_and(|s| s.tags_hash == Some(page.hash) && s.links_hash == Some(page.hash));
            if !(same_text && facts_current) {
                let (links, aliases) = page_link_facts(text);
                page.facts = Some(PageFacts {
                    tags: rows_for_text(text),
                    links,
                    aliases,
                });
                facts_built += 1;
            }
            page.attachment_links = attachment_links(text, &page.path);
            page
        })
        .collect();
    index
        .replace_virtual(&sections, &rows, &files)
        .map_err(|e| e.to_string())?;
    resolve_stored_links(&mut index)?;
    Ok(SyncOutcome {
        fingerprint: state,
        pages: rows.len(),
        text_built: built,
        facts_built,
        files: files.len(),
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
                            path: path_of(&page.id),
                            section: path.clone(),
                            title: page.title.clone(),
                            level: page.level,
                            collapsed: page.collapsed,
                            modified: 0,
                            hash,
                            body: None,
                            facts: None,
                            attachment_links: Vec::new(),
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

/// The files of the media cache that pages of `sections` carry: the `attachments` folder of
/// every section, as paths from the notebook folder, the way a folder index lists them.
fn attachment_files(root: &Path, sections: &[SectionRow]) -> Vec<VirtualFile> {
    let media = media_dir(root);
    let mut out: Vec<VirtualFile> = Vec::new();
    for section in sections.iter().filter(|s| s.kind == "section") {
        let mut stack = vec![(
            media.join(&section.path).join("attachments"),
            format!("{}/attachments", section.path),
            0usize,
        )];
        while let Some((dir, rel, depth)) = stack.pop() {
            let Ok(read) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<_> = read.flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let child = format!("{rel}/{name}");
                if meta.is_dir() {
                    if depth + 1 < ATTACHMENT_DEPTH {
                        stack.push((entry.path(), child, depth + 1));
                    }
                } else if meta.is_file() && out.len() < MAX_FILES {
                    let modified = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
                    out.push(VirtualFile {
                        path: child,
                        section: section.path.clone(),
                        size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
                        modified,
                    });
                }
            }
        }
    }
    out
}
