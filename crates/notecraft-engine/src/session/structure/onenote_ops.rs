//! Structure changes in a notebook stored in OneNote format (docs/onenote-write.md section 12):
//! new, rename, move, and delete of pages, sections, and section groups, page levels, and the
//! Recycle Bin.
//!
//! The markdown store plans a [`Transaction`](crate::undo::Transaction) of file operations and
//! reads the folder again. Here the `.one` files are written straight away (docs/onenote-write.md
//! section 3.6): a page change rewrites one section file through the store, a section change
//! moves a file and rewrites the table of contents. The tree in memory is changed only after the
//! files are, so a refused or failed change leaves it as it was. These changes are not undo
//! steps; a deleted page or section goes to the Recycle Bin instead, which puts it back.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use notecraft_model::{PageRef, Section, SectionGroup, SectionNode};
use notecraft_storage::paths::{page_file_name, unique_file_name};
use notecraft_storage::section_toml::PageListing;
use notecraft_storage::trash::{purge_slot, TrashItem, TrashKind};

use super::{
    attachment_links, base, block_len, clamp_levels, fail, find_node, height, insert_block,
    names_of, node_id, unique_dir_name, EditError, Restored, MAX_NESTING, NEW_PAGE_TITLE,
};
use crate::onenote_ops::{
    atomic, create_section_file, free_folder, free_section_file, join, move_section_files,
    read_trashed_page, rewrite_section, take_page, trash_group, trash_page, trash_section,
    trash_title, write_empty_group, write_folder_toc, DeletedPage, TocEntry,
};
use crate::onenote_store::{
    load_group_folder, load_section_file, write_section_plan, LoadedNode, OneNoteBook, OnePage,
    OneSection, SaveError, SavePage, WriteOutcome, WritePlan, Written,
};
use crate::open::DEFAULT_SECTION_COLORS;
use crate::session::Session;
use crate::undo::FileColor;

/// A section of a notebook stored in OneNote format, as a structure change sees it.
struct SecCtx {
    owner: String,
    root: PathBuf,
    model: Section,
    one: OneSection,
}

fn file_name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Page references as the list entries the level helpers work on (the page id is the key).
fn to_listing(pages: &[PageRef]) -> Vec<PageListing> {
    pages
        .iter()
        .map(|p| PageListing {
            file: p.id.clone(),
            level: p.level,
            collapsed: p.collapsed,
        })
        .collect()
}

/// The pages a list holds, with the levels and fold state of the list.
fn from_listing(list: &[PageListing], pages: &[PageRef]) -> Vec<PageRef> {
    list.iter()
        .filter_map(|entry| {
            let mut page = pages.iter().find(|p| p.id == entry.file)?.clone();
            page.level = entry.level;
            page.collapsed = entry.collapsed;
            Some(page)
        })
        .collect()
}

/// The pages of `after` whose level is not what `before` has.
fn releveled(before: &[PageRef], after: &[PageRef]) -> BTreeSet<String> {
    after
        .iter()
        .filter(|a| before.iter().find(|b| b.id == a.id).map(|b| b.level) != Some(a.level))
        .map(|a| a.id.clone())
        .collect()
}

fn section_mut<'a>(
    nodes: &'a mut [SectionNode],
    id: &str,
    depth: usize,
) -> Option<&'a mut Section> {
    if depth > MAX_NESTING + 8 {
        return None;
    }
    for node in nodes {
        match node {
            SectionNode::Section(s) if s.id == id => return Some(s),
            SectionNode::Section(_) => {}
            SectionNode::Group(g) => {
                if let Some(found) = section_mut(&mut g.children, id, depth + 1) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// The children of group `parent` (`None` for the notebook), mutable.
fn children_mut<'a>(
    nodes: &'a mut Vec<SectionNode>,
    parent: Option<&str>,
    depth: usize,
) -> Option<&'a mut Vec<SectionNode>> {
    let Some(parent) = parent else {
        return Some(nodes);
    };
    if depth > MAX_NESTING + 8 {
        return None;
    }
    for node in nodes {
        if let SectionNode::Group(g) = node {
            if g.id == parent {
                return Some(&mut g.children);
            }
            if let Some(found) = children_mut(&mut g.children, Some(parent), depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

/// Take node `id` out of the tree, wherever it is.
fn take_node(nodes: &mut Vec<SectionNode>, id: &str, depth: usize) -> Option<SectionNode> {
    if depth > MAX_NESTING + 8 {
        return None;
    }
    if let Some(at) = nodes.iter().position(|n| node_id(n) == id) {
        return Some(nodes.remove(at));
    }
    for node in nodes.iter_mut() {
        if let SectionNode::Group(g) = node {
            if let Some(found) = take_node(&mut g.children, id, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

/// The id `map` gives, for an id equal to `old` or under it.
fn rebase(id: &str, old: &str, new: &str) -> Option<String> {
    if id == old {
        return Some(new.to_owned());
    }
    let rest = id.strip_prefix(old)?.strip_prefix('/')?;
    Some(format!("{new}/{rest}"))
}

/// Every id in `node` that is `old` or under it now starts with `new` (both full ids).
fn rebase_node(node: &mut SectionNode, old: &str, new: &str) {
    match node {
        SectionNode::Section(s) => {
            if let Some(id) = rebase(&s.id, old, new) {
                s.id = id;
            }
            for page in &mut s.pages {
                if let Some(id) = rebase(&page.id, old, new) {
                    page.id = id;
                }
            }
        }
        SectionNode::Group(g) => {
            if let Some(id) = rebase(&g.id, old, new) {
                g.id = id;
            }
            for child in &mut g.children {
                rebase_node(child, old, new);
            }
        }
    }
}

/// The same for the store's bookkeeping. `files` also moves the file and folder paths that
/// start with `from` (a group folder that moved or was renamed).
fn rebase_book(
    book: &mut OneNoteBook,
    notebook: &str,
    old_dir: &str,
    new_dir: &str,
    files: Option<(&str, &str)>,
) {
    let (old, new) = (
        format!("{notebook}/{old_dir}"),
        format!("{notebook}/{new_dir}"),
    );
    for sec in &mut book.sections {
        if let Some(id) = rebase(&sec.id, &old, &new) {
            sec.id = id;
        }
        if let Some(dir) = rebase(&sec.dir, old_dir, new_dir) {
            sec.dir = dir;
        }
        for page in &mut sec.pages {
            if let Some(id) = rebase(&page.id, &old, &new) {
                page.id = id;
            }
        }
        if let Some((from, to)) = files {
            if let Some(file) = rebase(&sec.file, from, to) {
                sec.file = file;
            }
        }
    }
    for group in &mut book.groups {
        if let Some(id) = rebase(&group.id, &old, &new) {
            group.id = id;
        }
        if let Some(dir) = rebase(&group.dir, old_dir, new_dir) {
            group.dir = dir;
        }
        if let Some((from, to)) = files {
            if let Some(folder) = rebase(&group.folder, from, to) {
                group.folder = folder;
            }
        }
    }
}

/// The entries of a table of contents for `children`, in order.
fn toc_entries(children: &[SectionNode], book: &OneNoteBook) -> Vec<TocEntry> {
    children
        .iter()
        .filter_map(|node| match node {
            SectionNode::Section(s) => {
                let one = book.section(&s.id)?;
                Some(TocEntry {
                    file_name: file_name_of(&one.file).to_owned(),
                    guid: one.guid.clone(),
                    color: Some(s.color),
                })
            }
            SectionNode::Group(g) => {
                let one = book.group(&g.id)?;
                Some(TocEntry {
                    file_name: file_name_of(&one.folder).to_owned(),
                    guid: None,
                    color: None,
                })
            }
        })
        .collect()
}

/// The children of group `parent` (`None` for the notebook).
fn children_of<'a>(nodes: &'a [SectionNode], parent: Option<&str>) -> Option<&'a [SectionNode]> {
    match parent {
        None => Some(nodes),
        Some(id) => match find_node(nodes, None, id, 0)?.node {
            SectionNode::Group(g) => Some(&g.children),
            SectionNode::Section(_) => None,
        },
    }
}

fn io(why: String) -> EditError {
    EditError(why)
}

impl Session {
    // ---- plumbing ---------------------------------------------------------------------

    fn onenote_ctx(&self, section_id: &str) -> Result<SecCtx, EditError> {
        let Some(owner) = self.onenote_owner(section_id).map(str::to_owned) else {
            return fail("No section with that id is open.");
        };
        let Some(book) = self.onenote.get(&owner) else {
            return fail("That notebook is not open.");
        };
        let Some(one) = book.section(section_id).cloned() else {
            return fail("No section with that id is open.");
        };
        let model = self
            .notebooks
            .iter()
            .find(|nb| nb.id == owner)
            .and_then(|nb| nb.section(section_id))
            .cloned();
        let Some(model) = model else {
            return fail("No section with that id is open.");
        };
        Ok(SecCtx {
            owner,
            root: book.root.clone(),
            model,
            one,
        })
    }

    /// Write the section of `ctx` with `pages` in this order (see [`write_section_plan`]).
    fn onenote_write(
        &self,
        ctx: &SecCtx,
        pages: &[PageRef],
        texts: &BTreeMap<String, String>,
        plan: &WritePlan,
    ) -> Result<Written, EditError> {
        let save: Vec<SavePage> = pages
            .iter()
            .map(|p| SavePage {
                id: p.id.clone(),
                title: p.title.clone(),
                level: p.level,
                text: texts
                    .get(&p.id)
                    .cloned()
                    .or_else(|| self.file_text(&p.id).and_then(Result::ok))
                    .unwrap_or_default(),
            })
            .collect();
        let plan = self.onenote_plan_with_links(&ctx.owner, plan);
        match write_section_plan(&ctx.root, &ctx.one, &save, &plan) {
            Ok(WriteOutcome::Written(done)) => Ok(done),
            Ok(WriteOutcome::NeedsConfirm(needs)) => {
                let what = needs
                    .values()
                    .flatten()
                    .next()
                    .cloned()
                    .unwrap_or_default();
                fail(format!(
                    "That change would rewrite a page and lose something OneNote format cannot keep ({what}). Save the page first and answer the question there."
                ))
            }
            Err(SaveError::Conflict) => fail(
                "This section was changed outside NoteCraft (for example in OneNote). Let NoteCraft reload it, then try again.",
            ),
            Err(SaveError::Failed(why)) => Err(io(why)),
        }
    }

    /// Show `pages` as the pages of the section of `ctx` after a successful write.
    fn onenote_set_pages(&mut self, ctx: &SecCtx, pages: Vec<PageRef>, done: &Written) {
        let one_pages: Vec<OnePage> = pages
            .iter()
            .enumerate()
            .map(|(i, p)| OnePage {
                id: p.id.clone(),
                guid: done.guids.get(i).cloned().flatten().or_else(|| {
                    ctx.one
                        .pages
                        .iter()
                        .find(|o| o.id == p.id)
                        .and_then(|o| o.guid.clone())
                }),
            })
            .collect();
        if let Some(book) = self.onenote.get_mut(&ctx.owner) {
            book.errors.remove(&ctx.one.id);
            if let Some(sec) = book.section_mut(&ctx.one.id) {
                sec.hash = done.hash;
                sec.ours = true;
                sec.pages = one_pages;
            }
        }
        if let Some(nb) = self.notebooks.iter_mut().find(|nb| nb.id == ctx.owner) {
            if let Some(sec) = section_mut(&mut nb.sections, &ctx.one.id, 0) {
                sec.pages = pages;
            }
        }
        self.bump_tree_generation(&ctx.owner);
        self.mark_changed();
    }

    /// Save the unsaved pages among `ids` so a copy made now has their edits. A page that
    /// cannot be saved is skipped: the change goes on with what the file has.
    fn onenote_save_first(&mut self, ids: &[String]) {
        for id in ids {
            if self.is_page_dirty(id) {
                let _ = self.save_page(id);
            }
        }
    }

    /// Bring the page list of `section` up to date with its file when another session, the
    /// command line, or another program (OneNote) wrote the file since this session last read
    /// or wrote it (docs/onenote-write.md section 23.4). The tree this session holds is behind
    /// the file then, and a change written from it would be refused (the section was "changed
    /// outside NoteCraft"), or, were it not, would drop what the other writer added.
    ///
    /// The file is the truth for which pages the section has, in what order, at what level,
    /// and with what title: every change made here was written at once, so the only thing
    /// held in memory that the file lacks is the text of a page being edited. A page the
    /// session knows (by its OneNote identity) keeps its id and its text; a page that is only
    /// in the file is added; a page that is only here is left out (it was deleted elsewhere).
    /// When a page being edited was changed in the file too, nothing is merged and the write is
    /// refused as before, so neither change is lost silently.
    fn onenote_sync_page(&mut self, page: &str) -> Result<(), EditError> {
        let section = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page).map(|s| s.id.clone()));
        match section {
            Some(section) => self.onenote_sync_section(&section),
            None => Ok(()),
        }
    }

    fn onenote_sync_section(&mut self, section: &str) -> Result<(), EditError> {
        let ctx = self.onenote_ctx(section)?;
        let Ok(bytes) = std::fs::read(ctx.root.join(&ctx.one.file)) else {
            return Ok(());
        };
        if crate::onenote_store::hash_bytes(&bytes) == ctx.one.hash {
            return Ok(());
        }
        let Ok(loaded) = load_section_file(&ctx.root, &ctx.owner, &ctx.one.file, &ctx.one.dir)
        else {
            return Ok(());
        };
        let (SectionNode::Section(disk), Some(disk_one)) = (&loaded.node, loaded.sections.first())
        else {
            return Ok(());
        };
        let by_guid = |guid: &str| {
            ctx.one
                .pages
                .iter()
                .find(|p| p.guid.as_deref() == Some(guid))
        };
        // A page being edited that the file changed as well: leave it to the conflict bar.
        for (dp, dop) in disk.pages.iter().zip(&disk_one.pages) {
            let Some(known) = dop.guid.as_deref().and_then(by_guid) else {
                continue;
            };
            if !self.is_page_dirty(&known.id) {
                continue;
            }
            let base = self
                .onenote
                .get(&ctx.owner)
                .and_then(|b| b.texts.get(&known.id))
                .cloned();
            if base.is_some() && base.as_ref() != loaded.texts.get(&dp.id) {
                return Ok(());
            }
        }
        let mut taken: Vec<String> = Vec::new();
        for (_, dop) in disk.pages.iter().zip(&disk_one.pages) {
            if let Some(known) = dop.guid.as_deref().and_then(by_guid) {
                taken.push(base(&known.id).to_owned());
            }
        }
        let mut pages: Vec<PageRef> = Vec::new();
        let mut one_pages: Vec<OnePage> = Vec::new();
        let mut added: Vec<(String, String)> = Vec::new();
        for (dp, dop) in disk.pages.iter().zip(&disk_one.pages) {
            let known = dop.guid.as_deref().and_then(by_guid);
            match known {
                Some(known) => {
                    let mine = ctx.model.page(&known.id);
                    let title = if self.is_page_dirty(&known.id) {
                        mine.map_or_else(|| dp.title.clone(), |p| p.title.clone())
                    } else {
                        dp.title.clone()
                    };
                    let mut page = PageRef::new(known.id.clone(), title, dp.level);
                    page.collapsed = mine.is_some_and(|p| p.collapsed);
                    pages.push(page);
                    one_pages.push(known.clone());
                }
                None => {
                    let wanted = base(&dp.id).to_owned();
                    let (stem, ext) = wanted
                        .rsplit_once('.')
                        .map_or((wanted.as_str(), "md"), |(s, e)| (s, e));
                    let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
                    let file = unique_file_name(stem, ext, &refs);
                    taken.push(file.clone());
                    let id = format!("{}/{file}", ctx.model.id);
                    pages.push(PageRef::new(id.clone(), dp.title.clone(), dp.level));
                    one_pages.push(OnePage {
                        id: id.clone(),
                        guid: dop.guid.clone(),
                    });
                    if let Some(text) = loaded.texts.get(&dp.id) {
                        added.push((id, text.clone()));
                    }
                }
            }
        }
        let gone: Vec<String> = ctx
            .model
            .pages
            .iter()
            .filter(|p| !pages.iter().any(|q| q.id == p.id))
            .map(|p| p.id.clone())
            .collect();
        if let Some(book) = self.onenote.get_mut(&ctx.owner) {
            book.errors.remove(&ctx.one.id);
            if let Some(sec) = book.section_mut(&ctx.one.id) {
                sec.hash = disk_one.hash;
                sec.ours = false;
                sec.pages = one_pages;
            }
        }
        if let Some(nb) = self.notebooks.iter_mut().find(|nb| nb.id == ctx.owner) {
            if let Some(sec) = section_mut(&mut nb.sections, &ctx.one.id, 0) {
                sec.pages = pages;
            }
        }
        for (id, text) in added {
            self.load_onenote_page(&id, text);
        }
        let shown_gone = self
            .selection
            .page
            .as_deref()
            .is_some_and(|p| gone.iter().any(|g| g == p));
        for id in &gone {
            self.saving.forget_notebook(id, &BTreeSet::new());
        }
        if shown_gone {
            self.selection.page = None;
            self.reselect_current();
        }
        self.recycle.stale = true;
        self.bump_tree_generation(&ctx.owner);
        self.mark_changed();
        Ok(())
    }

    // ---- pages ------------------------------------------------------------------------

    /// `create_page_full` in a notebook stored in OneNote format.
    pub(super) fn onenote_create_page(
        &mut self,
        section: &str,
        title: Option<&str>,
        body: &dyn Fn(&str) -> String,
        files: &[(String, PathBuf)],
    ) -> Result<String, EditError> {
        self.onenote_sync_section(section)?;
        let ctx = self.onenote_ctx(section)?;
        let title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(NEW_PAGE_TITLE)
            .to_owned();
        let wanted = page_file_name(&title, "notecraft");
        let stem = wanted.strip_suffix(".notecraft").unwrap_or(&wanted);
        let taken: Vec<String> = ctx
            .model
            .pages
            .iter()
            .map(|p| base(&p.id).to_owned())
            .collect();
        let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
        let file = unique_file_name(stem, "notecraft", &taken);
        let id = format!("{}/{file}", ctx.model.id);
        let body_text = body(&join(&ctx.one.dir, &file));
        let mut style = super::super::page_style::style_from_text(&body_text);
        if style.rule_lines == notecraft_canvas::RuleLines::None {
            style.rule_lines = self.default_rule_lines();
        }
        let text = super::super::page_style::text_with_style(&body_text, &style);
        // The page records when it was made (local time with its offset), so the header
        // under the title shows it before the first read back.
        let when = self
            .clock
            .now()
            .map(|stamp| stamp.rfc3339(self.clock.offset_minutes()));
        let text = super::super::page_ids::text_with_stamps(&text, when.as_deref(), None, false);
        let media = self.onenote_media_dir(&ctx);
        for (name, source) in files {
            let to = media.join("attachments").join(name);
            if !to.exists() {
                if let Some(parent) = to.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(err) = std::fs::copy(source, &to) {
                    tracing::warn!(name, "cannot copy a template file: {err}");
                }
            }
        }
        let mut pages = ctx.model.pages.clone();
        pages.push(PageRef::new(id.clone(), title, 0));
        let plan = WritePlan {
            confirmed: std::iter::once(id.clone()).collect(),
            ..WritePlan::default()
        };
        let texts: BTreeMap<String, String> = std::iter::once((id.clone(), text.clone())).collect();
        let done = self.onenote_write(&ctx, &pages, &texts, &plan)?;
        self.onenote_set_pages(&ctx, pages, &done);
        self.load_onenote_page(&id, text);
        if style != crate::view::PageStyle::default() {
            self.set_style_of(&id, style);
        }
        self.select_page_id(&id);
        Ok(id)
    }

    fn onenote_media_dir(&self, ctx: &SecCtx) -> PathBuf {
        self.onenote
            .get(&ctx.owner)
            .map(|b| b.media_root())
            .unwrap_or_default()
            .join(&ctx.one.dir)
    }

    /// Rename a page: the title changes in the tree and the page is saved, so the section file
    /// has the new title like any other edit (and the same question comes up when the page
    /// would lose something).
    pub(super) fn onenote_rename_page(
        &mut self,
        page: &str,
        title: &str,
    ) -> Result<String, EditError> {
        let title = title.trim();
        if title.is_empty() || title.chars().any(char::is_control) {
            return fail("A page needs a title.");
        }
        self.onenote_sync_page(page)?;
        let Some(section) = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page).map(|s| s.id.clone()))
        else {
            return fail("No page with that id is open.");
        };
        let ctx = self.onenote_ctx(&section)?;
        let Some(current) = ctx.model.page(page).map(|p| p.title.clone()) else {
            return fail("No page with that id is open.");
        };
        if current == title {
            return Ok(page.to_owned());
        }
        self.onenote_set_title(&ctx.owner, &section, page, title);
        self.saving.dirty.insert(page.to_owned());
        match self.save_page(page) {
            crate::session::SaveOutcome::Failed(why) => {
                self.onenote_set_title(&ctx.owner, &section, page, &current);
                self.saving.dirty.remove(page);
                Err(io(why))
            }
            _ => Ok(page.to_owned()),
        }
    }

    fn onenote_set_title(&mut self, owner: &str, section: &str, page: &str, title: &str) {
        if let Some(nb) = self.notebooks.iter_mut().find(|nb| nb.id == owner) {
            if let Some(sec) = section_mut(&mut nb.sections, section, 0) {
                if let Some(p) = sec.pages.iter_mut().find(|p| p.id == page) {
                    p.title = title.to_owned();
                }
            }
        }
        self.frontmatter_titles.remove(page);
        self.bump_tree_generation(owner);
        self.mark_changed();
    }

    /// Delete a page (and its subpages when they are folded away): each goes to the Recycle
    /// Bin as a one page section file, then the section file is written without them.
    pub(super) fn onenote_delete_page(&mut self, page: &str) -> Result<(), EditError> {
        self.onenote_sync_page(page)?;
        let Some(section) = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page).cloned())
        else {
            return fail("No page with that id is open.");
        };
        let Some(index) = section.pages.iter().position(|p| p.id == page) else {
            return fail("No page with that id is open.");
        };
        let count = if section.pages.get(index).is_some_and(|p| p.collapsed) {
            block_len(&to_listing(&section.pages), index)
        } else {
            1
        };
        let end = index + count;
        let doomed_ids: Vec<String> = section
            .pages
            .get(index..end)
            .unwrap_or_default()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        self.onenote_save_first(&doomed_ids);
        let ctx = self.onenote_ctx(&section.id)?;
        let now = self.unix_now();
        for (offset, gone) in ctx
            .model
            .pages
            .get(index..end)
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let guid = ctx
                .one
                .pages
                .iter()
                .find(|p| p.id == gone.id)
                .and_then(|p| p.guid.clone());
            let Some(guid) = guid else {
                return fail("This page has no OneNote identity yet, so it cannot be kept in the Recycle Bin. Save it first.");
            };
            let original = format!("{}/{}.md", ctx.one.dir, trash_title(&gone.title));
            trash_page(
                &ctx.root,
                &ctx.one,
                &DeletedPage {
                    guid: &guid,
                    title: &gone.title,
                    original: &original,
                    index: index + offset,
                    level: gone.level,
                },
                now,
            )
            .map_err(io)?;
        }
        let neighbor = ctx
            .model
            .pages
            .get(end)
            .or_else(|| index.checked_sub(1).and_then(|i| ctx.model.pages.get(i)))
            .map(|p| p.id.clone());
        let mut list = to_listing(&ctx.model.pages);
        list.drain(index..end);
        clamp_levels(&mut list);
        let pages = from_listing(&list, &ctx.model.pages);
        let plan = WritePlan {
            relevel: releveled(&ctx.model.pages, &pages),
            ..WritePlan::default()
        };
        let done = self.onenote_write(&ctx, &pages, &BTreeMap::new(), &plan)?;
        self.onenote_set_pages(&ctx, pages, &done);
        let was_shown = self
            .selection
            .page
            .as_deref()
            .is_some_and(|shown| doomed_ids.iter().any(|d| d == shown));
        for id in &doomed_ids {
            self.saving.forget_notebook(id, &BTreeSet::new());
        }
        self.recycle.stale = true;
        if was_shown {
            self.selection.page = neighbor;
        }
        Ok(())
    }

    /// Move a page (with its subpages) to `index` of `section`.
    pub(super) fn onenote_move_page(
        &mut self,
        page: &str,
        section: &str,
        index: usize,
    ) -> Result<String, EditError> {
        self.onenote_sync_page(page)?;
        self.onenote_sync_section(section)?;
        let Some(from) = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page).map(|s| s.id.clone()))
        else {
            return fail("No page with that id is open.");
        };
        let ctx = self.onenote_ctx(&from)?;
        if self.onenote_owner(section) != Some(ctx.owner.as_str()) {
            return fail("A page cannot move to another notebook.");
        }
        let Some(from_index) = ctx.model.pages.iter().position(|p| p.id == page) else {
            return fail("No page with that id is open.");
        };
        let mut list = to_listing(&ctx.model.pages);
        let count = block_len(&list, from_index);
        let block: Vec<PageListing> = list.drain(from_index..from_index + count).collect();
        if from == section {
            insert_block(&mut list, index, block);
            let pages = from_listing(&list, &ctx.model.pages);
            let plan = WritePlan {
                relevel: releveled(&ctx.model.pages, &pages),
                ..WritePlan::default()
            };
            let done = self.onenote_write(&ctx, &pages, &BTreeMap::new(), &plan)?;
            self.onenote_set_pages(&ctx, pages, &done);
            return Ok(page.to_owned());
        }
        let target = self.onenote_ctx(section)?;
        let moved: Vec<PageRef> = ctx
            .model
            .pages
            .get(from_index..from_index + count)
            .unwrap_or_default()
            .to_vec();
        let moved_ids: Vec<String> = moved.iter().map(|p| p.id.clone()).collect();
        self.onenote_save_first(&moved_ids);
        // The files may have been written by the saves: look again.
        let ctx = self.onenote_ctx(&from)?;
        let target = self.onenote_ctx(&target.model.id)?;
        // Page ids in the target: file names that are free there.
        let mut taken: Vec<String> = target
            .model
            .pages
            .iter()
            .map(|p| base(&p.id).to_owned())
            .collect();
        let mut renamed: Vec<(String, String)> = Vec::new();
        let mut incoming = BTreeMap::new();
        let mut block_pages: Vec<PageRef> = Vec::new();
        for old in &moved {
            let file = base(&old.id);
            let (stem, ext) = file.rsplit_once('.').unwrap_or((file, "notecraft"));
            let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
            let new_file = unique_file_name(stem, ext, &refs);
            taken.push(new_file.clone());
            let new_id = format!("{}/{new_file}", target.model.id);
            let guid = ctx
                .one
                .pages
                .iter()
                .find(|p| p.id == old.id)
                .and_then(|p| p.guid.clone());
            let Some(guid) = guid else {
                return fail("This page has no OneNote identity yet. Save it first.");
            };
            incoming.insert(
                new_id.clone(),
                take_page(&ctx.root, &ctx.one, &guid).map_err(io)?,
            );
            let mut moved_page = old.clone();
            moved_page.id = new_id.clone();
            block_pages.push(moved_page);
            renamed.push((old.id.clone(), new_id));
        }
        let mut to_list = to_listing(&target.model.pages);
        insert_block(&mut to_list, index, to_listing(&block_pages));
        let mut all = target.model.pages.clone();
        all.extend(block_pages);
        let to_pages = from_listing(&to_list, &all);
        let plan = WritePlan {
            incoming,
            ..WritePlan::default()
        };
        // The target first: a crash between the two writes duplicates the page, never loses it.
        let done_to = self.onenote_write(&target, &to_pages, &BTreeMap::new(), &plan)?;
        let mut from_list = to_listing(&ctx.model.pages);
        from_list.drain(from_index..from_index + count);
        clamp_levels(&mut from_list);
        let from_pages = from_listing(&from_list, &ctx.model.pages);
        let from_plan = WritePlan {
            relevel: releveled(&ctx.model.pages, &from_pages),
            ..WritePlan::default()
        };
        // A failure here leaves the page in both files; the next open shows both.
        let done_from = self.onenote_write(&ctx, &from_pages, &BTreeMap::new(), &from_plan)?;
        // Pictures the pages show are copied to the media folder of the target section.
        let from_media = self.onenote_media_dir(&ctx);
        let to_media = self.onenote_media_dir(&target);
        for old in &moved {
            let text = self.page_text(&old.id).unwrap_or_default().to_owned();
            for name in attachment_links(&text) {
                let source = from_media.join("attachments").join(&name);
                let copy = to_media.join("attachments").join(&name);
                if source.is_file() && !copy.exists() {
                    if let Some(parent) = copy.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::copy(&source, &copy);
                }
            }
        }
        let shown = self.selection.page.clone();
        for (old, new) in &renamed {
            let (old_rel, new_rel) = (
                old.strip_prefix(&format!("{}/", ctx.owner)).unwrap_or(old),
                new.strip_prefix(&format!("{}/", ctx.owner)).unwrap_or(new),
            );
            self.rekey_ids(&ctx.owner, old_rel, new_rel);
        }
        self.onenote_set_pages(&ctx, from_pages, &done_from);
        self.onenote_set_pages(&target, to_pages, &done_to);
        if let Some((_, new)) = renamed.iter().find(|(old, _)| Some(old) == shown.as_ref()) {
            self.select_page_id(new);
        }
        Ok(renamed
            .first()
            .map(|(_, new)| new.clone())
            .unwrap_or_default())
    }

    /// Indent or outdent a page: its place in the page list changes, the page is copied.
    pub(super) fn onenote_set_page_level(
        &mut self,
        page: &str,
        level: u8,
    ) -> Result<u8, EditError> {
        self.onenote_sync_page(page)?;
        let Some(section) = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page).map(|s| s.id.clone()))
        else {
            return fail("No page with that id is open.");
        };
        let ctx = self.onenote_ctx(&section)?;
        let Some(index) = ctx.model.pages.iter().position(|p| p.id == page) else {
            return fail("No page with that id is open.");
        };
        let before = index.checked_sub(1).and_then(|i| ctx.model.pages.get(i));
        let ceiling = before.map_or(0, |p| p.level + 1);
        let level = level
            .min(notecraft_model::page::MAX_PAGE_LEVEL)
            .min(ceiling);
        if ctx.model.pages.get(index).map(|p| p.level) == Some(level) {
            return Ok(level);
        }
        let mut list = to_listing(&ctx.model.pages);
        if let Some(entry) = list.get_mut(index) {
            entry.level = level;
        }
        let mut limit = level + 1;
        for entry in list.iter_mut().skip(index + 1) {
            entry.level = entry.level.min(limit);
            limit = entry.level + 1;
        }
        let pages = from_listing(&list, &ctx.model.pages);
        let plan = WritePlan {
            relevel: releveled(&ctx.model.pages, &pages),
            ..WritePlan::default()
        };
        let done = self.onenote_write(&ctx, &pages, &BTreeMap::new(), &plan)?;
        self.onenote_set_pages(&ctx, pages, &done);
        Ok(level)
    }

    /// Fold subpages away or show them. The state is kept for the session only: OneNote's
    /// files have no property for it that NoteCraft has observed.
    pub(super) fn onenote_set_collapsed(
        &mut self,
        page: &str,
        collapsed: bool,
    ) -> Result<(), EditError> {
        let Some(section) = self
            .notebooks
            .iter()
            .find_map(|nb| nb.section_of_page(page).map(|s| s.id.clone()))
        else {
            return fail("No page with that id is open.");
        };
        let ctx = self.onenote_ctx(&section)?;
        let Some(index) = ctx.model.pages.iter().position(|p| p.id == page) else {
            return fail("No page with that id is open.");
        };
        let list = to_listing(&ctx.model.pages);
        let count = block_len(&list, index);
        if collapsed && count < 2 {
            return fail("The page has no subpages.");
        }
        if let Some(nb) = self.notebooks.iter_mut().find(|nb| nb.id == ctx.owner) {
            if let Some(sec) = section_mut(&mut nb.sections, &section, 0) {
                if let Some(p) = sec.pages.get_mut(index) {
                    p.collapsed = collapsed;
                }
            }
        }
        let hides_shown = collapsed
            && ctx
                .model
                .pages
                .get(index + 1..index + count)
                .unwrap_or_default()
                .iter()
                .any(|p| Some(p.id.as_str()) == self.selection.page.as_deref());
        self.bump_tree_generation(&ctx.owner);
        self.mark_changed();
        if hides_shown {
            self.select_page_id(page);
        }
        Ok(())
    }

    // ---- sections and groups ------------------------------------------------------------

    fn onenote_book_of(
        &self,
        notebook: &str,
    ) -> Result<(PathBuf, OneNoteBook, Vec<SectionNode>), EditError> {
        let Some(book) = self.onenote.get(notebook) else {
            return fail("That notebook is not open.");
        };
        let Some(nb) = self.notebooks.iter().find(|nb| nb.id == notebook) else {
            return fail("That notebook is not open.");
        };
        Ok((book.root.clone(), book.clone(), nb.sections.clone()))
    }

    /// Install the tree and bookkeeping a structure change made.
    fn onenote_install(&mut self, notebook: &str, nodes: Vec<SectionNode>, book: OneNoteBook) {
        if let Some(nb) = self.notebooks.iter_mut().find(|nb| nb.id == notebook) {
            nb.sections = nodes;
        }
        // Keep the notebook's other state (confirmations, pending questions).
        if let Some(slot) = self.onenote.get_mut(notebook) {
            slot.sections = book.sections;
            slot.groups = book.groups;
        }
        self.bump_tree_generation(notebook);
        self.mark_changed();
    }

    /// Write the table of contents of group `parent` (`None` for the notebook folder).
    fn onenote_write_toc(
        root: &Path,
        nodes: &[SectionNode],
        book: &OneNoteBook,
        parent: Option<&str>,
        dropped: &[String],
    ) -> Result<(), EditError> {
        let Some(children) = children_of(nodes, parent) else {
            return fail("No section group with that id is open.");
        };
        let folder = match parent {
            None => String::new(),
            Some(id) => match book.group(id) {
                Some(g) => g.folder.clone(),
                None => return fail("No section group with that id is open."),
            },
        };
        write_folder_toc(root, &folder, &toc_entries(children, book), dropped).map_err(io)
    }

    /// The folder on disk of group `parent` (`None` for the notebook folder).
    fn onenote_folder_of(book: &OneNoteBook, parent: Option<&str>) -> Result<String, EditError> {
        match parent {
            None => Ok(String::new()),
            Some(id) => match book.group(id) {
                Some(g) => Ok(g.folder.clone()),
                None => fail("No section group with that id is open."),
            },
        }
    }

    /// Add a section or section group (`group`) to group `parent` or the notebook.
    pub(super) fn onenote_create_node(
        &mut self,
        notebook: &str,
        parent: Option<&str>,
        name: Option<&str>,
        group: bool,
    ) -> Result<String, EditError> {
        let (root, mut book, mut nodes) = self.onenote_book_of(notebook)?;
        let folder = Self::onenote_folder_of(&book, parent)?;
        let (children, parent_dir) = match parent {
            None => (nodes.clone(), String::new()),
            Some(id) => match find_node(&nodes, None, id, 0).map(|f| f.node) {
                Some(SectionNode::Group(g)) => (
                    g.children.clone(),
                    book.group(id).map(|g| g.dir.clone()).unwrap_or_default(),
                ),
                Some(SectionNode::Section(_)) => {
                    return fail("A section cannot hold sections.");
                }
                None => return fail("No section group with that id is open."),
            },
        };
        let depth = if folder.is_empty() {
            0
        } else {
            folder.split('/').count()
        };
        if depth + 1 > MAX_NESTING {
            return fail("Section groups can be nested 8 levels deep.");
        }
        let default_name = if group {
            "New Section Group"
        } else {
            "New Section"
        };
        let wanted = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(default_name);
        let color = DEFAULT_SECTION_COLORS
            .get(children.len() % DEFAULT_SECTION_COLORS.len())
            .copied()
            .unwrap_or(0x9FD3E8);
        let sibling_names = names_of(&children);
        let node_id;
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        let created_file: String;
        if group {
            let new_folder = free_folder(
                &if folder.is_empty() {
                    root.clone()
                } else {
                    root.join(&folder)
                },
                wanted,
            );
            let rel = join(&folder, &new_folder);
            write_empty_group(&root, &rel).map_err(io)?;
            created_file = rel.clone();
            let dir_name = unique_dir_name(&new_folder, &sibling_names);
            let dir = join(&parent_dir, &dir_name);
            node_id = format!("{notebook}/{dir}");
            book.groups.push(crate::onenote_store::OneGroup {
                id: node_id.clone(),
                dir,
                folder: rel,
            });
            let new_node = SectionNode::Group(SectionGroup {
                id: node_id.clone(),
                name: new_folder,
                children: Vec::new(),
            });
            let Some(list) = children_mut(&mut nodes, parent, 0) else {
                return fail("No section group with that id is open.");
            };
            list.push(new_node);
        } else {
            let made =
                create_section_file(&root, &folder, wanted, color, NEW_PAGE_TITLE).map_err(io)?;
            created_file = made.file.clone();
            let dir_name = unique_dir_name(&made.stem, &sibling_names);
            let dir = join(&parent_dir, &dir_name);
            node_id = format!("{notebook}/{dir}");
            let loaded = match load_section_file(&root, notebook, &made.file, &dir) {
                Ok(loaded) => loaded,
                Err(err) => {
                    let _ = std::fs::remove_file(root.join(&made.file));
                    return fail(err.to_string());
                }
            };
            let LoadedNode {
                node,
                sections,
                texts: loaded_texts,
                ..
            } = loaded;
            book.sections.extend(sections);
            texts = loaded_texts;
            let Some(list) = children_mut(&mut nodes, parent, 0) else {
                return fail("No section group with that id is open.");
            };
            // The reader lists a folder's sections before its groups, so a new section goes
            // before the first group: memory, the table of contents, and a reopen agree.
            let at = list
                .iter()
                .position(|n| matches!(n, SectionNode::Group(_)))
                .unwrap_or(list.len());
            list.insert(at, node);
        }
        if let Err(err) = Self::onenote_write_toc(&root, &nodes, &book, parent, &[]) {
            if !group {
                let _ = std::fs::remove_file(root.join(&created_file));
            }
            return Err(err);
        }
        self.onenote_install(notebook, nodes, book);
        for (id, text) in texts {
            self.load_onenote_page(&id, text);
        }
        if !group {
            self.select_section_id(&node_id);
        }
        Ok(node_id)
    }

    /// Rename a section (its file is renamed) or a section group (its folder is renamed).
    pub(super) fn onenote_rename_node(
        &mut self,
        id: &str,
        name: &str,
    ) -> Result<String, EditError> {
        let Some(notebook) = self.onenote_owner(id).map(str::to_owned) else {
            return fail("No section with that id is open.");
        };
        let (root, mut book, mut nodes) = self.onenote_book_of(&notebook)?;
        let Some(found) = find_node(&nodes, None, id, 0) else {
            return fail("No section with that id is open.");
        };
        let is_group = matches!(found.node, SectionNode::Group(_));
        let parent = found.parent.map(|g| g.id.clone());
        let parent_dir = parent
            .as_deref()
            .and_then(|p| book.group(p))
            .map(|g| g.dir.clone())
            .unwrap_or_default();
        let folder = Self::onenote_folder_of(&book, parent.as_deref())?;
        let dir_on_disk = if folder.is_empty() {
            root.clone()
        } else {
            root.join(&folder)
        };
        let siblings = names_of(found.siblings);
        let old_base = base(id).to_owned();
        let others: Vec<String> = siblings
            .iter()
            .filter(|n| **n != old_base)
            .cloned()
            .collect();
        let new_dir_name =
            unique_dir_name(&notecraft_storage::paths::sanitize_file_name(name), &others);
        if is_group {
            let Some(one) = book.group(id).cloned() else {
                return fail("No section group with that id is open.");
            };
            let old_name = file_name_of(&one.folder).to_owned();
            let new_folder_name = {
                let taken: Vec<String> = crate::onenote_ops::names_in(&dir_on_disk)
                    .into_iter()
                    .filter(|n| *n != old_name)
                    .collect();
                unique_dir_name(&notecraft_storage::paths::sanitize_file_name(name), &taken)
            };
            if new_folder_name == old_name && new_dir_name == old_base {
                return Ok(id.to_owned());
            }
            let new_folder = join(&folder, &new_folder_name);
            if new_folder != one.folder {
                std::fs::rename(root.join(&one.folder), root.join(&new_folder))
                    .map_err(|e| io(format!("{} cannot be renamed: {e}", one.folder)))?;
            }
            let old_dir = one.dir.clone();
            let new_dir = join(&parent_dir, &new_dir_name);
            let (old_full, new_full) = (
                format!("{notebook}/{old_dir}"),
                format!("{notebook}/{new_dir}"),
            );
            rebase_book(
                &mut book,
                &notebook,
                &old_dir,
                &new_dir,
                Some((&one.folder, &new_folder)),
            );
            if let Some(node) = take_node(&mut nodes, id, 0) {
                let mut node = node;
                rebase_node(&mut node, &old_full, &new_full);
                if let SectionNode::Group(g) = &mut node {
                    g.name = new_folder_name.clone();
                }
                let at = found_index(&siblings, &old_base);
                if let Some(list) = children_mut(&mut nodes, parent.as_deref(), 0) {
                    list.insert(at.min(list.len()), node);
                }
            }
            if let Err(err) =
                Self::onenote_write_toc(&root, &nodes, &book, parent.as_deref(), &[old_name])
            {
                // Put the folder back.
                let _ = std::fs::rename(root.join(&new_folder), root.join(&one.folder));
                return Err(err);
            }
            self.onenote_install(&notebook, nodes, book);
            self.rekey_ids(&notebook, &old_dir, &new_dir);
            self.onenote_rename_media(&notebook, &old_dir, &new_dir);
            return Ok(new_full);
        }
        let Some(one) = book.section(id).cloned() else {
            return fail("No section with that id is open.");
        };
        let old_file_name = file_name_of(&one.file).to_owned();
        let (new_file_name, new_stem) = free_section_file(&dir_on_disk, name, Some(&old_file_name));
        let renamed_file = new_file_name != old_file_name;
        if !renamed_file && new_dir_name == old_base {
            return Ok(id.to_owned());
        }
        // A file that names its section keeps that name in step.
        let mut new_hash = one.hash;
        let mut ours = one.ours;
        if renamed_file {
            let changed = rewrite_section(&root, &one, |s| {
                if s.display_name.is_some() {
                    s.display_name = Some(new_stem.clone());
                    true
                } else {
                    false
                }
            })
            .map_err(io)?;
            if let Some(hash) = changed {
                new_hash = hash;
                ours = true;
            }
        }
        let new_file = if renamed_file {
            move_section_files(&root, &one.file, &folder, &new_file_name).map_err(io)?
        } else {
            one.file.clone()
        };
        let old_dir = one.dir.clone();
        let new_dir = join(&parent_dir, &new_dir_name);
        let (old_full, new_full) = (id.to_owned(), format!("{notebook}/{new_dir}"));
        rebase_book(&mut book, &notebook, &old_dir, &new_dir, None);
        if let Some(sec) = book.section_mut(&new_full) {
            sec.file.clone_from(&new_file);
            sec.name.clone_from(&new_stem);
            sec.hash = new_hash;
            sec.ours = ours;
        }
        if let Some(node) = nodes_find_node_mut(&mut nodes, id) {
            if let SectionNode::Section(s) = node {
                s.name.clone_from(&new_stem);
            }
            rebase_node(node, &old_full, &new_full);
        }
        if let Err(err) = Self::onenote_write_toc(
            &root,
            &nodes,
            &book,
            parent.as_deref(),
            std::slice::from_ref(&old_file_name),
        ) {
            if renamed_file {
                let _ = move_section_files(&root, &new_file, &folder, &old_file_name);
            }
            return Err(err);
        }
        self.onenote_install(&notebook, nodes, book);
        self.rekey_ids(&notebook, &old_dir, &new_dir);
        self.onenote_rename_media(&notebook, &old_dir, &new_dir);
        Ok(new_full)
    }

    fn onenote_rename_media(&self, notebook: &str, old_dir: &str, new_dir: &str) {
        if old_dir == new_dir {
            return;
        }
        let Some(book) = self.onenote.get(notebook) else {
            return;
        };
        let media = book.media_root();
        let from = media.join(old_dir);
        if from.is_dir() {
            let to = media.join(new_dir);
            if let Some(parent) = to.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(err) = std::fs::rename(&from, &to) {
                tracing::warn!("cannot rename the media folder {old_dir}: {err}");
            }
        }
    }

    /// Set the tab color of a section (or the color of a group's entry). `file` says what the
    /// section file itself gets: [`FileColor::Leave`] keeps it byte for byte (only the table of
    /// contents changes), `Set(c)` writes `c` into it (`Set(None)` takes the color out), and
    /// `Bytes` puts exactly those bytes there. Undo uses the last two to give a file back
    /// exactly. Returns the color the file held before (`None` when it was not read).
    pub(super) fn onenote_set_color_in(
        &mut self,
        id: &str,
        color: u32,
        file: FileColor,
    ) -> Result<Option<Option<u32>>, EditError> {
        let Some(notebook) = self.onenote_owner(id).map(str::to_owned) else {
            return fail("No section with that id is open.");
        };
        let (root, mut book, mut nodes) = self.onenote_book_of(&notebook)?;
        let color = color & 0x00FF_FFFF;
        let (is_group, parent, current) = {
            let Some(found) = find_node(&nodes, None, id, 0) else {
                return fail("No section with that id is open.");
            };
            (
                matches!(found.node, SectionNode::Group(_)),
                found.parent.map(|g| g.id.clone()),
                match found.node {
                    SectionNode::Section(s) => s.color,
                    SectionNode::Group(_) => u32::MAX,
                },
            )
        };
        if !is_group {
            if current == color && file == FileColor::Leave {
                return Ok(None);
            }
            let Some(one) = book.section(id).cloned() else {
                return fail("No section with that id is open.");
            };
            let mut before: Option<Option<u32>> = None;
            let changed = match file {
                FileColor::Set(wanted) => rewrite_section(&root, &one, |s| {
                    before =
                        Some(s.color.map(|c| {
                            (u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2)
                        }));
                    s.color = wanted.map(crate::onenote_ops::tree_color);
                    true
                })
                .map_err(io)?,
                FileColor::Bytes(bytes) => {
                    atomic(&root.join(&one.file), &bytes).map_err(io)?;
                    Some(crate::onenote_store::hash_bytes(&bytes))
                }
                FileColor::Leave => None,
            };
            if let (Some(hash), Some(sec)) = (changed, book.section_mut(id)) {
                sec.hash = hash;
                sec.ours = true;
            }
            if let Some(SectionNode::Section(s)) = nodes_find_node_mut(&mut nodes, id) {
                s.color = color;
            }
            Self::onenote_write_toc(&root, &nodes, &book, parent.as_deref(), &[])?;
            self.onenote_install(&notebook, nodes, book);
            return Ok(before);
        } else {
            let Some(one) = book.group(id).cloned() else {
                return fail("No section group with that id is open.");
            };
            let folder = Self::onenote_folder_of(&book, parent.as_deref())?;
            let Some(children) = children_of(&nodes, parent.as_deref()) else {
                return fail("No section group with that id is open.");
            };
            let mut entries = toc_entries(children, &book);
            let name = file_name_of(&one.folder).to_owned();
            if let Some(e) = entries.iter_mut().find(|e| e.file_name == name) {
                e.color = Some(color);
            }
            write_folder_toc(&root, &folder, &entries, &[]).map_err(io)?;
        }
        self.onenote_install(&notebook, nodes, book);
        Ok(None)
    }

    /// Delete a section or group: its files go to the Recycle Bin.
    pub(super) fn onenote_delete_node(&mut self, id: &str) -> Result<(), EditError> {
        let Some(notebook) = self.onenote_owner(id).map(str::to_owned) else {
            return fail("No section with that id is open.");
        };
        // Unsaved pages go into the file first, so the copy in the bin has them.
        let inside: Vec<String> = self
            .onenote
            .get(&notebook)
            .map(|b| {
                b.sections
                    .iter()
                    .filter(|s| s.id == id || s.id.starts_with(&format!("{id}/")))
                    .flat_map(|s| s.pages.iter().map(|p| p.id.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.onenote_save_first(&inside);
        let (root, mut book, mut nodes) = self.onenote_book_of(&notebook)?;
        let Some(found) = find_node(&nodes, None, id, 0) else {
            return fail("No section with that id is open.");
        };
        let parent = found.parent.map(|g| g.id.clone());
        let index = found.index;
        let is_group = matches!(found.node, SectionNode::Group(_));
        let neighbor = self.neighbor_section(
            &self
                .notebooks
                .iter()
                .find(|nb| nb.id == notebook)
                .cloned()
                .ok_or_else(|| io("That notebook is not open.".to_owned()))?,
            id,
        );
        let now = self.unix_now();
        let dir = if is_group {
            book.group(id).map(|g| g.dir.clone())
        } else {
            book.section(id).map(|s| s.dir.clone())
        };
        let Some(dir) = dir else {
            return fail("No section with that id is open.");
        };
        let removed_file: String;
        if is_group {
            let Some(one) = book.group(id).cloned() else {
                return fail("No section group with that id is open.");
            };
            removed_file = file_name_of(&one.folder).to_owned();
            trash_group(&root, &one.folder, &dir, index, now).map_err(io)?;
        } else {
            let Some(one) = book.section(id).cloned() else {
                return fail("No section with that id is open.");
            };
            removed_file = file_name_of(&one.file).to_owned();
            trash_section(&root, &one.file, &dir, index, now).map_err(io)?;
        }
        take_node(&mut nodes, id, 0);
        let prefix = format!("{id}/");
        book.sections
            .retain(|s| s.id != id && !s.id.starts_with(&prefix));
        book.groups
            .retain(|g| g.id != id && !g.id.starts_with(&prefix));
        Self::onenote_write_toc(&root, &nodes, &book, parent.as_deref(), &[removed_file])?;
        self.onenote_install(&notebook, nodes, book);
        for page in &inside {
            self.saving.forget_notebook(page, &BTreeSet::new());
        }
        self.recycle.stale = true;
        let shown = self
            .selection
            .section
            .as_deref()
            .is_some_and(|s| s == id || s.strip_prefix(id).is_some_and(|r| r.starts_with('/')));
        if shown {
            self.selection.section = neighbor;
            self.selection.page = None;
            self.reselect_current();
        }
        Ok(())
    }

    /// Move a section or group into group `parent` (`None` for the notebook) at `index`.
    pub(super) fn onenote_move_node(
        &mut self,
        id: &str,
        parent: Option<&str>,
        index: usize,
    ) -> Result<String, EditError> {
        let Some(notebook) = self.onenote_owner(id).map(str::to_owned) else {
            return fail("No section with that id is open.");
        };
        let (root, mut book, mut nodes) = self.onenote_book_of(&notebook)?;
        let Some(found) = find_node(&nodes, None, id, 0) else {
            return fail("No section with that id is open.");
        };
        let from_parent = found.parent.map(|g| g.id.clone());
        let node_height = height(found.node, 0);
        let is_group = matches!(found.node, SectionNode::Group(_));
        if let Some(p) = parent {
            if p == id || p.strip_prefix(id).is_some_and(|r| r.starts_with('/')) {
                return fail("A section group cannot move into itself.");
            }
        }
        let to_folder = Self::onenote_folder_of(&book, parent)?;
        let from_folder = Self::onenote_folder_of(&book, from_parent.as_deref())?;
        let depth = if to_folder.is_empty() {
            0
        } else {
            to_folder.split('/').count()
        };
        if depth + node_height > MAX_NESTING {
            return fail("Section groups can be nested 8 levels deep.");
        }
        let Some(to_children) = children_of(&nodes, parent) else {
            return fail("No section group with that id is open.");
        };
        let to_names = names_of(to_children);
        let old_base = base(id).to_owned();
        let to_dir = parent
            .and_then(|p| book.group(p))
            .map(|g| g.dir.clone())
            .unwrap_or_default();
        if from_parent.as_deref() == parent {
            // Only the order changes.
            let Some(list) = children_mut(&mut nodes, parent, 0) else {
                return fail("No section group with that id is open.");
            };
            let Some(at) = list.iter().position(|n| node_id(n) == id) else {
                return fail("No section with that id is open.");
            };
            let node = list.remove(at);
            list.insert(index.min(list.len()), node);
            Self::onenote_write_toc(&root, &nodes, &book, parent, &[])?;
            self.onenote_install(&notebook, nodes, book);
            return Ok(id.to_owned());
        }
        let new_dir_name = unique_dir_name(&old_base, &to_names);
        let new_dir = join(&to_dir, &new_dir_name);
        let new_full = format!("{notebook}/{new_dir}");
        let Some(old_dir) = (if is_group {
            book.group(id).map(|g| g.dir.clone())
        } else {
            book.section(id).map(|s| s.dir.clone())
        }) else {
            return fail("No section with that id is open.");
        };
        let old_full = id.to_owned();
        let removed_name: String;
        let new_file_or_folder: String;
        if is_group {
            let Some(one) = book.group(id).cloned() else {
                return fail("No section group with that id is open.");
            };
            removed_name = file_name_of(&one.folder).to_owned();
            let target_dir = if to_folder.is_empty() {
                root.clone()
            } else {
                root.join(&to_folder)
            };
            let name = free_folder(&target_dir, &removed_name);
            new_file_or_folder = join(&to_folder, &name);
            std::fs::rename(root.join(&one.folder), root.join(&new_file_or_folder))
                .map_err(|e| io(format!("{} cannot be moved: {e}", one.folder)))?;
            rebase_book(
                &mut book,
                &notebook,
                &old_dir,
                &new_dir,
                Some((&one.folder, &new_file_or_folder)),
            );
        } else {
            let Some(one) = book.section(id).cloned() else {
                return fail("No section with that id is open.");
            };
            removed_name = file_name_of(&one.file).to_owned();
            let target_dir = if to_folder.is_empty() {
                root.clone()
            } else {
                root.join(&to_folder)
            };
            let (file_name, _) = free_section_file(
                &target_dir,
                removed_name.strip_suffix(".one").unwrap_or(&removed_name),
                None,
            );
            new_file_or_folder =
                move_section_files(&root, &one.file, &to_folder, &file_name).map_err(io)?;
            rebase_book(&mut book, &notebook, &old_dir, &new_dir, None);
            if let Some(sec) = book.section_mut(&new_full) {
                sec.file.clone_from(&new_file_or_folder);
            }
        }
        let Some(mut node) = take_node(&mut nodes, id, 0) else {
            return fail("No section with that id is open.");
        };
        rebase_node(&mut node, &old_full, &new_full);
        let Some(list) = children_mut(&mut nodes, parent, 0) else {
            return fail("No section group with that id is open.");
        };
        list.insert(index.min(list.len()), node);
        // The files first, then the target's table of contents, then the old one's.
        Self::onenote_write_toc(&root, &nodes, &book, parent, &[])?;
        Self::onenote_write_toc(
            &root,
            &nodes,
            &book,
            from_parent.as_deref(),
            &[removed_name],
        )?;
        let _ = from_folder;
        self.onenote_install(&notebook, nodes, book);
        self.rekey_ids(&notebook, &old_dir, &new_dir);
        self.onenote_rename_media(&notebook, &old_dir, &new_dir);
        Ok(new_full)
    }

    // ---- the notebook ---------------------------------------------------------------------

    /// Set the display name and color of a notebook stored in OneNote format. They live in
    /// NoteCraft's `notebook.toml`; the OneNote files hold neither.
    pub(super) fn onenote_notebook_settings(
        &mut self,
        notebook: &str,
        name: Option<&str>,
        color: Option<u32>,
    ) -> Result<(), EditError> {
        let Some(book) = self.onenote.get(notebook) else {
            return fail("That notebook is not open.");
        };
        let path = notecraft_storage::meta::notebook_toml_path(&book.root);
        let (mut config, _) = notecraft_storage::notebook_toml::read_notebook_config(&path);
        if let Some(name) = name {
            config.name = Some(name.to_owned());
        }
        if let Some(color) = color {
            config.color = Some(color & 0x00FF_FFFF);
        }
        let text = notecraft_storage::structure::render_notebook_config(&config);
        atomic(&path, text.as_bytes()).map_err(io)?;
        if let Some(nb) = self.notebooks.iter_mut().find(|nb| nb.id == notebook) {
            if let Some(name) = name {
                nb.name = name.to_owned();
            }
            if let Some(color) = color {
                nb.color = color & 0x00FF_FFFF;
            }
        }
        self.mark_changed();
        Ok(())
    }

    // ---- the Recycle Bin ----------------------------------------------------------------

    /// Put a deleted item back. A page goes to its old section at its old place (the section
    /// shown when that is gone), a section to its old group (the top level when that is gone).
    pub(super) fn onenote_restore(
        &mut self,
        notebook: &str,
        item: &TrashItem,
    ) -> Result<Restored, EditError> {
        let Some(book) = self.onenote.get(notebook) else {
            return fail("That notebook is not open.");
        };
        let root = book.root.clone();
        let slot_dir = notecraft_storage::trash::trash_dir(&root).join(&item.slot);
        let restored = match item.kind {
            TrashKind::Page => self.onenote_restore_page(notebook, item, &slot_dir)?,
            TrashKind::Section => self.onenote_restore_section(notebook, item, &slot_dir)?,
            TrashKind::Group => self.onenote_restore_group(notebook, item, &slot_dir)?,
        };
        if let Err(err) = purge_slot(&root, &item.slot) {
            tracing::warn!(slot = %item.slot, "cannot empty the slot of a restored item: {err}");
        }
        self.recycle.stale = true;
        self.refresh_recycle();
        Ok(restored)
    }

    fn onenote_restore_page(
        &mut self,
        notebook: &str,
        item: &TrashItem,
        slot_dir: &Path,
    ) -> Result<Restored, EditError> {
        let incoming = read_trashed_page(&slot_dir.join(&item.name)).map_err(io)?;
        let original = item.parent();
        let original_id = format!("{notebook}/{original}");
        let nb = self
            .notebooks
            .iter()
            .find(|nb| nb.id == notebook)
            .cloned()
            .ok_or_else(|| io("That notebook is not open.".to_owned()))?;
        let (section, in_place) = match nb.section(&original_id).filter(|_| !original.is_empty()) {
            Some(section) => (section.clone(), true),
            None => {
                let shown = self
                    .selection
                    .section
                    .as_deref()
                    .and_then(|id| nb.section(id))
                    .or_else(|| nb.first_section());
                match shown {
                    Some(section) => (section.clone(), false),
                    None => return fail("Create a section first, then restore the page."),
                }
            }
        };
        let ctx = self.onenote_ctx(&section.id)?;
        let title = if incoming.page.title.trim().is_empty() {
            NEW_PAGE_TITLE.to_owned()
        } else {
            incoming.page.title.clone()
        };
        let wanted = page_file_name(&title, "notecraft");
        let stem = wanted.strip_suffix(".notecraft").unwrap_or(&wanted);
        let taken: Vec<String> = ctx
            .model
            .pages
            .iter()
            .map(|p| base(&p.id).to_owned())
            .collect();
        let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
        let file = unique_file_name(stem, "notecraft", &refs);
        let id = format!("{}/{file}", ctx.model.id);
        let level = if in_place { item.level } else { 0 };
        let new_page = PageRef::new(id.clone(), title, level);
        let mut list = to_listing(&ctx.model.pages);
        let at = if in_place { item.index } else { list.len() };
        insert_block(&mut list, at, to_listing(std::slice::from_ref(&new_page)));
        let mut all = ctx.model.pages.clone();
        all.push(new_page);
        let pages = from_listing(&list, &all);
        let guid = incoming.page.guid.clone();
        let plan = WritePlan {
            relevel: releveled(&ctx.model.pages, &pages),
            incoming: std::iter::once((id.clone(), incoming)).collect(),
            ..WritePlan::default()
        };
        let done = self.onenote_write(&ctx, &pages, &BTreeMap::new(), &plan)?;
        self.onenote_set_pages(&ctx, pages, &done);
        // The page text comes from the file as it is now (pictures go to the media cache).
        let sec = self
            .onenote
            .get(notebook)
            .and_then(|b| b.section(&ctx.one.id))
            .cloned();
        let text = sec
            .as_ref()
            .and_then(|sec| crate::onenote_store::reread_section(&ctx.root, sec))
            .and_then(|again| {
                again
                    .pages
                    .into_iter()
                    .find(|(g, _)| g.is_some() && *g == guid)
                    .map(|(_, text)| text)
            })
            .unwrap_or_default();
        self.load_onenote_page(&id, text);
        let rel = id
            .strip_prefix(&format!("{notebook}/"))
            .unwrap_or(&id)
            .to_owned();
        self.select_page_id(&id);
        Ok(Restored {
            id,
            path: rel,
            in_place,
        })
    }

    fn onenote_restore_section(
        &mut self,
        notebook: &str,
        item: &TrashItem,
        slot_dir: &Path,
    ) -> Result<Restored, EditError> {
        let holder = slot_dir.join(&item.name);
        let file = std::fs::read_dir(&holder)
            .map_err(|e| io(format!("the deleted section cannot be read: {e}")))?
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .find(|n| n.to_ascii_lowercase().ends_with(".one"))
            .ok_or_else(|| io("The deleted section has no file.".to_owned()))?;
        let (root, mut book, mut nodes) = self.onenote_book_of(notebook)?;
        let original_parent = item.parent();
        let group_id = (!original_parent.is_empty())
            .then(|| format!("{notebook}/{original_parent}"))
            .filter(|gid| {
                matches!(
                    find_node(&nodes, None, gid, 0).map(|f| f.node),
                    Some(SectionNode::Group(_))
                )
            });
        let in_place = group_id.is_some() || original_parent.is_empty();
        let folder = Self::onenote_folder_of(&book, group_id.as_deref())?;
        let parent_dir = group_id
            .as_deref()
            .and_then(|g| book.group(g))
            .map(|g| g.dir.clone())
            .unwrap_or_default();
        let target_dir = if folder.is_empty() {
            root.clone()
        } else {
            root.join(&folder)
        };
        let (new_file_name, stem) = free_section_file(
            &target_dir,
            file.strip_suffix(".one").unwrap_or(&file),
            None,
        );
        // Move the file (and its folder of file data) in.
        let from = holder.join(&file);
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| io(format!("{} cannot be made: {e}", target_dir.display())))?;
        std::fs::rename(&from, target_dir.join(&new_file_name))
            .map_err(|e| io(format!("the section cannot be put back: {e}")))?;
        let old_stem = file.strip_suffix(".one").unwrap_or(&file);
        let data = holder.join(format!("{old_stem}_onefiles"));
        if data.is_dir() {
            let _ = std::fs::rename(&data, target_dir.join(format!("{stem}_onefiles")));
        }
        let new_file = join(&folder, &new_file_name);
        let Some(children) = children_of(&nodes, group_id.as_deref()) else {
            return fail("No section group with that id is open.");
        };
        let dir_name = unique_dir_name(&stem, &names_of(children));
        let dir = join(&parent_dir, &dir_name);
        let loaded =
            load_section_file(&root, notebook, &new_file, &dir).map_err(|e| io(e.to_string()))?;
        let LoadedNode {
            node,
            sections,
            texts,
            ..
        } = loaded;
        book.sections.extend(sections);
        let id = format!("{notebook}/{dir}");
        let Some(list) = children_mut(&mut nodes, group_id.as_deref(), 0) else {
            return fail("No section group with that id is open.");
        };
        let at = if in_place { item.index } else { list.len() };
        list.insert(at.min(list.len()), node);
        Self::onenote_write_toc(&root, &nodes, &book, group_id.as_deref(), &[])?;
        self.onenote_install(notebook, nodes, book);
        for (page, text) in texts {
            self.load_onenote_page(&page, text);
        }
        self.select_section_id(&id);
        Ok(Restored {
            id,
            path: dir,
            in_place: in_place && stem == item.name,
        })
    }

    fn onenote_restore_group(
        &mut self,
        notebook: &str,
        item: &TrashItem,
        slot_dir: &Path,
    ) -> Result<Restored, EditError> {
        let (root, mut book, mut nodes) = self.onenote_book_of(notebook)?;
        let original_parent = item.parent();
        let group_id = (!original_parent.is_empty())
            .then(|| format!("{notebook}/{original_parent}"))
            .filter(|gid| {
                matches!(
                    find_node(&nodes, None, gid, 0).map(|f| f.node),
                    Some(SectionNode::Group(_))
                )
            });
        let in_place = group_id.is_some() || original_parent.is_empty();
        let folder = Self::onenote_folder_of(&book, group_id.as_deref())?;
        let parent_dir = group_id
            .as_deref()
            .and_then(|g| book.group(g))
            .map(|g| g.dir.clone())
            .unwrap_or_default();
        let target_dir = if folder.is_empty() {
            root.clone()
        } else {
            root.join(&folder)
        };
        let name = free_folder(&target_dir, &item.name);
        let new_folder = join(&folder, &name);
        std::fs::rename(slot_dir.join(&item.name), root.join(&new_folder))
            .map_err(|e| io(format!("the section group cannot be put back: {e}")))?;
        let Some(children) = children_of(&nodes, group_id.as_deref()) else {
            return fail("No section group with that id is open.");
        };
        let dir_name = unique_dir_name(&name, &names_of(children));
        let dir = join(&parent_dir, &dir_name);
        let loaded = load_group_folder(&root, notebook, &new_folder, &name, &dir)
            .map_err(|e| io(e.to_string()))?;
        let LoadedNode {
            node,
            sections,
            groups,
            texts,
            ..
        } = loaded;
        book.sections.extend(sections);
        book.groups.extend(groups);
        let id = format!("{notebook}/{dir}");
        let Some(list) = children_mut(&mut nodes, group_id.as_deref(), 0) else {
            return fail("No section group with that id is open.");
        };
        let at = if in_place { item.index } else { list.len() };
        list.insert(at.min(list.len()), node);
        Self::onenote_write_toc(&root, &nodes, &book, group_id.as_deref(), &[])?;
        self.onenote_install(notebook, nodes, book);
        for (page, text) in texts {
            self.load_onenote_page(&page, text);
        }
        Ok(Restored {
            id,
            path: dir,
            in_place: in_place && name == item.name,
        })
    }
}

fn found_index(names: &[String], name: &str) -> usize {
    names.iter().position(|n| n == name).unwrap_or(names.len())
}

fn nodes_find_node_mut<'a>(nodes: &'a mut [SectionNode], id: &str) -> Option<&'a mut SectionNode> {
    for node in nodes {
        if node_id(node) == id {
            return Some(node);
        }
        if let SectionNode::Group(g) = node {
            if let Some(found) = nodes_find_node_mut(&mut g.children, id) {
                return Some(found);
            }
        }
    }
    None
}
