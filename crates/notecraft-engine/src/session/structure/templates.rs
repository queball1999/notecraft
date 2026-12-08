//! Page templates in the session (ST-11, build_plan/05 PR 3.5): the list, making a page from a
//! template, saving the page shown as a template, and the default template of a section.
//!
//! A page made from a template is an ordinary new page whose first text is the template, so it
//! is one undo step (the same step as New Page). A template with a canvas block (ink, shapes,
//! container places, placed pictures) makes a `.notecraft` page, and the pictures it links are
//! copied into the section's `attachments` folder in the same step. The default template of a section is the
//! `default_template` key of its `.section.toml`; setting it is one undo step too, and New Page
//! in that section starts from it. The built-in text and the user's template files are in
//! `crate::templates`.
//!
//! A notebook stored in OneNote format works the same way (docs/onenote-write.md section 23).
//! A page made from a template is written into the section file by the OneNote store, with its
//! text, page color, and rule lines. The section file has no place for a default template, so it
//! is kept in a file of NoteCraft's own data for the notebook (`section_templates.txt`, one
//! `<section key><TAB><template id>` line per section, keyed by the section's identity in the
//! file so a rename or move keeps it), and setting it is an undo step.

use notecraft_i18n::t as tr;
use std::path::{Path, PathBuf};

use notecraft_markdown::Editor;
use notecraft_storage::section_toml::{read_section_config, SectionKind, SECTION_FILE_NAME};
use notecraft_storage::structure::create_file_new;

use super::{attachment_links, fail, EditError, Plan};
use crate::panes::{Pane, TemplatesState};
use crate::session::{PageView, Session};
use crate::templates::{
    built_in_templates, built_in_text, list_user_templates, user_file, user_file_name,
    user_files_dir, user_name, user_text, TemplateFile, TemplateInfo, TemplateText, BLANK_ID,
    MAX_TEMPLATE_BYTES, MAX_TEMPLATE_FILES, MAX_TEMPLATE_FILE_BYTES, USER_PREFIX,
};
use crate::undo::{Action, Scope, Transaction};

/// The file of NoteCraft's own data for a notebook stored in OneNote format that holds the
/// default template of each section.
const ONENOTE_DEFAULTS_FILE: &str = "section_templates.txt";

/// A page's file text as a template: everything is kept (text, container markers, page style,
/// and the canvas block with ink, shapes, container places, and placed pictures) except the
/// page's own id and times, which a page made from the template gets fresh.
fn template_from_page(text: &str) -> String {
    let mut editor = Editor::new(text);
    let cleaned = editor
        .set_frontmatter_map("notecraft", &[("id", None)])
        .and_then(|()| editor.remove_frontmatter("created").map(|_| ()))
        .and_then(|()| editor.remove_frontmatter("modified").map(|_| ()))
        .and_then(|()| editor.finish());
    cleaned.unwrap_or_else(|_| text.to_owned())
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
        self.templates_pane.generation = self.templates_pane.generation.wrapping_add(1);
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
            let dir = self.templates_dir.as_deref()?;
            let mut text = user_text(dir, id)?;
            // The pictures and files the text links, kept beside the template.
            let kept = user_files_dir(dir, user_name(id)?);
            text.files = attachment_links(&text.body)
                .into_iter()
                .map(|name| TemplateFile {
                    source: kept.join(&name),
                    name,
                })
                .filter(|file| file.source.is_file())
                .collect();
            return Some(text);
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
            return fail(tr("edit-that-template-is-not-available"));
        };
        let title = Some(template.title.as_str()).filter(|t| !t.is_empty());
        self.create_page_from_text(section, title, &template)
    }

    /// Make the page of `template` in `section` (its kind, text, and pictures).
    pub(in crate::session) fn create_page_from_text(
        &mut self,
        section: &str,
        title: Option<&str>,
        template: &TemplateText,
    ) -> Result<String, EditError> {
        let files: Vec<(String, PathBuf)> = template
            .files
            .iter()
            .map(|file| (file.name.clone(), file.source.clone()))
            .collect();
        self.create_page_full(
            section,
            title,
            template.ext(),
            &|_| template.body.clone(),
            &files,
        )
    }

    /// The template `id` read as a page, to draw a preview of it in the Templates pane. The
    /// pictures a template keeps are not loaded for it.
    pub fn template_view(&self, id: &str) -> Option<PageView> {
        Some(PageView::from_text(&self.template_text(id)?.body))
    }

    /// Save the page shown as a template named `name` in the settings folder, and return its
    /// id. The text, the page style, and the canvas block (ink, shapes, container places, and
    /// placed pictures) are kept, and so are the pictures and files the text links, which are
    /// copied beside the template; the page's id and times are not. A name that is taken is
    /// refused. The page's unsaved changes are included.
    pub fn save_page_as_template(&mut self, name: &str) -> Result<String, EditError> {
        let Some(dir) = self.templates_dir.clone() else {
            return fail(tr("edit-templates-cannot-be-saved-there-is"));
        };
        let Some(page) = self.selection.page.clone() else {
            return fail(tr("edit-no-page-is-shown"));
        };
        let name = name.trim();
        if name.is_empty() {
            return fail(tr("edit-give-the-template-a-name"));
        }
        let Some(Ok(text)) = self.file_text(&page) else {
            return fail(tr("edit-this-page-cannot-be-saved-as"));
        };
        let body = template_from_page(&text);
        if body.len() as u64 > MAX_TEMPLATE_BYTES {
            return fail(tr("edit-this-page-is-too-large-to"));
        }
        let ext = if notecraft_storage::find_canvas_block(&body).is_some() {
            "notecraft"
        } else {
            "md"
        };
        let stem = user_file_name(name)
            .strip_suffix(".md")
            .unwrap_or_default()
            .to_owned();
        if stem.is_empty() {
            return fail(tr("edit-give-the-template-a-name"));
        }
        if user_file(&dir, &stem).is_some() {
            return Err(EditError(format!("a template named {stem} already exists")));
        }
        // Pictures and files the page links, from the folder of its section (for a page of a
        // notebook stored in OneNote format, from the media cache of the section).
        let from = self.template_attachment_dir(&page);
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        let mut total = 0u64;
        for link in attachment_links(&body) {
            let Some(source) = from.as_ref().map(|dir| dir.join(&link)) else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(&source) else {
                continue;
            };
            total = total.saturating_add(meta.len());
            if !meta.is_file() {
                continue;
            }
            files.push((link, source));
            if files.len() > MAX_TEMPLATE_FILES || total > MAX_TEMPLATE_FILE_BYTES {
                return fail(tr("edit-this-page-has-too-many-pictures"));
            }
        }
        let kept = user_files_dir(&dir, &stem);
        for (link, source) in &files {
            if let Err(err) = notecraft_storage::structure::copy_file_new(source, &kept.join(link))
            {
                let _ = std::fs::remove_dir_all(&kept);
                return Err(EditError(format!("cannot copy a picture: {err}")));
            }
        }
        let file = format!("{stem}.{ext}");
        if let Err(err) = create_file_new(&dir.join(&file), &body) {
            let _ = std::fs::remove_dir_all(&kept);
            return Err(match err {
                notecraft_storage::structure::StructureError::Exists(_) => {
                    EditError(format!("a template named {stem} already exists"))
                }
                other => EditError(format!("cannot save the template: {other}")),
            });
        }
        self.templates_pane.generation = self.templates_pane.generation.wrapping_add(1);
        self.mark_changed();
        Ok(format!("{USER_PREFIX}{stem}"))
    }

    /// Delete the user's template `id` for good, with the pictures it keeps. Not undoable.
    /// Built-in templates cannot be deleted.
    pub fn delete_user_template(&mut self, id: &str) -> Result<(), EditError> {
        let (Some(name), Some(dir)) = (user_name(id), self.templates_dir.clone()) else {
            return fail(tr("edit-only-your-own-templates-can-be"));
        };
        let Some(file) = user_file(&dir, name) else {
            return fail(tr("edit-that-template-is-not-available"));
        };
        std::fs::remove_file(&file)
            .map_err(|err| EditError(format!("cannot delete the template: {err}")))?;
        // The pictures it kept go with it.
        let kept = user_files_dir(&dir, name);
        if kept.is_dir() {
            let _ = std::fs::remove_dir_all(&kept);
        }
        self.templates_pane.generation = self.templates_pane.generation.wrapping_add(1);
        self.mark_changed();
        Ok(())
    }

    /// The folder the pictures and files `page` links are kept in.
    fn template_attachment_dir(&self, page: &str) -> Option<PathBuf> {
        if let Some(owner) = self.onenote_owner(page) {
            let book = self.onenote.get(owner)?;
            let section = self
                .notebooks
                .iter()
                .find_map(|nb| nb.section_of_page(page))?;
            let one = book.section(&section.id)?;
            return Some(book.media_root().join(&one.dir).join("attachments"));
        }
        self.page_file_path(page)
            .and_then(|file| file.parent().map(|p| p.join("attachments")))
    }

    /// The sidecar file and line key of the default template of a OneNote section.
    fn onenote_default_file(&self, section: &str) -> Option<(PathBuf, String)> {
        let owner = self.onenote_owner(section)?;
        let book = self.onenote.get(owner)?;
        let one = book.section(section)?;
        let key = one
            .guid
            .as_deref()
            .map_or_else(|| format!("dir:{}", one.dir), |g| format!("guid:{g}"));
        Some((
            notecraft_storage::meta::meta_path(&book.root, ONENOTE_DEFAULTS_FILE),
            key,
        ))
    }

    /// Set or clear the default template of a section of a notebook stored in OneNote format,
    /// without recording a step.
    pub(crate) fn write_onenote_default_template(
        &mut self,
        section: &str,
        template: Option<&str>,
    ) -> Result<(), EditError> {
        let Some((path, key)) = self.onenote_default_file(section) else {
            return fail(tr("edit-a-default-template-is-set-on"));
        };
        let mut lines: Vec<String> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter(|line| line.split('\t').next() != Some(key.as_str()))
            .map(str::to_owned)
            .collect();
        if let Some(template) = template {
            lines.push(format!("{key}\t{template}"));
        }
        let mut text = lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        crate::onenote_ops::atomic(&path, text.as_bytes()).map_err(EditError)?;
        self.mark_changed();
        Ok(())
    }

    /// The template id new pages in `section` start from, if the section has one.
    pub fn section_default_template(&self, section: &str) -> Option<String> {
        if self.onenote_owner(section).is_some() {
            let (path, key) = self.onenote_default_file(section)?;
            return std::fs::read_to_string(path)
                .ok()?
                .lines()
                .find_map(|line| {
                    let (k, id) = line.split_once('\t')?;
                    (k == key && !id.trim().is_empty()).then(|| id.trim().to_owned())
                });
        }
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
    pub(in crate::session) fn default_template_body(&self, section: &str) -> Option<TemplateText> {
        let id = self.section_default_template(section)?;
        if id == BLANK_ID {
            return None;
        }
        self.template_text(&id)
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
                return fail(tr("edit-that-template-is-not-available"));
            }
        }
        if self.onenote_owner(section).is_some() {
            let wanted = id.map(str::to_owned);
            let current = self.section_default_template(section);
            if current == wanted {
                return Ok(());
            }
            self.write_onenote_default_template(section, wanted.as_deref())?;
            self.record_onenote(
                "Default template",
                Action::DefaultTemplate {
                    section: section.to_owned(),
                    template: wanted,
                },
                Action::DefaultTemplate {
                    section: section.to_owned(),
                    template: current,
                },
            );
            return Ok(());
        }
        let mut plan = Plan::owning(self, section)?;
        if plan.notebook.section(section).is_none() {
            return fail(tr("edit-a-default-template-is-set-on"));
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
            fail(tr("edit-the-default-template-could-not-be"))
        }
    }
}

#[cfg(test)]
#[path = "templates_tests.rs"]
mod tests;
