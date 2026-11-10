//! Page templates in the session (ST-11, build_plan/05 PR 3.5): the list, making a page from a
//! template, saving the page shown as a template, and the default template of a section.
//!
//! A page made from a template is an ordinary new page whose first text is the template, so it
//! is one undo step (the same step as New Page). The default template of a section is the
//! `default_template` key of its `.section.toml`; setting it is one undo step too, and New Page
//! in that section starts from it. The built-in text and the user's template files are in
//! `crate::templates`.

use notecraft_i18n::t as tr;
use std::path::{Path, PathBuf};

use notecraft_markdown::{apply_edits, remove_container_markers, Editor};
use notecraft_storage::section_toml::{read_section_config, SectionKind, SECTION_FILE_NAME};
use notecraft_storage::structure::create_file_new;
use notecraft_storage::{find_canvas_block, strip_canvas_block};

use super::{fail, EditError, Plan};
use crate::panes::{Pane, TemplatesState};
use crate::session::Session;
use crate::templates::{
    built_in_templates, built_in_text, list_user_templates, user_file_name, user_name, user_text,
    TemplateInfo, TemplateText, BLANK_ID, MAX_TEMPLATE_BYTES, USER_PREFIX,
};
use crate::undo::{Scope, Transaction};

/// A page's text as a template: the text with the canvas block, container markers, and the
/// page's own id and times taken out. Positions and ink are not kept.
fn template_from_page(text: &str) -> String {
    let block_start = find_canvas_block(text).map_or(text.len(), |block| block.block.start);
    let plain = apply_edits(text, &remove_container_markers(text, block_start))
        .unwrap_or_else(|_| text.to_owned());
    let plain = strip_canvas_block(&plain);
    let mut editor = Editor::new(&plain);
    let cleaned = editor
        .set_frontmatter_map("notecraft", &[("id", None)])
        .and_then(|()| editor.remove_frontmatter("created").map(|_| ()))
        .and_then(|()| editor.remove_frontmatter("modified").map(|_| ()))
        .and_then(|()| editor.finish());
    cleaned.unwrap_or(plain)
}

impl Session {
    /// The folder the user's own templates are kept in (`templates` in the settings folder).
    pub fn templates_dir(&self) -> Option<&Path> {
        self.templates_dir.as_deref()
    }

    /// Keep the user's templates in `dir`; `None` when there is no settings folder, which
    /// leaves only the built-in templates.
    pub fn set_templates_dir(&mut self, dir: Option<PathBuf>) {
        self.templates_dir = dir;
    }

    /// The Page Templates pane state.
    pub fn templates_state(&self) -> &TemplatesState {
        &self.templates_pane
    }

    pub(crate) fn open_templates(&mut self) {
        self.close_side_panes(Some(Pane::Templates));
        self.templates_pane.open = true;
        self.templates_pane.seen = None;
        self.refresh_templates();
        self.mark_changed();
    }

    /// Read the default template of the section shown again when the pane is open and the
    /// session changed since.
    pub(crate) fn refresh_templates(&mut self) {
        if !self.templates_pane.open || self.templates_pane.seen == Some(self.revision) {
            return;
        }
        let default = self
            .selection
            .section
            .clone()
            .and_then(|section| self.section_default_template(&section));
        self.templates_pane.default = default;
        self.templates_pane.seen = Some(self.revision);
    }

    /// Every template: the built-in ones, then the user's, each in list order.
    pub fn page_templates(&self) -> Vec<TemplateInfo> {
        let mut all = built_in_templates();
        if let Some(dir) = &self.templates_dir {
            all.extend(list_user_templates(dir));
        }
        all
    }

    /// The text of template `id`, with `{date}` filled in by the session clock.
    pub fn template_text(&self, id: &str) -> Option<TemplateText> {
        if id.starts_with(USER_PREFIX) {
            return user_text(self.templates_dir.as_deref()?, id);
        }
        let date = self
            .clock
            .now()
            .map(|stamp| stamp.date())
            .unwrap_or_default();
        built_in_text(id, &date)
    }

    /// Add a page made from template `id` at the end of `section` and show it. One undo step.
    /// Returns the page id.
    pub fn create_page_from_template(
        &mut self,
        section: &str,
        id: &str,
    ) -> Result<String, EditError> {
        let Some(template) = self.template_text(id) else {
            return fail(&tr("edit-that-template-is-not-available"));
        };
        let title = Some(template.title.as_str()).filter(|t| !t.is_empty());
        self.create_page_with(section, title, &|_| template.body.clone())
    }

    /// Save the page shown as a template named `name` in the settings folder, and return its
    /// id. The text is kept; ink, positions, and the page's id and times are not. A name that
    /// is taken is refused.
    pub fn save_page_as_template(&mut self, name: &str) -> Result<String, EditError> {
        let Some(dir) = self.templates_dir.clone() else {
            return fail(&tr("edit-templates-cannot-be-saved-there-is"));
        };
        let Some(page) = self.selection.page.clone() else {
            return fail(&tr("edit-no-page-is-shown"));
        };
        let name = name.trim();
        if name.is_empty() {
            return fail(&tr("edit-give-the-template-a-name"));
        }
        let Some(Ok(text)) = self.file_text(&page) else {
            return fail(&tr("edit-this-page-cannot-be-saved-as"));
        };
        let body = template_from_page(&text);
        if body.len() as u64 > MAX_TEMPLATE_BYTES {
            return fail(&tr("edit-this-page-is-too-large-to"));
        }
        let file = user_file_name(name);
        let stem = file.strip_suffix(".md").unwrap_or(&file).to_owned();
        create_file_new(&dir.join(&file), &body).map_err(|err| match err {
            notecraft_storage::structure::StructureError::Exists(_) => {
                EditError(format!("a template named {stem} already exists"))
            }
            other => EditError(format!("cannot save the template: {other}")),
        })?;
        self.mark_changed();
        Ok(format!("{USER_PREFIX}{stem}"))
    }

    /// Delete the user's template `id` for good. Not undoable. Built-in templates cannot be
    /// deleted.
    pub fn delete_user_template(&mut self, id: &str) -> Result<(), EditError> {
        let (Some(name), Some(dir)) = (user_name(id), self.templates_dir.clone()) else {
            return fail(&tr("edit-only-your-own-templates-can-be"));
        };
        std::fs::remove_file(dir.join(format!("{name}.md")))
            .map_err(|err| EditError(format!("cannot delete the template: {err}")))?;
        self.mark_changed();
        Ok(())
    }

    /// The template id new pages in `section` start from, if the section has one.
    pub fn section_default_template(&self, section: &str) -> Option<String> {
        let (_, root, rel) = self.section_folder(section)?;
        read_section_config(&root.join(rel).join(SECTION_FILE_NAME))
            .0
            .default_template
    }

    /// The notebook id, folder, and path inside it of the section with `id`.
    fn section_folder(&self, section: &str) -> Option<(String, PathBuf, String)> {
        let notebook = self
            .notebooks
            .iter()
            .find(|nb| nb.section(section).is_some())?;
        let root = self.notebook_roots.get(&notebook.id)?.clone();
        let rel = section
            .strip_prefix(notebook.id.as_str())?
            .strip_prefix('/')?;
        Some((notebook.id.clone(), root, rel.to_owned()))
    }

    /// The text a new page in `section` starts from, when the section has a default template
    /// that is not blank and can be read.
    pub(in crate::session) fn default_template_body(&self, section: &str) -> Option<String> {
        let id = self.section_default_template(section)?;
        if id == BLANK_ID {
            return None;
        }
        Some(self.template_text(&id)?.body)
    }

    /// Make template `id` the one new pages in `section` start from; `None` (or the blank
    /// template) removes the default. One undo step.
    pub fn set_section_default_template(
        &mut self,
        section: &str,
        id: Option<&str>,
    ) -> Result<(), EditError> {
        let id = id
            .map(str::trim)
            .filter(|id| !id.is_empty() && *id != BLANK_ID);
        if let Some(id) = id {
            if self.template_text(id).is_none() {
                return fail(&tr("edit-that-template-is-not-available"));
            }
        }
        let mut plan = Plan::owning(self, section)?;
        if plan.notebook.section(section).is_none() {
            return fail(&tr("edit-a-default-template-is-set-on"));
        }
        let dir = plan.rel(section).to_owned();
        let wanted = id.map(str::to_owned);
        if self.section_default_template(section) == wanted {
            return Ok(());
        }
        plan.section_config(&dir, |config| {
            config.kind.get_or_insert(SectionKind::Section);
            config.default_template = wanted;
        });
        let tx = plan.ops.into_iter().fold(
            Transaction::new(Scope::Notebook, "Default template"),
            Transaction::with,
        );
        if self.commit(tx) {
            Ok(())
        } else {
            fail(&tr("edit-the-default-template-could-not-be"))
        }
    }
}

#[cfg(test)]
#[path = "templates_tests.rs"]
mod tests;
