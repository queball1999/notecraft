//! File operations behind the structure changes of a notebook stored in OneNote format
//! (docs/onenote-write.md section 12): new sections, renamed and moved files, the tables of
//! contents of the notebook folder and of each section group folder, and the notebook's
//! Recycle Bin.
//!
//! Nothing here knows the session. The functions take the notebook folder and plain values,
//! write every file through craft-atomic, and order their steps so that a crash between two of
//! them leaves a notebook that still opens with every page in it: a file is written before the
//! table of contents names it, and a file is removed only after the copy that replaces it is
//! on disk. (A section file that no table of contents lists is added at the end when the
//! notebook is read, and an entry whose file is missing is a skipped section; neither loses a
//! page.)
//!
//! The Recycle Bin is NoteCraft's own, in `.notecraft/trash` (`notecraft_storage::trash`): a
//! deleted page is kept as a one page `.one` file, a deleted section as its `.one` file in a
//! folder, a deleted group as its folder. OneNote's own recycle bin is not used: no file the
//! maintainer observed shows how it is laid out (docs/onenote-write.md section 12.4).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use notecraft_onenote::guid::Guid;
use notecraft_onenote::tree::{Page, Rgb, Section, Toc, TocSection};
use notecraft_onenote::write::carry::source_spaces;
use notecraft_onenote::write::emit::{write_section, write_section_with, PageSource};
use notecraft_onenote::write::ids::IdSource;
use notecraft_onenote::write::strict;
use notecraft_onenote::write::toc::write_toc;
use notecraft_onenote::{read_section, read_toc, ReadOptions};
use notecraft_onenote_export::{export_page, ExportPage, ExportReport, NoMedia};
use notecraft_storage::paths::{sanitize_file_name, unique_file_name};
use notecraft_storage::structure::render_trash_note;

use crate::onenote_export::write_options;
use crate::onenote_store::{
    find_toc, hash_bytes, keep_copy, read_options_files, unix_seconds, Incoming, OneSection,
    TOC_NAME,
};

/// Most files listed when a free name is chosen.
const MAX_NAMES: usize = 10_000;

fn seed() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    nanos
        ^ COUNTER
            .fetch_add(0x9E37_79B9, Ordering::Relaxed)
            .rotate_left(17)
}

/// A new GUID (not secret, only unique in the notebook).
pub fn new_guid() -> Guid {
    IdSource::new(seed()).guid()
}

fn rgb(c: u32) -> Rgb {
    Rgb(
        ((c >> 16) & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        (c & 0xFF) as u8,
    )
}

/// Write `bytes` to `path` through craft-atomic, making the folder first.
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("{} cannot be made: {e}", parent.display()))?;
    }
    craft_atomic::atomic_write(path, bytes).map_err(|e| {
        format!(
            "{} cannot be written: {e}. If OneNote has the notebook open, close it there or switch the notebook to Markdown.",
            path.display()
        )
    })
}

/// The names in `dir` (files and folders), for choosing a free one.
pub fn names_in(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .map(|read| {
            read.flatten()
                .take(MAX_NAMES)
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// A free `<name>.one` in `dir`, and the stem it uses. The name `except` (a file that is about
/// to be renamed or moved away) does not count as taken.
pub fn free_section_file(dir: &Path, name: &str, except: Option<&str>) -> (String, String) {
    let taken: Vec<String> = names_in(dir)
        .into_iter()
        .filter(|n| !except.is_some_and(|e| e.eq_ignore_ascii_case(n)))
        .collect();
    let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
    let stem = sanitize_file_name(name);
    let file = unique_file_name(&stem, "one", &refs);
    let used = file.strip_suffix(".one").unwrap_or(&file).to_owned();
    (file, used)
}

/// A free folder name `name`, `name 2`, ... in `dir`.
pub fn free_folder(dir: &Path, name: &str) -> String {
    let taken = names_in(dir);
    let stem = sanitize_file_name(name);
    let is_taken = |n: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if !is_taken(&stem) {
        return stem;
    }
    for n in 2..=taken.len().saturating_add(3) {
        let candidate = format!("{stem} {n}");
        if !is_taken(&candidate) {
            return candidate;
        }
    }
    format!("{stem} {}", taken.len().saturating_add(4))
}

// ---------------------------------------------------------------------------------------
// Tables of contents.

/// One entry of a table of contents, in the order the notebook shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocEntry {
    /// The section file name (`Work.one`) or the group folder name.
    pub file_name: String,
    /// The section's file GUID; `None` keeps the GUID the old entry had, or makes one.
    pub guid: Option<String>,
    /// The section color as 0xRRGGBB; `None` keeps the old entry's color.
    pub color: Option<u32>,
}

fn same_name(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let lower = s.to_lowercase();
        lower.strip_suffix(".one").unwrap_or(&lower).to_owned()
    };
    norm(a) == norm(b)
}

/// The table of contents of folder `folder` (empty for the notebook folder), when it has one.
pub fn read_folder_toc(root: &Path, folder: &str) -> Option<(PathBuf, Toc)> {
    let dir = if folder.is_empty() {
        root.to_path_buf()
    } else {
        root.join(folder)
    };
    let path = find_toc(&dir)?;
    let bytes = fs::read(&path).ok()?;
    let toc = read_toc(&bytes, &ReadOptions::default()).ok()?.value;
    Some((path, toc))
}

/// Write the table of contents of `folder` from `entries`. Entries of the old table that the
/// notebook does not show (a section that could not be read, a password protected one) stay,
/// after the others, unless their name is in `dropped`.
pub fn write_folder_toc(
    root: &Path,
    folder: &str,
    entries: &[TocEntry],
    dropped: &[String],
) -> Result<(), String> {
    let dir = if folder.is_empty() {
        root.to_path_buf()
    } else {
        root.join(folder)
    };
    let old = read_folder_toc(root, folder);
    let path = old
        .as_ref()
        .map(|(p, _)| p.clone())
        .unwrap_or_else(|| dir.join(TOC_NAME));
    let old_toc = old.map(|(_, t)| t);
    let mut sections: Vec<TocSection> = Vec::new();
    for entry in entries {
        let prior = old_toc.as_ref().and_then(|t| {
            t.sections
                .iter()
                .find(|s| same_name(&s.file_name, &entry.file_name))
        });
        // A group's entry names the group's own table of contents.
        let sub_guid = || {
            let sub = join(folder, &entry.file_name);
            read_folder_toc(root, &sub)
                .map(|(_, t)| t.guid_file)
                .filter(|g| !g.is_empty())
        };
        let guid = entry
            .guid
            .clone()
            .or_else(|| prior.map(|p| p.guid.clone()).filter(|g| !g.is_empty()))
            .or_else(sub_guid)
            .unwrap_or_else(|| new_guid().to_string());
        let file_name = match prior {
            Some(p) if !p.file_name.is_empty() && same_name(&p.file_name, &entry.file_name) => {
                // Keep the spelling OneNote used (with or without the extension) when the
                // name did not change.
                if p.file_name.eq_ignore_ascii_case(&entry.file_name) {
                    p.file_name.clone()
                } else {
                    entry.file_name.clone()
                }
            }
            _ => entry.file_name.clone(),
        };
        sections.push(TocSection {
            guid,
            file_name,
            color: entry.color.map(rgb).or_else(|| prior.and_then(|p| p.color)),
            order: u32::try_from(sections.len()).unwrap_or(u32::MAX),
        });
    }
    if let Some(old) = &old_toc {
        for s in &old.sections {
            let listed = entries
                .iter()
                .any(|e| same_name(&e.file_name, &s.file_name));
            let gone = dropped.iter().any(|d| same_name(d, &s.file_name));
            if !listed && !gone {
                sections.push(TocSection {
                    order: u32::try_from(sections.len()).unwrap_or(u32::MAX),
                    ..s.clone()
                });
            }
        }
    }
    let toc = Toc {
        guid_file: old_toc
            .as_ref()
            .map(|t| t.guid_file.clone())
            .filter(|g| !g.is_empty())
            .unwrap_or_else(|| new_guid().to_string()),
        color: old_toc.as_ref().and_then(|t| t.color),
        enable_history: old_toc.as_ref().and_then(|t| t.enable_history),
        sections,
    };
    let written = write_toc(&toc, &write_options())
        .map_err(|e| format!("the table of contents could not be written: {e}"))?;
    let back = read_toc(&written.bytes, &ReadOptions::default())
        .map_err(|e| format!("the table of contents could not be read back: {e}"))?;
    if back.value.sections.len() != toc.sections.len() {
        return Err("the table of contents lost entries on read back and was not saved".to_owned());
    }
    atomic(&path, &written.bytes)
}

/// A table of contents for a new, empty group folder.
pub fn write_empty_group(root: &Path, folder: &str) -> Result<(), String> {
    fs::create_dir_all(root.join(folder))
        .map_err(|e| format!("the folder {folder} cannot be made: {e}"))?;
    write_folder_toc(root, folder, &[], &[])
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

// ---------------------------------------------------------------------------------------
// Section files.

/// A section file made for a new section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSection {
    /// The file from the notebook folder.
    pub file: String,
    /// The folder-less name of the file (`Work.one`).
    pub file_name: String,
    /// The name without the extension, as the section is shown.
    pub stem: String,
    pub guid: String,
    pub page_guid: String,
}

/// A page made the way a new page is: a title and nothing else.
fn blank_page(title: &str, section: &str, guid: &Guid) -> Page {
    let mut report = ExportReport::default();
    let now = unix_seconds();
    let mut page = export_page(
        &ExportPage {
            title: title.to_owned(),
            level: 1,
            created: Some(now),
            modified: Some(now),
            source: String::new(),
            ink: Vec::new(),
            ink_textured: 0,
            ..ExportPage::default()
        },
        section,
        "",
        &NoMedia,
        &mut report,
    );
    page.guid = Some(guid.to_string());
    page
}

/// Make `<folder>/<name>.one` with one untitled page and return what it is called.
pub fn create_section_file(
    root: &Path,
    folder: &str,
    name: &str,
    color: u32,
    page_title: &str,
) -> Result<NewSection, String> {
    let dir = if folder.is_empty() {
        root.to_path_buf()
    } else {
        root.join(folder)
    };
    let (file_name, stem) = free_section_file(&dir, name, None);
    let guid = new_guid();
    let page_guid = new_guid();
    let section = Section {
        display_name: None,
        color: Some(rgb(color)),
        guid: guid.to_string(),
        created: None,
        pages: vec![blank_page(page_title, &stem, &page_guid)],
        warnings: Vec::new(),
    };
    let written = write_section(&section, &write_options())
        .map_err(|e| format!("the section could not be written: {e}"))?;
    check_bytes(&written.bytes, &stem, 1)?;
    atomic(&dir.join(&file_name), &written.bytes)?;
    Ok(NewSection {
        file: join(folder, &file_name),
        file_name,
        stem,
        guid: guid.to_string(),
        page_guid: page_guid.to_string(),
    })
}

/// The strict self-check and a read back of a section about to be written.
fn check_bytes(bytes: &[u8], what: &str, pages: usize) -> Result<(), String> {
    let problems = strict::check(bytes);
    if !problems.is_empty() {
        tracing::error!(?problems, "a section failed the strict self-check");
        return Err(format!(
            "{what} failed its own check and was not written (a bug; please report it)"
        ));
    }
    let back = read_section(bytes, &|_: &str| None, &ReadOptions::default())
        .map_err(|e| format!("{what} cannot be read back: {e}"))?;
    if back.value.pages.len() != pages {
        return Err(format!(
            "{what} lost pages on read back and was not written"
        ));
    }
    Ok(())
}

/// A section file as read for an edit: its bytes, the tree, and the object space of each page.
struct Base {
    disk: Vec<u8>,
    tree: Section,
    spaces: Vec<notecraft_onenote::write::layout::SpaceOut>,
}

fn read_base(root: &Path, sec: &OneSection) -> Result<Base, String> {
    let path = root.join(&sec.file);
    let disk = fs::read(&path).map_err(|e| format!("{} cannot be read: {e}", sec.file))?;
    if hash_bytes(&disk) != sec.hash {
        return Err(format!(
            "{} was changed outside NoteCraft. Reload the section first.",
            sec.file
        ));
    }
    let files = read_options_files(&path);
    let tree = read_section(&disk, &files, &ReadOptions::default())
        .map_err(|e| format!("{} cannot be read: {e}", sec.file))?
        .value;
    let spaces = source_spaces(&disk).map_err(|e| format!("{} cannot be copied: {e}", sec.file))?;
    Ok(Base { disk, tree, spaces })
}

/// Write the section of `sec` again with `edit` applied to its tree (name, color) and every
/// page copied as it is. `edit` says whether it changed anything; when it did not, nothing is
/// written and the result is `None`. Otherwise it is the hash of the new file.
pub fn rewrite_section(
    root: &Path,
    sec: &OneSection,
    edit: impl FnOnce(&mut Section) -> bool,
) -> Result<Option<u64>, String> {
    let base = read_base(root, sec)?;
    let mut tree = base.tree.clone();
    if !edit(&mut tree) {
        return Ok(None);
    }
    let sources: Vec<PageSource> = base
        .spaces
        .iter()
        .map(|s| PageSource::Copy(s.clone()))
        .collect();
    let mut opts = write_options();
    opts.seed = hash_bytes(&base.disk) ^ seed();
    let written = write_section_with(&tree, &sources, &opts)
        .map_err(|e| format!("the section could not be written: {e}"))?;
    check_bytes(&written.bytes, &sec.file, tree.pages.len())?;
    if !sec.ours {
        keep_copy(root, &sec.file, &base.disk);
    }
    atomic(&root.join(&sec.file), &written.bytes)?;
    Ok(Some(hash_bytes(&written.bytes)))
}

/// The section color of `color` as the tree holds it.
pub fn tree_color(color: u32) -> Rgb {
    rgb(color)
}

/// Move a section file (and its `_onefiles` folder, when it has one) to `to_dir`, named
/// `to_name`. Both are from the notebook folder; the target folder is made when it is missing.
pub fn move_section_files(
    root: &Path,
    from_file: &str,
    to_dir: &str,
    to_name: &str,
) -> Result<String, String> {
    let from = root.join(from_file);
    let target_dir = if to_dir.is_empty() {
        root.to_path_buf()
    } else {
        root.join(to_dir)
    };
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("{} cannot be made: {e}", target_dir.display()))?;
    let to = target_dir.join(to_name);
    if to.exists() {
        return Err(format!("{to_name} already exists in that folder"));
    }
    fs::rename(&from, &to).map_err(|e| format!("{from_file} cannot be moved: {e}"))?;
    let stem_of = |name: &str| {
        name.rsplit_once('.')
            .map_or(name.to_owned(), |(s, _)| s.to_owned())
    };
    let old_files = from
        .parent()
        .map(|p| p.join(format!("{}_onefiles", stem_of(file_name_of(from_file)))));
    let new_files = target_dir.join(format!("{}_onefiles", stem_of(to_name)));
    if let Some(old_files) = old_files.filter(|p| p.is_dir()) {
        if let Err(e) = fs::rename(&old_files, &new_files) {
            tracing::warn!("cannot move {}: {e}", old_files.display());
        }
    }
    Ok(join(to_dir, to_name))
}

fn file_name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

// ---------------------------------------------------------------------------------------
// The Recycle Bin.

/// A slot folder in the trash, made fresh.
fn new_slot(root: &Path, now: u64) -> Result<(String, PathBuf), String> {
    let base = notecraft_storage::trash::trash_dir(root);
    fs::create_dir_all(&base).map_err(|e| format!("the Recycle Bin cannot be made: {e}"))?;
    for n in 0..10_000u32 {
        let name = format!("{now}-{n}");
        let dir = base.join(&name);
        if fs::create_dir(&dir).is_ok() {
            return Ok((name, dir));
        }
    }
    Err("the Recycle Bin has no free slot".to_owned())
}

/// A file name for a deleted page: its title, safe on every system.
pub fn trash_title(title: &str) -> String {
    let t = if title.trim().is_empty() {
        "Untitled Page"
    } else {
        title
    };
    sanitize_file_name(t)
}

/// The page that goes to the Recycle Bin.
#[derive(Clone, Copy, Debug)]
pub struct DeletedPage<'a> {
    pub guid: &'a str,
    pub title: &'a str,
    pub original: &'a str,
    pub index: usize,
    pub level: u8,
}

/// Keep page `guid` of section `sec` in the Recycle Bin as a one page section file. The
/// section file is not changed. `original` is `<section path>/<title>` (what the bin lists),
/// `index` the page's place in the section and `level` its level. Returns the slot name.
pub fn trash_page(
    root: &Path,
    sec: &OneSection,
    gone: &DeletedPage<'_>,
    now: u64,
) -> Result<String, String> {
    let DeletedPage {
        guid,
        title,
        original,
        index,
        level,
    } = *gone;
    let base = read_base(root, sec)?;
    let at = base
        .tree
        .pages
        .iter()
        .position(|p| p.guid.as_deref() == Some(guid))
        .ok_or_else(|| "the page is not in the section file".to_owned())?;
    let (Some(page), Some(space)) = (base.tree.pages.get(at), base.spaces.get(at)) else {
        return Err("the page is not in the section file".to_owned());
    };
    let mut tree = base.tree.clone();
    let mut page = page.clone();
    page.level = 1;
    tree.pages = vec![page];
    let mut opts = write_options();
    opts.seed = hash_bytes(&base.disk) ^ seed();
    let written = write_section_with(&tree, &[PageSource::Copy(space.clone())], &opts)
        .map_err(|e| format!("the page could not be kept: {e}"))?;
    check_bytes(&written.bytes, "the deleted page", 1)?;
    let (slot, dir) = new_slot(root, now)?;
    let name = format!("{}.one", trash_title(title));
    atomic(&dir.join(&name), &written.bytes)?;
    let note = render_trash_note(original, "page", index, level, now);
    atomic(&dir.join("origin.toml"), note.as_bytes())?;
    Ok(slot)
}

/// Move section file `file` into the Recycle Bin (inside a folder named for it, with its
/// `_onefiles` folder). `original` is `<group path>/<name>`. Returns the slot name.
pub fn trash_section(
    root: &Path,
    file: &str,
    original: &str,
    index: usize,
    now: u64,
) -> Result<String, String> {
    let (slot, dir) = new_slot(root, now)?;
    let name = file_name_of(file);
    let stem = name
        .rsplit_once('.')
        .map_or(name.to_owned(), |(s, _)| s.to_owned());
    let note = render_trash_note(original, "section", index, 0, now);
    atomic(&dir.join("origin.toml"), note.as_bytes())?;
    let holder = dir.join(&stem);
    fs::create_dir_all(&holder).map_err(|e| format!("the Recycle Bin cannot be used: {e}"))?;
    let from = root.join(file);
    fs::rename(&from, holder.join(name)).map_err(|e| format!("{file} cannot be moved: {e}"))?;
    let files = from
        .parent()
        .map(|p| p.join(format!("{stem}_onefiles")))
        .filter(|p| p.is_dir());
    if let Some(files) = files {
        if let Err(e) = fs::rename(&files, holder.join(format!("{stem}_onefiles"))) {
            tracing::warn!("cannot move {}: {e}", files.display());
        }
    }
    Ok(slot)
}

/// Move group folder `folder` into the Recycle Bin. Returns the slot name.
pub fn trash_group(
    root: &Path,
    folder: &str,
    original: &str,
    index: usize,
    now: u64,
) -> Result<String, String> {
    let (slot, dir) = new_slot(root, now)?;
    let name = file_name_of(folder);
    let note = render_trash_note(original, "group", index, 0, now);
    atomic(&dir.join("origin.toml"), note.as_bytes())?;
    fs::rename(root.join(folder), dir.join(name))
        .map_err(|e| format!("{folder} cannot be moved: {e}"))?;
    Ok(slot)
}

/// The page kept in a one page section file of the Recycle Bin.
pub fn read_trashed_page(file: &Path) -> Result<Incoming, String> {
    let disk = fs::read(file).map_err(|e| format!("{} cannot be read: {e}", file.display()))?;
    let files = read_options_files(file);
    let tree = read_section(&disk, &files, &ReadOptions::default())
        .map_err(|e| format!("the deleted page cannot be read: {e}"))?
        .value;
    let spaces =
        source_spaces(&disk).map_err(|e| format!("the deleted page cannot be copied: {e}"))?;
    match (tree.pages.into_iter().next(), spaces.into_iter().next()) {
        (Some(page), Some(space)) => Ok(Incoming { page, space }),
        _ => Err("the deleted page is empty".to_owned()),
    }
}

/// The page `guid` of section `sec` as it is in the file now, for a move to another section.
pub fn take_page(root: &Path, sec: &OneSection, guid: &str) -> Result<Incoming, String> {
    let base = read_base(root, sec)?;
    let at = base
        .tree
        .pages
        .iter()
        .position(|p| p.guid.as_deref() == Some(guid))
        .ok_or_else(|| "the page is not in the section file".to_owned())?;
    match (base.tree.pages.get(at), base.spaces.get(at)) {
        (Some(page), Some(space)) => Ok(Incoming {
            page: page.clone(),
            space: space.clone(),
        }),
        _ => Err("the page is not in the section file".to_owned()),
    }
}
