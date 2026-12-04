//! Import a OneNote file into a new notebook folder (PR 3.17, docs/onenote-import.md
//! section 11).
//!
//! The reader (`notecraft-onenote`) and the mapping (`notecraft-onenote-import`) work on bytes.
//! This module is the I/O layer between them and the disk: it reads the file and the siblings
//! the reader asks for (`<name>_onefiles`, the section files next to a `.onetoc2`), and writes
//! the folder the mapping describes with the storage writers: atomic page writes, attachments
//! through the attachment store, and the notebook and section settings files.

use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

use notecraft_markdown::TagSet;
use notecraft_onenote::{
    read_notebook, read_package, read_section, sniff, FileKind, Folder, ReadError, ReadErrorKind,
    ReadOptions,
};
use notecraft_onenote_import::{
    import_notebook, import_section, replace_tokens, ImportNode, ImportOptions, ImportPage,
    ImportSection, Imported, Summary,
};
use notecraft_storage::attachments::store_attachment_bytes;
use notecraft_storage::notebook_dir::derived_id;
use notecraft_storage::section_toml::SECTION_FILE_NAME;
use notecraft_storage::structure::{render_notebook_config, render_section_config, write_text};
use notecraft_storage::{
    write_page_text, NotebookConfig, PageListing, SectionConfig, SectionKind,
};

/// File extensions the import accepts, lowercase (`.onex` is not read, decision 3).
pub const ONENOTE_EXTENSIONS: [&str; 3] = ["one", "onetoc2", "onepkg"];

/// Most files listed in a notebook folder (the same cap as a package, decision 5).
const MAX_LISTED: usize = 10_000;
/// Deepest folder followed when listing.
const MAX_LIST_DEPTH: usize = 16;

/// Whether `path` names a file the import accepts by its extension.
pub fn is_onenote_file(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            ONENOTE_EXTENSIONS
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

/// Why an import failed. The message is plain text for the person.
#[derive(Debug)]
pub struct ImportError(pub String);

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ImportError {}

fn fail<T>(text: impl Into<String>) -> Result<T, ImportError> {
    Err(ImportError(text.into()))
}

/// The message for a file the reader refused.
fn read_failure(err: &ReadError) -> ImportError {
    match err.kind {
        ReadErrorKind::Encrypted => ImportError(
            "This section is password protected. Unlock it in OneNote (remove its password), then import it again. NoteCraft does not decrypt sections."
                .to_owned(),
        ),
        ReadErrorKind::NotARevisionStore => ImportError(format!(
            "This is not a OneNote file NoteCraft can read{}.",
            err.hint.map(|h| format!(" ({h})")).unwrap_or_default()
        )),
        _ => ImportError(format!("The OneNote file could not be read: {err}")),
    }
}

/// A folder on disk, as the reader sees it: files by relative path with `/` separators.
struct DiskFolder {
    root: PathBuf,
    max_file: usize,
}

impl DiskFolder {
    fn walk(&self, dir: &Path, rel: &str, depth: usize, out: &mut Vec<String>) {
        if depth > MAX_LIST_DEPTH || out.len() >= MAX_LISTED {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut names: Vec<(String, bool)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_str()?.to_owned();
                let is_dir = e.file_type().ok()?.is_dir();
                Some((name, is_dir))
            })
            .collect();
        names.sort();
        for (name, is_dir) in names {
            if out.len() >= MAX_LISTED {
                return;
            }
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if is_dir {
                self.walk(&dir.join(&name), &path, depth + 1, out);
            } else {
                out.push(path);
            }
        }
    }
}

/// A relative path that stays inside the folder: no `..`, no root, no drive.
fn safe_relative(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    p.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then(|| p.to_path_buf())
}

impl Folder for DiskFolder {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let full = self.root.join(safe_relative(path)?);
        let meta = fs::metadata(&full).ok()?;
        if !meta.is_file() || meta.len() > self.max_file as u64 {
            return None;
        }
        fs::read(full).ok()
    }

    fn list(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.walk(&self.root, "", 0, &mut out);
        out
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("OneNote notebook")
        .to_owned()
}

/// The name a notebook imported from `source` starts with: the file name without its
/// extension, or the folder name for a `.onetoc2` (OneNote names the folder after the
/// notebook).
pub fn suggested_name(source: &Path) -> String {
    let is_toc = source
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("onetoc2"));
    if is_toc {
        if let Some(name) = source
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
        {
            return name.to_owned();
        }
    }
    file_stem(source)
}

/// The folder to import into when the person chose `parent`: `parent/<name>`, with a number
/// added when that exists.
pub fn suggested_folder(parent: &Path, source: &Path) -> PathBuf {
    let name = notecraft_storage::paths::sanitize_file_name(&suggested_name(source));
    let mut folder = parent.join(&name);
    let mut n = 1usize;
    while folder.exists() && n < 10_000 {
        n += 1;
        folder = parent.join(format!("{name} {n}"));
    }
    folder
}

/// Read `source` and map it, without writing anything.
pub fn map_file(source: &Path, tags: &TagSet) -> Result<Imported, ImportError> {
    let opts = ReadOptions::default();
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_lowercase();
    if ext == "onex" {
        return fail(
            "NoteCraft does not read .onex files. Open the notebook in OneNote and save a copy as a .onepkg file, or import its .one and .onetoc2 files.",
        );
    }
    let meta = fs::metadata(source)
        .map_err(|_| ImportError(format!("The file was not found: {}", source.display())))?;
    if !meta.is_file() {
        return fail("That path is a folder; choose a .one, .onetoc2, or .onepkg file.");
    }
    let max = opts.limits.max_package.max(opts.limits.max_input);
    if meta.len() > max as u64 {
        return fail("That file is too large to import.");
    }
    let bytes = fs::read(source)
        .map_err(|err| ImportError(format!("The file could not be read: {err}")))?;
    let parent = source.parent().unwrap_or_else(|| Path::new("."));
    let name = suggested_name(source);
    let import_opts = |source_name: String, fallback: Option<String>| ImportOptions {
        notebook_name: name.clone(),
        source_name,
        tags: tags.clone(),
        fallback_section_name: fallback,
    };
    let source_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("the OneNote file")
        .to_owned();
    match sniff(&bytes) {
        FileKind::Section | FileKind::PackagedSection => {
            let onefiles = parent.join(format!("{}_onefiles", file_stem(source)));
            let max_file = opts.limits.max_input;
            let files = move |file: &str| -> Option<Vec<u8>> {
                let rel = safe_relative(file)?;
                let full = onefiles.join(rel);
                let meta = fs::metadata(&full).ok()?;
                (meta.is_file() && meta.len() <= max_file as u64)
                    .then(|| fs::read(full).ok())
                    .flatten()
            };
            let read = read_section(&bytes, &files, &opts).map_err(|e| read_failure(&e))?;
            Ok(import_section(
                &read.value,
                &read.warnings,
                import_opts(source_name, Some(file_stem(source))),
            ))
        }
        FileKind::TableOfContents | FileKind::PackagedTableOfContents => {
            let folder = DiskFolder {
                root: parent.to_path_buf(),
                max_file: opts.limits.max_input,
            };
            let read = read_notebook(&bytes, &folder, &opts).map_err(|e| read_failure(&e))?;
            Ok(import_notebook(
                &read.value,
                &read.warnings,
                import_opts(source_name, None),
            ))
        }
        FileKind::Cab => {
            let read = read_package(&bytes, &opts).map_err(|e| read_failure(&e))?;
            Ok(import_notebook(
                &read.value,
                &read.warnings,
                import_opts(source_name, None),
            ))
        }
        FileKind::Unknown => {
            let err = ReadError::new(ReadErrorKind::NotARevisionStore, 0, "file").with_hint(
                "it may be from an older OneNote version, or another kind of file; open it in OneNote and save it in the current format",
            );
            Err(read_failure(&err))
        }
    }
}

/// What a finished import wrote.
#[derive(Debug)]
pub struct Written {
    pub summary: Summary,
    pub tags: TagSet,
    pub custom_tags: Vec<String>,
    /// `Section/Page.md` of the report page, relative to the notebook folder.
    pub report_page: String,
    pub has_findings: bool,
    /// Attachments that could not be stored (the page keeps the link text).
    pub failed_attachments: usize,
}

/// Import `source` into the new folder `out`. The folder must not exist or must be empty.
pub fn import_to_folder(
    source: &Path,
    out: &Path,
    tags: &TagSet,
) -> Result<Written, ImportError> {
    if out.exists() {
        let empty = out.is_dir()
            && fs::read_dir(out)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false);
        if !empty {
            return fail(format!(
                "The folder {} already has files in it. Choose a new or empty folder for the converted notebook.",
                out.display()
            ));
        }
    } else if !out.parent().is_none_or(|p| p.as_os_str().is_empty() || p.is_dir()) {
        return fail(format!(
            "The folder for the converted notebook cannot be made because its parent folder was not found: {}",
            out.display()
        ));
    }
    let imported = map_file(source, tags)?;
    fs::create_dir_all(out)
        .map_err(|err| ImportError(format!("The notebook folder could not be made: {err}")))?;
    let mut failed = 0usize;
    let top: Vec<String> = imported.nodes.iter().map(|n| n.dir().to_owned()).collect();
    write_nodes(out, &imported.nodes, &mut failed)?;
    let config = NotebookConfig {
        id: Some(derived_id(out)),
        name: Some(imported.name.clone()),
        sections: top,
        ..NotebookConfig::default()
    };
    write_text(
        &out.join(".notecraft").join("notebook.toml"),
        Some(&render_notebook_config(&config)),
    )
    .map_err(|err| ImportError(err.to_string()))?;
    let report_page = match imported.nodes.first() {
        Some(ImportNode::Section(s)) => s
            .pages
            .first()
            .map(|p| format!("{}/{}", s.dir, p.file))
            .unwrap_or_default(),
        _ => String::new(),
    };
    Ok(Written {
        summary: imported.summary,
        tags: imported.tags,
        custom_tags: imported.custom_tags,
        report_page,
        has_findings: imported.has_findings,
        failed_attachments: failed,
    })
}

fn write_nodes(
    parent: &Path,
    nodes: &[ImportNode],
    failed: &mut usize,
) -> Result<(), ImportError> {
    let io = |what: &str, err: &dyn fmt::Display| ImportError(format!("{what}: {err}"));
    for node in nodes {
        match node {
            ImportNode::Group(g) => {
                let dir = parent.join(&g.dir);
                fs::create_dir_all(&dir).map_err(|e| io("a section group folder", &e))?;
                let config = SectionConfig {
                    kind: Some(SectionKind::Group),
                    sections: g.children.iter().map(|c| c.dir().to_owned()).collect(),
                    ..SectionConfig::default()
                };
                write_text(
                    &dir.join(SECTION_FILE_NAME),
                    Some(&render_section_config(&config)),
                )
                .map_err(|e| ImportError(e.to_string()))?;
                write_nodes(&dir, &g.children, failed)?;
            }
            ImportNode::Section(s) => write_section(parent, s, failed)?,
        }
    }
    Ok(())
}

fn write_section(
    parent: &Path,
    section: &ImportSection,
    failed: &mut usize,
) -> Result<(), ImportError> {
    let dir = parent.join(&section.dir);
    fs::create_dir_all(&dir)
        .map_err(|e| ImportError(format!("a section folder could not be made: {e}")))?;
    for page in &section.pages {
        write_page(&dir, page, failed)?;
    }
    let config = SectionConfig {
        kind: Some(SectionKind::Section),
        color: section.color,
        pages: section
            .pages
            .iter()
            .map(|p| PageListing {
                file: p.file.clone(),
                level: p.level,
                collapsed: false,
            })
            .collect(),
        ..SectionConfig::default()
    };
    write_text(
        &dir.join(SECTION_FILE_NAME),
        Some(&render_section_config(&config)),
    )
    .map_err(|e| ImportError(e.to_string()))
}

fn write_page(dir: &Path, page: &ImportPage, failed: &mut usize) -> Result<(), ImportError> {
    let mut links: Vec<(String, String)> = Vec::new();
    for a in &page.attachments {
        match store_attachment_bytes(dir, &a.name, &a.data) {
            Ok(stored) => links.push((a.token.clone(), stored.link)),
            Err(err) => {
                tracing::warn!(name = %a.name, "attachment not stored: {err}");
                *failed += 1;
            }
        }
    }
    let text = replace_tokens(&page.text, &|token| {
        links
            .iter()
            .find(|(t, _)| t == token)
            .map(|(_, link)| link.clone())
            .or_else(|| Some(String::new()))
    });
    write_page_text(&dir.join(&page.file), &text)
        .map_err(|e| ImportError(format!("the page {} could not be written: {e}", page.title)))?;
    Ok(())
}
