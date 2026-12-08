//! Page links in a notebook stored in OneNote format (docs/onenote-write.md section 24): the
//! path a page is linked by, the map of link targets handed to the OneNote writer, and
//! rewriting the links when a page is renamed.
//!
//! A page of this notebook is known to the session by an id that keeps the file name the page
//! had when the notebook was opened, so a rename changes the title and not the id. Links go by
//! the title (as they do in OneNote), so the path a link resolves against is made from the
//! current title.

use std::sync::Arc;

use notecraft_model::{Notebook, SectionNode};
use notecraft_onenote_export::{LinkMap, LinkTarget};
use notecraft_storage::paths::page_file_name;

use super::Session;
use crate::link_rename::{plan, PageSource, PlanPage, RewritePlan};
use crate::links::{link_pages_with, page_path};
use crate::undo::{FsOp, Op};

/// Deepest group nesting walked.
const MAX_DEPTH: usize = 64;

/// The stem of a file name: the name without its extension.
fn stem(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(s, _)| s)
}

/// Whether `id_stem` is `want`, or `want` followed by a number (` 2`): the names a page with
/// that title can have in a section.
fn is_name_of(id_stem: &str, want: &str) -> bool {
    let a = id_stem.to_lowercase();
    let b = want.to_lowercase();
    match a.strip_prefix(&b) {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix(' ')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())),
        None => false,
    }
}

/// The path a page of a OneNote notebook is linked by: its section folder and its title made
/// into a file name (`Work/Plan.md`). A page keeps the name its id has while that is still a
/// name of its title (numbered when two pages share a title); a page renamed since it was
/// opened has the name of its new title.
pub(crate) fn link_path(notebook: &str, page_id: &str, title: &str) -> Option<String> {
    let path = page_path(notebook, page_id)?;
    let (dir, file) = path.rsplit_once('/').map_or(("", path), |(d, f)| (d, f));
    let want = page_file_name(title, "md");
    let want_stem = stem(&want);
    if is_name_of(stem(file), want_stem) {
        return Some(path.to_owned());
    }
    Some(if dir.is_empty() {
        want
    } else {
        format!("{dir}/{want}")
    })
}

impl Session {
    /// The path page `page_id` of notebook `notebook` is linked by: from its title in a
    /// notebook stored in OneNote format, from its id otherwise.
    pub(crate) fn link_path_of(
        &self,
        notebook: &str,
        page_id: &str,
        title: &str,
    ) -> Option<String> {
        if self.onenote.contains_key(notebook) {
            link_path(notebook, page_id, title)
        } else {
            page_path(notebook, page_id).map(str::to_owned)
        }
    }

    /// The pages a link in notebook `notebook` can point to, with the paths links resolve
    /// against.
    pub(crate) fn link_pages_of(&self, nb: &Notebook) -> Vec<notecraft_markdown::LinkPage> {
        link_pages_with(
            nb,
            &|id| self.link_aliases.get(id).cloned().unwrap_or_default(),
            &|id, title| self.link_path_of(&nb.id, id, title),
        )
    }

    /// Every page of OneNote notebook `owner` as a target of a OneNote page link: where it is
    /// (section file and GUID), its title, and its GUID. A page with no GUID yet is left out
    /// (it has not been written, so nothing can point to it).
    pub(crate) fn onenote_link_map(&self, owner: &str) -> Arc<LinkMap> {
        let mut pages: Vec<LinkTarget> = Vec::new();
        let (Some(book), Some(nb)) = (
            self.onenote.get(owner),
            self.notebooks.iter().find(|nb| nb.id == owner),
        ) else {
            return LinkMap::shared(pages);
        };
        fn walk(nodes: &[SectionNode], depth: usize, f: &mut dyn FnMut(&notecraft_model::Section)) {
            if depth > MAX_DEPTH {
                return;
            }
            for n in nodes {
                match n {
                    SectionNode::Section(s) => f(s),
                    SectionNode::Group(g) => walk(&g.children, depth + 1, f),
                }
            }
        }
        walk(&nb.sections, 0, &mut |section| {
            let Some(one) = book.section(&section.id) else {
                return;
            };
            let Some(section_guid) = one.guid.clone() else {
                return;
            };
            let file = one
                .file
                .rsplit('/')
                .next()
                .unwrap_or(one.file.as_str())
                .to_owned();
            for p in &section.pages {
                let Some(path) = link_path(owner, &p.id, &p.title) else {
                    continue;
                };
                let guid = one
                    .pages
                    .iter()
                    .find(|o| o.id == p.id)
                    .and_then(|o| o.guid.clone());
                pages.push(LinkTarget {
                    id: p.id.clone(),
                    path,
                    title: p.title.clone(),
                    section_file: file.clone(),
                    section_guid: section_guid.clone(),
                    page_guid: guid,
                });
            }
        });
        LinkMap::shared(pages)
    }

    /// `plan` with the link targets of notebook `owner` filled in, for a section write.
    pub(crate) fn onenote_plan_with_links(
        &self,
        owner: &str,
        plan: &crate::onenote_store::WritePlan,
    ) -> crate::onenote_store::WritePlan {
        let map = self.onenote_link_map(owner);
        let mut out = plan.clone();
        out.link_paths = map
            .pages
            .iter()
            .map(|t| (t.id.clone(), t.path.clone()))
            .collect();
        out.links = Some(map);
        out
    }

    /// The edits that keep page links working when page `page` of a OneNote notebook is
    /// renamed to `title`: planned before the rename, from the text the session holds (the
    /// same planner as for a markdown notebook, docs/markdown.md 5.4).
    pub(crate) fn onenote_rename_link_plan(&self, page: &str, title: &str) -> Option<RewritePlan> {
        if !self.link_update_on_rename() {
            return None;
        }
        let owner = self.onenote_owner(page)?.to_owned();
        let nb = self.notebooks.iter().find(|nb| nb.id == owner)?;
        let mut pages: Vec<PlanPage> = Vec::new();
        for lp in self.link_pages_of(nb) {
            let (old, new) = if lp.id == page {
                let dir = lp.path.rsplit_once('/').map_or("", |(d, _)| d);
                let file = page_file_name(title, "md");
                let new = if dir.is_empty() {
                    file
                } else {
                    format!("{dir}/{file}")
                };
                (lp.path.clone(), new)
            } else {
                (lp.path.clone(), lp.path.clone())
            };
            pages.push(PlanPage {
                rel: page_path(&owner, &lp.id).unwrap_or(&lp.id).to_owned(),
                id: lp.id,
                old,
                new,
                aliases: lp.aliases,
            });
        }
        let found = plan(&pages, &mut |p| {
            let text = self.page_text(&p.id)?;
            Some(PageSource {
                text: text.to_owned(),
                blocked: if self.page_is_read_only(&p.id) {
                    Some(crate::link_rename::SkipReason::ReadOnly)
                } else if self.page_has_conflict(&p.id) {
                    Some(crate::link_rename::SkipReason::Conflict)
                } else {
                    None
                },
            })
        });
        (!found.is_empty()).then_some(found)
    }

    /// Apply a plan of [`Session::onenote_rename_link_plan`] to the pages' text. Returns the
    /// operations that did (they go in the undo step of the rename) and the report. Each page
    /// is saved, which writes its links with the new targets.
    pub(crate) fn onenote_apply_link_plan(
        &mut self,
        owner: &str,
        found: &RewritePlan,
    ) -> (Vec<Op>, super::rename_links::LinkUpdateReport) {
        let mut ops = Vec::new();
        let mut report = super::rename_links::LinkUpdateReport {
            skipped: found
                .skipped
                .iter()
                .map(|(id, why)| {
                    (
                        page_path(owner, id).unwrap_or(id).to_owned(),
                        why.label().to_owned(),
                    )
                })
                .collect(),
            unfixable: found.unfixable,
            ..Default::default()
        };
        for pe in &found.pages {
            let mut changed = false;
            for e in &pe.edits {
                let op = Op::Fs(FsOp::PatchText {
                    notebook: owner.to_owned(),
                    rel: page_path(owner, &pe.id).unwrap_or(&pe.id).to_owned(),
                    at: e.at,
                    removed: e.removed.clone(),
                    inserted: e.inserted.clone(),
                });
                if let Op::Fs(fs) = &op {
                    if fs.apply(self) {
                        report.links += 1;
                        changed = true;
                        ops.push(op);
                    } else {
                        report.unfixable += 1;
                    }
                }
            }
            if changed {
                report.pages += 1;
                // Written now, so the file has the new targets (a page that cannot be saved
                // without a question stays unsaved, with its new text, like any edit).
                let _ = self.save_page(&pe.id);
            }
        }
        (ops, report)
    }
}
