//! `file.export_markdown` and `file.save_as_markdown`: a page, a section, or a notebook written
//! as Markdown (PR 3.21 step e, docs/onenote-write.md section 26, docs/markdown.md section 12).
//!
//! The source can be a notebook stored in OneNote format or a Markdown notebook. An export is a
//! copy: the notebook shown is not changed. Save As Markdown writes the same notebook folder
//! and then shows it in place of the notebook it came from; the original stays on disk.
//!
//! - From OneNote format the files are read through the reader and the import mapping
//!   (`notecraft-onenote-import`), the same path `notebook.convert` takes to Markdown, so text
//!   formatting, lists, tables, pictures, attached files, links as `[[...]]`, note tags,
//!   equations as LaTeX, ink and shapes (in the `.notecraft` page form), page color, rule lines,
//!   footnotes, and thematic breaks come back as they were typed. What has no Markdown form is
//!   returned as a report (`report` lines in the result, `report` for a text file), so the
//!   export never loses something quietly.
//! - From a Markdown notebook the files are copied (the export is a copy through the same
//!   path), with the attachments a page needs.
//!
//! What each scope writes at `path`:
//!
//! | Scope | `path` | What is written |
//! |---|---|---|
//! | `page` | a file (`.md`, or `.notecraft` when the page has ink or shapes) | one page; with attachments, a folder named like the file without its extension holds the page and `attachments/` |
//! | `section` | a new or empty folder | the section folder: `.section.toml`, pages, `attachments/` |
//! | `notebook` | a new or empty folder | a Markdown notebook folder with its `.notecraft/notebook.toml`; section groups are folders |

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::export::{bad_for, string_arg};
use super::file::register_notebook;
use super::onenote_format::{check_new_folder, copy_tree, current, settle};
use super::{ids, CommandError, CommandId, CommandOutput, Map, Value};
use crate::onenote_import::{map_file_with, write_nodes, write_page, write_section_dir};
use crate::onenote_store::find_toc;
use crate::open::open_folder_for_navigation;
use crate::session::Session;
use notecraft_markdown::TagSet;
use notecraft_onenote_import::{ImportNode, ImportPage, ImportSection, Imported, REPORT_NAME};
use notecraft_storage::attachments::decode_link_path;
use notecraft_storage::notebook_dir::derived_id;
use notecraft_storage::structure::{render_notebook_config, write_text};
use notecraft_storage::NotebookConfig;

/// Most lines the result and the report file carry.
const MAX_REPORT_LINES: usize = 300;
/// Most attachment references read from one page.
const MAX_REFERENCES: usize = 10_000;
/// Most files counted in an output folder.
const MAX_COUNTED: usize = 100_000;

/// What an export covers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Page,
    Section,
    Notebook,
}

impl Scope {
    pub fn from_id(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "page" => Some(Self::Page),
            "section" => Some(Self::Section),
            "notebook" => Some(Self::Notebook),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Section => "section",
            Self::Notebook => "notebook",
        }
    }
}

/// The notebook an export reads from.
struct Book {
    root: PathBuf,
    onenote: bool,
    name: String,
    color: u32,
    sections: usize,
    pages: usize,
}

/// What one export wrote.
struct Outcome {
    path: PathBuf,
    folder: bool,
    sections: usize,
    pages: usize,
    lines: Vec<String>,
}

fn path_arg<'a>(
    id: CommandId,
    args: &'a Map<String, Value>,
    what: &str,
) -> Result<&'a str, CommandError> {
    let path = string_arg(args, id, "path")?.ok_or_else(|| {
        bad_for(
            id,
            format!("path is required; the app asks where to put the {what} when it is omitted"),
        )
    })?;
    let path = path.trim();
    if path.is_empty() || path.len() > 4096 || path.chars().any(char::is_control) {
        return Err(bad_for(
            id,
            "path must be 1 to 4096 characters with no control characters",
        ));
    }
    Ok(path)
}

/// The notebook, and the one section or page, an export reads.
fn book_of(session: &Session, id: CommandId, wanted: Option<&str>) -> Result<Book, CommandError> {
    let nb = match wanted {
        Some(nb) => nb.to_owned(),
        None => session
            .current_notebook()
            .map(|n| n.id.clone())
            .ok_or_else(|| bad_for(id, "There is no notebook open."))?,
    };
    let notebook = session
        .notebooks()
        .iter()
        .find(|n| n.id == nb)
        .ok_or_else(|| bad_for(id, "That notebook is not open."))?;
    let root = session
        .notebook_root(&nb)
        .map(Path::to_path_buf)
        .ok_or_else(|| bad_for(id, "This notebook has no folder on disk to export."))?;
    let sections = notebook.all_sections();
    Ok(Book {
        onenote: session.is_onenote_notebook(&nb),
        root,
        name: notebook.name.clone(),
        color: notebook.color,
        sections: sections.len(),
        pages: sections.iter().map(|s| s.pages.len()).sum(),
    })
}

/// The section named by `wanted` (an id, or a path from the notebook folder), else the section
/// shown. Returns its notebook id and its id.
fn find_section(
    session: &Session,
    id: CommandId,
    wanted: Option<&str>,
) -> Result<(String, String), CommandError> {
    let Some(text) = wanted.map(str::trim).filter(|t| !t.is_empty()) else {
        let sel = session.selection();
        return match (&sel.notebook, &sel.section) {
            (Some(nb), Some(section)) => Ok((nb.clone(), section.clone())),
            _ => Err(bad_for(id, "There is no section shown. Pass section.")),
        };
    };
    let rel = text.trim_matches('/');
    // The notebook shown first, so a path means the section of that notebook.
    let mut order: Vec<&notecraft_model::Notebook> = session.notebooks().iter().collect();
    let shown = session.selection().notebook.clone();
    order.sort_by_key(|n| Some(&n.id) != shown.as_ref());
    for nb in order {
        for candidate in [text.to_owned(), format!("{}/{rel}", nb.id)] {
            if nb.section(&candidate).is_some() {
                return Ok((nb.id.clone(), candidate));
            }
        }
        // A section name, when only one section has it.
        let named: Vec<_> = nb
            .all_sections()
            .into_iter()
            .filter(|s| s.name == text)
            .collect();
        if let [only] = named.as_slice() {
            return Ok((nb.id.clone(), only.id.clone()));
        }
    }
    Err(bad_for(id, format!("There is no section {text}.")))
}

/// The page named by `wanted` (an id, or a path from the notebook folder), else the page
/// shown. Returns its notebook id and its id.
fn find_page(
    session: &Session,
    id: CommandId,
    wanted: Option<&str>,
) -> Result<(String, String), CommandError> {
    let Some(text) = wanted.map(str::trim).filter(|t| !t.is_empty()) else {
        let sel = session.selection();
        return match (&sel.notebook, &sel.page) {
            (Some(nb), Some(page)) => Ok((nb.clone(), page.clone())),
            _ => Err(bad_for(id, "There is no page shown. Pass page.")),
        };
    };
    let rel = text.trim_matches('/');
    let mut order: Vec<&notecraft_model::Notebook> = session.notebooks().iter().collect();
    let shown = session.selection().notebook.clone();
    order.sort_by_key(|n| Some(&n.id) != shown.as_ref());
    for nb in order {
        for candidate in [text.to_owned(), format!("{}/{rel}", nb.id)] {
            if nb.section_of_page(&candidate).is_some() {
                return Ok((nb.id.clone(), candidate));
            }
        }
    }
    Err(bad_for(id, format!("There is no page {text}.")))
}

/// `id` without the leading `<notebook id>/`.
fn rel_of<'a>(notebook: &str, id: &'a str) -> &'a str {
    id.strip_prefix(notebook)
        .and_then(|r| r.strip_prefix('/'))
        .unwrap_or(id)
}

/// A relative path that stays inside the notebook folder.
fn safe_rel(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    p.components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
        .then(|| p.to_path_buf())
}

/// Whether `inner` is `outer` or inside it, comparing real paths where they exist.
fn is_inside(inner: &Path, outer: &Path) -> bool {
    let real = |p: &Path| -> PathBuf {
        let absolute = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        match (absolute.parent(), absolute.file_name()) {
            (Some(parent), Some(name)) => parent
                .canonicalize()
                .map_or_else(|_| absolute.clone(), |parent| parent.join(name)),
            _ => absolute,
        }
    };
    real(inner).starts_with(real(outer))
}

fn io_err(id: CommandId, what: &str, err: impl std::fmt::Display) -> CommandError {
    bad_for(id, format!("{what}: {err}"))
}

// ---------------------------------------------------------------------------------------
// The report.

/// Pages of `nodes` that are `.notecraft` pages (ink, shapes, positions, or a page style in
/// the canvas block).
fn canvas_pages(nodes: &[ImportNode]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            ImportNode::Group(g) => canvas_pages(&g.children),
            ImportNode::Section(s) => s
                .pages
                .iter()
                .filter(|p| p.file.to_ascii_lowercase().ends_with(".notecraft"))
                .count(),
        })
        .sum()
}

/// The lines of the import report page as `heading: item`, skipping the table and the
/// standing notes (the export report has its own).
fn findings_of(report_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut heading: Option<&str> = None;
    for line in report_text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            heading = Some(h.trim()).filter(|h| *h != "Never imported");
        } else if let (Some(h), Some(item)) = (heading, line.strip_prefix("- ")) {
            out.push(format!("{h}: {}", item.trim()));
        }
    }
    out
}

/// What has no Markdown form, for the notebook the pages came from: the findings of the
/// reader and the mapping, and the standing notes. `nodes` are the pages written.
///
/// With `only_page` (a page export), only the findings that name that page are kept.
fn onenote_report(
    report_text: &str,
    nodes: &[ImportNode],
    failed: &[String],
    only_page: Option<&str>,
) -> Vec<String> {
    let mut lines = findings_of(report_text);
    if let Some(title) = only_page {
        lines.retain(|l| l.contains(title));
    }
    let canvas = canvas_pages(nodes);
    if canvas > 0 {
        lines.push(format!(
            "{canvas} page(s) are .notecraft pages: the place of their text boxes, and any ink and shapes, are in a canvas block that only NoteCraft reads. Other Markdown editors show the text without them."
        ));
    }
    for name in failed {
        lines.push(format!("The attachment {name} could not be stored."));
    }
    lines.push(
        "OneNote page versions, OneNote's own Recycle Bin, and NoteCraft page history are not written to Markdown."
            .to_owned(),
    );
    lines
}

/// Read the OneNote file `path` through the mapping. The "Import report" section is taken out
/// of the nodes; its text is returned.
fn map_onenote(
    id: CommandId,
    path: &Path,
    tags: &TagSet,
) -> Result<(Imported, String), CommandError> {
    let mut imported = map_file_with(path, tags, true).map_err(|e| bad_for(id, e.to_string()))?;
    let at = imported
        .nodes
        .iter()
        .position(|n| matches!(n, ImportNode::Section(s) if s.name == REPORT_NAME));
    let text = at
        .map(|at| imported.nodes.remove(at))
        .and_then(|node| match node {
            ImportNode::Section(s) => s.pages.into_iter().next().map(|p| p.text),
            ImportNode::Group(_) => None,
        })
        .unwrap_or_default();
    Ok((imported, text))
}

// ---------------------------------------------------------------------------------------
// Writing.

fn write_notebook_config(
    dir: &Path,
    name: &str,
    color: Option<u32>,
    top: Vec<String>,
) -> Result<(), String> {
    let config = NotebookConfig {
        id: Some(derived_id(dir)),
        name: Some(name.to_owned()),
        color,
        sections: top,
        ..NotebookConfig::default()
    };
    write_text(
        &dir.join(".notecraft").join("notebook.toml"),
        Some(&render_notebook_config(&config)),
    )
    .map_err(|err| err.to_string())
}

/// Give a copied Markdown notebook folder its own id (the copy and the original may both be
/// open), keeping the rest of its settings.
fn adopt_markdown_copy(dir: &Path, name: &str, color: u32) -> Result<(), String> {
    let path = dir.join(".notecraft").join("notebook.toml");
    let mut config = fs::read_to_string(&path)
        .ok()
        .and_then(|text| NotebookConfig::parse(&text))
        .unwrap_or_else(|| NotebookConfig {
            name: Some(name.to_owned()),
            color: Some(color),
            ..NotebookConfig::default()
        });
    config.id = Some(derived_id(dir));
    write_text(&path, Some(&render_notebook_config(&config))).map_err(|err| err.to_string())
}

fn export_onenote_notebook(
    session: &Session,
    id: CommandId,
    book: &Book,
    out: &Path,
) -> Result<Outcome, CommandError> {
    let toc = find_toc(&book.root)
        .ok_or_else(|| bad_for(id, "The notebook has no table of contents file to read."))?;
    let (imported, report_text) = map_onenote(id, &toc, session.tags())?;
    fs::create_dir_all(out).map_err(|e| io_err(id, "The folder could not be made", e))?;
    let mut failed: Vec<String> = Vec::new();
    write_nodes(out, &imported.nodes, &mut failed).map_err(|e| bad_for(id, e.to_string()))?;
    let top = imported.nodes.iter().map(|n| n.dir().to_owned()).collect();
    write_notebook_config(out, &book.name, Some(book.color), top)
        .map_err(|e| io_err(id, "The notebook settings could not be saved", e))?;
    Ok(Outcome {
        path: out.to_path_buf(),
        folder: true,
        sections: imported.summary.sections,
        pages: imported.summary.pages,
        lines: onenote_report(&report_text, &imported.nodes, &failed, None),
    })
}

/// The first section the mapping produced for a `.one` file.
fn first_section(imported: &Imported) -> Option<&ImportSection> {
    imported.nodes.iter().find_map(|n| match n {
        ImportNode::Section(s) => Some(s),
        ImportNode::Group(_) => None,
    })
}

fn export_onenote_section(
    session: &Session,
    id: CommandId,
    file: &Path,
    out: &Path,
) -> Result<Outcome, CommandError> {
    let (imported, report_text) = map_onenote(id, file, session.tags())?;
    let section = first_section(&imported)
        .ok_or_else(|| bad_for(id, "The section file has no pages NoteCraft can show."))?;
    let mut failed: Vec<String> = Vec::new();
    write_section_dir(out, section, &mut failed).map_err(|e| bad_for(id, e.to_string()))?;
    Ok(Outcome {
        path: out.to_path_buf(),
        folder: true,
        sections: 1,
        pages: section.pages.len(),
        lines: onenote_report(&report_text, &imported.nodes, &failed, None),
    })
}

/// Where a page goes: the file, and the folder that holds it (with `attachments/` when the
/// page has files). A page with files gets a folder named like the file without its extension.
fn page_target(path: &Path, ext: &str, has_files: bool) -> (PathBuf, String) {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Page")
        .to_owned();
    let file = format!("{stem}.{ext}");
    if has_files {
        let dir = path.with_file_name(&stem);
        (dir, file)
    } else {
        (
            path.parent()
                .map(Path::to_path_buf)
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| PathBuf::from(".")),
            file,
        )
    }
}

fn export_onenote_page(
    session: &Session,
    id: CommandId,
    file: &Path,
    guid: Option<&str>,
    index: usize,
    out: &Path,
) -> Result<Outcome, CommandError> {
    let (imported, report_text) = map_onenote(id, file, session.tags())?;
    let section = first_section(&imported)
        .ok_or_else(|| bad_for(id, "The section file has no pages NoteCraft can show."))?;
    let page: &ImportPage = guid
        .and_then(|g| section.pages.iter().find(|p| p.guid.as_deref() == Some(g)))
        .or_else(|| section.pages.get(index))
        .ok_or_else(|| bad_for(id, "The page was not found in its section file."))?;
    let (ext, plain) = page_form(&page.file, &page.text);
    let (dir, name) = page_target(out, &ext, !page.attachments.is_empty());
    if !page.attachments.is_empty() {
        check_new_folder(id, &dir)?;
        fs::create_dir_all(&dir).map_err(|e| io_err(id, "The folder could not be made", e))?;
    }
    let mut one = page.clone();
    one.file = name.clone();
    if plain {
        one.text = plain_markdown(&page.text);
    }
    let mut failed: Vec<String> = Vec::new();
    write_page(&dir, &one, &mut failed).map_err(|e| bad_for(id, e.to_string()))?;
    let one_node = [ImportNode::Section(ImportSection {
        dir: String::new(),
        name: section.name.clone(),
        color: None,
        guid: None,
        pages: vec![one.clone()],
    })];
    let mut lines = onenote_report(&report_text, &one_node, &failed, Some(&page.title));
    if plain {
        // The `.notecraft` count line does not apply to a `.md` page.
        lines.retain(|l| !l.contains("canvas block (.notecraft pages)"));
        lines.insert(0, PLAIN_PAGE_LINE.to_owned());
    }
    Ok(Outcome {
        path: if page.attachments.is_empty() {
            dir.join(&name)
        } else {
            dir
        },
        folder: !page.attachments.is_empty(),
        sections: 1,
        pages: 1,
        lines,
    })
}

/// The report line for a `.notecraft` page written as a plain `.md` page.
const PLAIN_PAGE_LINE: &str = "The place of each text box on the page is not kept in a .md page. A page with ink or shapes is written as a .notecraft page, which keeps them.";

/// The extension a page is exported with, and whether its text must be made plain. Only ink
/// or shapes keep a page in the `.notecraft` form: text boxes at positions (the default
/// single text box included), pictures, files, tags, lists, and tables all have a Markdown
/// form, so such a page is a plain `.md` file with no container markers and no canvas block
/// (the layout is not kept, and the report says so).
fn page_form(file: &str, text: &str) -> (String, bool) {
    let ext = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("md");
    if !ext.eq_ignore_ascii_case("notecraft") {
        return (ext.to_owned(), false);
    }
    let canvas = notecraft_storage::read_canvas(text);
    // A canvas block that does not read might hold ink: the page is kept as it is.
    if canvas.problem.is_none() && canvas.strokes.is_empty() && canvas.shapes.is_empty() {
        ("md".to_owned(), true)
    } else {
        ("notecraft".to_owned(), false)
    }
}

/// The page text as plain Markdown: no container markers and no canvas block.
fn plain_markdown(text: &str) -> String {
    let block_start =
        notecraft_storage::find_canvas_block(text).map_or(text.len(), |block| block.block.start);
    let edits = notecraft_markdown::remove_container_markers(text, block_start);
    let marked = notecraft_markdown::apply_edits(text, &edits).unwrap_or_else(|_| text.to_owned());
    notecraft_storage::strip_canvas_block(&marked)
}

/// The files a page text refers to under `attachments/`, as plain names.
fn referenced_attachments(text: &str) -> Vec<String> {
    const DIR: &str = "attachments/";
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(DIR) {
        let Some(after) = rest.get(at + DIR.len()..) else {
            break;
        };
        let end = after
            .find(|c: char| {
                matches!(
                    c,
                    ')' | '"' | '\'' | '<' | '>' | '\n' | '\r' | ' ' | '`' | '\\' | '#'
                )
            })
            .unwrap_or(after.len());
        let name = decode_link_path(after.get(..end).unwrap_or_default());
        if !name.is_empty()
            && !name.contains(['/', '\\'])
            && name != ".."
            && !out.contains(&name)
            && out.len() < MAX_REFERENCES
        {
            out.push(name);
        }
        rest = after.get(end..).unwrap_or_default();
    }
    out
}

fn export_markdown_page(id: CommandId, file: &Path, out: &Path) -> Result<Outcome, CommandError> {
    let mut bytes = fs::read(file).map_err(|e| io_err(id, "The page could not be read", e))?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    let (ext, plain) = page_form(&file.to_string_lossy(), &text);
    if plain {
        text = plain_markdown(&text);
        bytes = text.clone().into_bytes();
    }
    let section_dir = file.parent().unwrap_or_else(|| Path::new("."));
    let wanted: Vec<(String, PathBuf)> = referenced_attachments(&text)
        .into_iter()
        .map(|name| {
            let from = section_dir.join("attachments").join(&name);
            (name, from)
        })
        .collect();
    let mut lines = Vec::new();
    let present: Vec<&(String, PathBuf)> = wanted
        .iter()
        .filter(|(name, from)| {
            let ok = from.is_file();
            if !ok {
                lines.push(format!(
                    "The attachment {name} is not in the notebook, so it was not copied."
                ));
            }
            ok
        })
        .collect();
    if plain {
        lines.insert(0, PLAIN_PAGE_LINE.to_owned());
    }
    let (dir, name) = page_target(out, &ext, !present.is_empty());
    if !present.is_empty() {
        check_new_folder(id, &dir)?;
        fs::create_dir_all(dir.join("attachments"))
            .map_err(|e| io_err(id, "The folder could not be made", e))?;
        for (name, from) in present.iter().map(|p| (&p.0, &p.1)) {
            fs::copy(from, dir.join("attachments").join(name))
                .map_err(|e| io_err(id, "An attachment could not be copied", e))?;
        }
    }
    craft_atomic::atomic_write(&dir.join(&name), &bytes)
        .map_err(|e| io_err(id, "The page could not be saved", e))?;
    Ok(Outcome {
        path: if present.is_empty() {
            dir.join(&name)
        } else {
            dir
        },
        folder: !present.is_empty(),
        sections: 1,
        pages: 1,
        lines,
    })
}

fn export_markdown_section(
    id: CommandId,
    dir: &Path,
    out: &Path,
    pages: usize,
) -> Result<Outcome, CommandError> {
    copy_tree(dir, out, false).map_err(|e| io_err(id, "The section could not be copied", e))?;
    Ok(Outcome {
        path: out.to_path_buf(),
        folder: true,
        sections: 1,
        pages,
        lines: Vec::new(),
    })
}

fn export_markdown_notebook(
    id: CommandId,
    book: &Book,
    out: &Path,
) -> Result<Outcome, CommandError> {
    copy_tree(&book.root, out, true)
        .map_err(|e| io_err(id, "The notebook could not be copied", e))?;
    adopt_markdown_copy(out, &book.name, book.color)
        .map_err(|e| io_err(id, "The notebook settings could not be saved", e))?;
    Ok(Outcome {
        path: out.to_path_buf(),
        folder: true,
        sections: book.sections,
        pages: book.pages,
        lines: Vec::new(),
    })
}

/// Files under `dir`, for the result (bounded).
fn count_files(dir: &Path) -> usize {
    let mut count = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        let Ok(read) = fs::read_dir(&next) else {
            continue;
        };
        for entry in read.flatten() {
            if count >= MAX_COUNTED {
                return count;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() => stack.push(entry.path()),
                Ok(t) if t.is_file() => count += 1,
                _ => {}
            }
        }
    }
    count
}

// ---------------------------------------------------------------------------------------
// The commands.

/// Write `scope` of the notebook the arguments name to `path`. The notebook is at rest (saved)
/// when this runs.
fn run_export(
    session: &Session,
    id: CommandId,
    scope: Scope,
    args: &Map<String, Value>,
    path: &str,
) -> Result<Outcome, CommandError> {
    let out = Path::new(path);
    match scope {
        Scope::Notebook => {
            let book = book_of(session, id, None)?;
            check_new_folder(id, out)?;
            if is_inside(out, &book.root) {
                return Err(bad_for(
                    id,
                    "The folder is inside the notebook. Choose a folder outside it.",
                ));
            }
            if book.onenote {
                export_onenote_notebook(session, id, &book, out)
            } else {
                export_markdown_notebook(id, &book, out)
            }
        }
        Scope::Section => {
            let (nb, section_id) = find_section(session, id, string_arg(args, id, "section")?)?;
            let book = book_of(session, id, Some(&nb))?;
            check_new_folder(id, out)?;
            if is_inside(out, &book.root) {
                return Err(bad_for(
                    id,
                    "The folder is inside the notebook. Choose a folder outside it.",
                ));
            }
            if book.onenote {
                let file = session
                    .onenote_book(&nb)
                    .and_then(|b| b.section(&section_id))
                    .map(|s| book.root.join(&s.file))
                    .ok_or_else(|| bad_for(id, "That section has no file."))?;
                export_onenote_section(session, id, &file, out)
            } else {
                let rel = rel_of(&nb, &section_id);
                let dir = safe_rel(rel)
                    .map(|r| book.root.join(r))
                    .filter(|d| d.is_dir())
                    .ok_or_else(|| bad_for(id, "That section has no folder on disk."))?;
                let pages = session
                    .notebooks()
                    .iter()
                    .find(|n| n.id == nb)
                    .and_then(|n| n.section(&section_id))
                    .map_or(0, |s| s.pages.len());
                export_markdown_section(id, &dir, out, pages)
            }
        }
        Scope::Page => {
            let (nb, page_id) = find_page(session, id, string_arg(args, id, "page")?)?;
            let book = book_of(session, id, Some(&nb))?;
            let parent_ok = out
                .parent()
                .is_none_or(|p| p.as_os_str().is_empty() || p.is_dir());
            if !parent_ok {
                return Err(bad_for(
                    id,
                    "The folder for the page was not found. Choose a folder that exists.",
                ));
            }
            if out.is_dir() {
                return Err(bad_for(id, "That path is a folder; choose a file name."));
            }
            if book.onenote {
                let one = session
                    .onenote_book(&nb)
                    .ok_or_else(|| bad_for(id, "The notebook is not open."))?;
                let section = one
                    .section_of_page(&page_id)
                    .ok_or_else(|| bad_for(id, "That page is not in a section file."))?;
                let at = section.pages.iter().position(|p| p.id == page_id);
                let guid = at
                    .and_then(|i| section.pages.get(i))
                    .and_then(|p| p.guid.clone());
                export_onenote_page(
                    session,
                    id,
                    &book.root.join(&section.file),
                    guid.as_deref(),
                    at.unwrap_or(0),
                    out,
                )
            } else {
                let file = safe_rel(rel_of(&nb, &page_id))
                    .map(|r| book.root.join(r))
                    .filter(|f| f.is_file())
                    .ok_or_else(|| bad_for(id, "That page has no file on disk."))?;
                export_markdown_page(id, &file, out)
            }
        }
    }
}

fn write_report_file(
    id: CommandId,
    args: &Map<String, Value>,
    lines: &[String],
) -> Result<Option<String>, CommandError> {
    let Some(path) = string_arg(args, id, "report")? else {
        return Ok(None);
    };
    let text = if lines.is_empty() {
        "Nothing was left out.\n".to_owned()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    craft_atomic::atomic_write(Path::new(path), text.as_bytes())
        .map_err(|err| bad_for(id, format!("the report could not be saved: {err}")))?;
    Ok(Some(path.to_owned()))
}

fn result_value(scope: Scope, onenote_source: bool, done: &Outcome, extra: Value) -> Value {
    let mut lines = done.lines.clone();
    if lines.len() > MAX_REPORT_LINES {
        let more = lines.len() - MAX_REPORT_LINES;
        lines.truncate(MAX_REPORT_LINES);
        lines.push(format!("... and {more} more lines."));
    }
    let mut value = json!({
        "path": done.path.to_string_lossy(),
        "scope": scope.id(),
        "format": "markdown",
        "source": if onenote_source { "onenote" } else { "markdown" },
        "folder": done.folder,
        "sections": done.sections,
        "pages": done.pages,
        "files": if done.folder { count_files(&done.path) } else { 1 },
        "findings": done.lines.len(),
        "report": lines,
    });
    if let (Some(map), Some(more)) = (value.as_object_mut(), extra.as_object()) {
        for (k, v) in more {
            map.insert(k.clone(), v.clone());
        }
    }
    value
}

/// `file.export_markdown { scope?, path, page?, section?, report? }`.
pub(super) fn export_markdown(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_EXPORT_MARKDOWN;
    let scope = match string_arg(args, id, "scope")? {
        None => Scope::Page,
        Some(text) => Scope::from_id(text)
            .ok_or_else(|| bad_for(id, "scope must be page, section, or notebook"))?,
    };
    let path = path_arg(
        id,
        args,
        match scope {
            Scope::Page => "page",
            Scope::Section => "section folder",
            Scope::Notebook => "notebook folder",
        },
    )?
    .to_owned();
    // The files are read as they are on disk: save what is open first.
    settle(session, id)?;
    let done = run_export(session, id, scope, args, &path)?;
    let report = write_report_file(id, args, &done.lines)?;
    let onenote = {
        let nb = match scope {
            Scope::Notebook => session.current_notebook().map(|n| n.id.clone()),
            Scope::Section => find_section(session, id, string_arg(args, id, "section")?)
                .ok()
                .map(|(nb, _)| nb),
            Scope::Page => find_page(session, id, string_arg(args, id, "page")?)
                .ok()
                .map(|(nb, _)| nb),
        };
        nb.is_some_and(|nb| session.is_onenote_notebook(&nb))
    };
    tracing::info!(scope = scope.id(), pages = done.pages, "exported Markdown");
    Ok(CommandOutput {
        value: result_value(scope, onenote, &done, json!({ "report_path": report })),
    })
}

/// `file.save_as_markdown { path, report? }`: write the notebook shown as a Markdown notebook
/// at `path` (a new or empty folder), then show it in place of the notebook it came from. The
/// original notebook stays where it is.
pub(super) fn save_as_markdown(
    session: &mut Session,
    args: &Map<String, Value>,
) -> Result<CommandOutput, CommandError> {
    let id = ids::FILE_SAVE_AS_MARKDOWN;
    let path = path_arg(id, args, "notebook folder")?.to_owned();
    let (nb, _) = current(session, id)?;
    let onenote = session.is_onenote_notebook(&nb);
    settle(session, id)?;
    let done = run_export(session, id, Scope::Notebook, args, &path)?;
    let report = write_report_file(id, args, &done.lines)?;
    let out = done.path.clone();
    // Read the new folder first; the original stays shown when that fails.
    let nav = open_folder_for_navigation(&out).map_err(|err| {
        bad_for(
            id,
            format!(
                "The notebook was written to {} but could not be opened: {err}",
                out.display()
            ),
        )
    })?;
    let new_id = nav.opened.notebook.id.clone();
    let index = session
        .notebooks()
        .iter()
        .position(|n| n.id == nb)
        .unwrap_or(0);
    session
        .unlist_notebook(&nb, index)
        .map_err(|err| bad_for(id, err))?;
    let warnings = register_notebook(session, &out, nav);
    if let Some(item) =
        crate::recent::RecentItem::new(crate::recent::RecentKind::Notebook, &out.to_string_lossy())
    {
        session.recents_mut().push(item);
    }
    session.mark_changed();
    tracing::info!(
        pages = done.pages,
        "saved the notebook as Markdown and opened it"
    );
    Ok(CommandOutput {
        value: result_value(
            Scope::Notebook,
            onenote,
            &done,
            json!({
                "report_path": report,
                "opened": true,
                "notebook": new_id,
                "original": nb,
                "warnings": warnings,
            }),
        ),
    })
}
