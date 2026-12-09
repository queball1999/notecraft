//! The OneNote store: a notebook kept in OneNote's own files and edited in place (PR 3.20,
//! docs/onenote-write.md section 3, option a2).
//!
//! There is no working copy of the pages. [`open`] reads the table of contents and every
//! section through the reader and the import mapping and gives the session the pages as
//! markdown text; pictures and files are put in a media cache under `.notecraft/media/` so the
//! picture code is unchanged. [`write_section_file`] is the other direction: it re-reads the
//! section file, checks that it is still the file that was read (an outside edit is a
//! conflict), builds the section again from the base (pages that did not change are copied
//! from it, pages that did are written from their text, keeping the foreign objects they
//! hold), checks the bytes, and replaces the file atomically.
//!
//! This module holds plain data and no state of its own; the session owns the
//! [`OneNoteBook`] of each notebook it opened this way.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use notecraft_markdown::{parse_frontmatter, TagSet};
use notecraft_model::{Notebook, PageRef, Section, SectionGroup, SectionNode};
use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::tree::Page;
use notecraft_onenote::write::carry::source_spaces;
use notecraft_onenote::write::emit::{write_section_with, PageSource};
use notecraft_onenote::write::strict;
use notecraft_onenote::{read_section, WarnKind};
use notecraft_onenote_export::{export_page_with, ExportPage, ExportReport, LinkMap, Media};
use notecraft_onenote_import::{replace_tokens, ImportNode, ImportPage, ImportSection};
use notecraft_storage::attachments::store_attachment_bytes;
use notecraft_storage::{find_canvas_block, read_notebook_header};

use crate::onenote_export::{parse_stamp, write_options};
use crate::onenote_import::{map_file_with, unread_message, ImportError};
use crate::open::DEFAULT_SECTION_COLORS;

/// The media cache: pictures and files of the open sections, named by content. A cache: it is
/// rebuilt every time the notebook is opened. It lives in NoteCraft's data folder for the
/// notebook, never in the notebook folder (docs/onenote-write.md section 21).
pub fn media_dir(root: &Path) -> PathBuf {
    notecraft_storage::meta::meta_path(root, "media")
}

/// Where copies of section files that were replaced go (the data folder of the notebook).
pub fn history_sections_dir(root: &Path) -> PathBuf {
    notecraft_storage::meta::meta_path(root, "history").join("sections")
}
/// The table of contents of a notebook folder.
pub const TOC_NAME: &str = "Open Notebook.onetoc2";
/// Copies kept per section file.
const KEEP_COPIES: usize = 5;
/// Most section files looked at when matching sections to files.
const MAX_FILES: usize = 10_000;

/// One page of a section as the store knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnePage {
    /// The page id in the session.
    pub id: String,
    /// The OneNote page GUID (the object space), when the page has one.
    pub guid: Option<String>,
}

/// One section file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneSection {
    /// The section id in the session.
    pub id: String,
    /// The section folder path inside page ids and the media cache (`Work`, `Group/Alpha`).
    pub dir: String,
    /// The section file, from the notebook folder (`Work.one`, `Group/Alpha.one`).
    pub file: String,
    pub name: String,
    /// The GUID of the section in the file header, as the reader names it.
    pub guid: Option<String>,
    /// Hash of the file as last read or written by this session.
    pub hash: u64,
    /// The file was written by this session (so no copy of it needs to be kept aside).
    pub ours: bool,
    pub pages: Vec<OnePage>,
}

/// One section group: a folder with a table of contents of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneGroup {
    /// The group id in the session (`<notebook id>/<path>`).
    pub id: String,
    /// The path inside ids and the media cache (`Group`, `Group/Inner`).
    pub dir: String,
    /// The folder on disk, from the notebook folder.
    pub folder: String,
}

/// A notebook stored in OneNote format, as the session holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OneNoteBook {
    /// The notebook folder the person sees.
    pub root: PathBuf,
    pub sections: Vec<OneSection>,
    pub groups: Vec<OneGroup>,
    /// Page text read at open, by page id, until the page is first shown.
    pub texts: BTreeMap<String, String>,
    /// Pages waiting for the person to say whether they may be saved although the format loses
    /// something: page id to what is lost.
    pub pending: BTreeMap<String, Vec<String>>,
    /// Pages the person agreed to save this session.
    pub confirmed: BTreeSet<String>,
    /// Pages whose pending question was dismissed with Keep Editing.
    pub dismissed: BTreeSet<String>,
    /// The reason the last write of a section failed, by section id.
    pub errors: BTreeMap<String, String>,
    /// Fingerprint of the tree and texts the search index was last built from.
    pub indexed: Option<u64>,
    /// The strokes and shapes each page had when it was read from its file or last written, by
    /// page id: what a page is compared with to tell whether its ink was touched.
    pub ink_base: BTreeMap<String, InkSnapshot>,
}

impl OneNoteBook {
    /// The folder the session reads page paths and attachments from.
    pub fn media_root(&self) -> PathBuf {
        media_dir(&self.root)
    }

    pub fn section_of_page(&self, page_id: &str) -> Option<&OneSection> {
        self.sections
            .iter()
            .find(|s| s.pages.iter().any(|p| p.id == page_id))
    }

    pub fn section_mut(&mut self, section_id: &str) -> Option<&mut OneSection> {
        self.sections.iter_mut().find(|s| s.id == section_id)
    }

    pub fn section(&self, section_id: &str) -> Option<&OneSection> {
        self.sections.iter().find(|s| s.id == section_id)
    }

    pub fn group(&self, group_id: &str) -> Option<&OneGroup> {
        self.groups.iter().find(|g| g.id == group_id)
    }
}

/// What opening a notebook folder in OneNote format produced.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub notebook: Notebook,
    pub book: OneNoteBook,
    pub tags: TagSet,
    /// Plain-text notes for the person (sections that could not be read).
    pub warnings: Vec<String>,
}

/// FNV-1a over bytes: the hash of a section file.
pub fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn fail<T>(text: impl Into<String>) -> Result<T, ImportError> {
    Err(ImportError(text.into()))
}

/// The table of contents in `root`: `Open Notebook.onetoc2`, else the first `.onetoc2`.
pub fn find_toc(root: &Path) -> Option<PathBuf> {
    let main = root.join(TOC_NAME);
    if main.is_file() {
        return Some(main);
    }
    let mut found: Vec<PathBuf> = fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("onetoc2"))
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Every `.one` file under `root` with the GUID in its header, by that GUID (text with braces,
/// as the reader names it). The first file wins when two share a GUID.
pub(crate) fn section_files(root: &Path) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    let mut seen = 0usize;
    while let Some((dir, rel, depth)) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<(String, bool)> = read
            .flatten()
            .filter_map(|e| {
                Some((
                    e.file_name().to_str()?.to_owned(),
                    e.file_type().ok()?.is_dir(),
                ))
            })
            .collect();
        entries.sort();
        for (name, is_dir) in entries {
            seen += 1;
            if seen > MAX_FILES {
                return out;
            }
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if is_dir {
                if depth < 16 && !is_hidden_folder(&name) && !name.ends_with("_onefiles") {
                    stack.push((dir.join(&name), path, depth + 1));
                }
            } else if name.to_ascii_lowercase().ends_with(".one") {
                if let Some(guid) = header_guid(&dir.join(&name)) {
                    out.entry(guid).or_insert(path);
                }
            }
        }
    }
    out
}

/// A folder the reader never lists as a section group: a dot folder (such as an older
/// `.notecraft`) and OneNote's own `OneNote_RecycleBin`.
pub(crate) fn is_hidden_folder(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case("OneNote_RecycleBin")
}

/// `guidFile` of a revision store file (header bytes 16 to 32).
pub(crate) fn header_guid(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut head = [0u8; 32];
    fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    let mut g = [0u8; 16];
    g.copy_from_slice(head.get(16..32)?);
    Some(notecraft_onenote::Guid(g).to_string())
}

/// The page text with its attachments put in the media cache `dir` and the links filled in.
fn extract(dir: &Path, page: &ImportPage) -> String {
    let mut links: Vec<(String, String)> = Vec::new();
    for a in &page.attachments {
        match store_attachment_bytes(dir, &a.name, &a.data) {
            Ok(stored) => links.push((a.token.clone(), stored.link)),
            Err(err) => tracing::warn!(name = %a.name, "attachment not cached: {err}"),
        }
    }
    replace_tokens(&page.text, &|token| {
        links
            .iter()
            .find(|(t, _)| t == token)
            .map(|(_, link)| link.clone())
            .or_else(|| Some(String::new()))
    })
}

struct Build<'a> {
    notebook: &'a str,
    root: &'a Path,
    /// The disk folder of the group being read, from the notebook folder.
    folder: Vec<String>,
    files: &'a HashMap<String, String>,
    book: OneNoteBook,
    colors: usize,
    warnings: Vec<String>,
    /// The id path to give the next section instead of the one the import chose.
    dir_override: Option<String>,
}

impl Build<'_> {
    fn nodes(&mut self, nodes: &[ImportNode], parent: &str) -> Vec<SectionNode> {
        let mut out = Vec::new();
        for node in nodes {
            match node {
                ImportNode::Group(g) => {
                    let path = join(parent, &g.dir);
                    // The folder is named as the group was read (the name), else as the
                    // import made it (the directory).
                    let up = self.folder.join("/");
                    let folder = [&g.name, &g.dir]
                        .into_iter()
                        .map(|n| join(&up, n))
                        .find(|f| self.root.join(f).is_dir())
                        .unwrap_or_else(|| join(&up, &g.dir));
                    self.book.groups.push(OneGroup {
                        id: format!("{}/{path}", self.notebook),
                        dir: path.clone(),
                        folder: folder.clone(),
                    });
                    let saved = std::mem::replace(
                        &mut self.folder,
                        folder.split('/').map(str::to_owned).collect(),
                    );
                    let children = self.nodes(&g.children, &path);
                    self.folder = saved;
                    out.push(SectionNode::Group(SectionGroup {
                        id: format!("{}/{path}", self.notebook),
                        name: g.name.clone(),
                        children,
                    }));
                }
                ImportNode::Section(s) => {
                    if let Some(section) = self.section(s, parent) {
                        out.push(SectionNode::Section(section));
                    }
                }
            }
        }
        out
    }

    fn section(&mut self, s: &ImportSection, parent: &str) -> Option<Section> {
        let dir = self
            .dir_override
            .take()
            .unwrap_or_else(|| join(parent, &s.dir));
        let Some(file) = s.guid.as_ref().and_then(|g| self.files.get(g)).cloned() else {
            self.warnings.push(format!(
                "The section {} has no .one file NoteCraft can match, so it is not shown.",
                s.name
            ));
            return None;
        };
        let bytes = fs::read(self.root.join(&file)).ok()?;
        let id = format!("{}/{dir}", self.notebook);
        let media = self.book.media_root().join(&dir);
        let mut pages = Vec::new();
        let mut state = Vec::new();
        for p in &s.pages {
            let page_id = format!("{}/{dir}/{}", self.notebook, p.file);
            let text = extract(&media, p);
            self.book
                .ink_base
                .insert(page_id.clone(), InkSnapshot::of_text(&text));
            self.book.texts.insert(page_id.clone(), text);
            pages.push(PageRef::new(page_id.clone(), p.title.clone(), p.level));
            state.push(OnePage {
                id: page_id,
                guid: p.guid.clone(),
            });
        }
        let color = s.color.unwrap_or_else(|| {
            let c = DEFAULT_SECTION_COLORS
                .get(self.colors % DEFAULT_SECTION_COLORS.len())
                .copied()
                .unwrap_or(0x9FD3E8);
            self.colors += 1;
            c
        });
        self.book.sections.push(OneSection {
            id: id.clone(),
            dir,
            file,
            name: s.name.clone(),
            guid: s.guid.clone(),
            hash: hash_bytes(&bytes),
            ours: false,
            pages: state,
        });
        Some(Section {
            id,
            name: s.name.clone(),
            color,
            pages,
        })
    }
}

fn join(parent: &str, dir: &str) -> String {
    if parent.is_empty() {
        dir.to_owned()
    } else {
        format!("{parent}/{dir}")
    }
}

/// Open the notebook folder `root` in OneNote format.
pub fn open(root: &Path, tags: &TagSet) -> Result<Loaded, ImportError> {
    let Some(toc) = find_toc(root) else {
        return fail(format!(
            "This notebook is stored in OneNote format, but {} has no table of contents ({TOC_NAME}).",
            root.display()
        ));
    };
    let imported = map_file_with(&toc, tags, false)?;
    let header = read_notebook_header(root);
    let files = section_files(root);
    let mut build = Build {
        notebook: &header.id,
        root,
        folder: Vec::new(),
        files: &files,
        book: OneNoteBook {
            root: root.to_path_buf(),
            ..OneNoteBook::default()
        },
        colors: 0,
        warnings: Vec::new(),
        dir_override: None,
    };
    let sections = build.nodes(&imported.nodes, "");
    let Build {
        book, mut warnings, ..
    } = build;
    // A page or section the reader could not read is not shown: the open says which
    // (docs/onenote-write.md section 30).
    warnings.extend(imported.unread.iter().map(unread_message));
    Ok(Loaded {
        notebook: Notebook {
            id: header.id,
            name: header.name,
            color: header.color.unwrap_or(crate::open::DEFAULT_NOTEBOOK_COLOR),
            sections,
        },
        book,
        tags: imported.tags,
        warnings,
    })
}

/// A section or group read from its files after the notebook was opened: a section that was
/// just made or put back from the Recycle Bin.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedNode {
    pub node: SectionNode,
    pub sections: Vec<OneSection>,
    pub groups: Vec<OneGroup>,
    /// Page text by page id.
    pub texts: BTreeMap<String, String>,
    pub warnings: Vec<String>,
}

/// Read the section file `file` (from the notebook folder) as a section with the id path
/// `dir` (so its id is `<notebook>/<dir>`).
pub fn load_section_file(
    root: &Path,
    notebook: &str,
    file: &str,
    dir: &str,
) -> Result<LoadedNode, ImportError> {
    let path = root.join(file);
    let imported = map_file_with(&path, &TagSet::default(), false)?;
    let mut files: HashMap<String, String> = HashMap::new();
    if let Some(guid) = header_guid(&path) {
        files.insert(guid, file.to_owned());
    }
    let mut build = Build {
        notebook,
        root,
        folder: Vec::new(),
        files: &files,
        book: OneNoteBook {
            root: root.to_path_buf(),
            ..OneNoteBook::default()
        },
        colors: 0,
        warnings: Vec::new(),
        dir_override: Some(dir.to_owned()),
    };
    let mut nodes = build.nodes(&imported.nodes, "");
    let Build {
        book, mut warnings, ..
    } = build;
    warnings.extend(imported.unread.iter().map(unread_message));
    match nodes.pop() {
        Some(node) => Ok(LoadedNode {
            node,
            sections: book.sections,
            groups: book.groups,
            texts: book.texts,
            warnings,
        }),
        None => fail(format!("{file} has no section NoteCraft can show.")),
    }
}

/// Read the group folder `folder` (from the notebook folder, with its own table of contents)
/// as a group named `name` with the id path `dir`.
pub fn load_group_folder(
    root: &Path,
    notebook: &str,
    folder: &str,
    name: &str,
    dir: &str,
) -> Result<LoadedNode, ImportError> {
    let here = root.join(folder);
    let Some(toc) = find_toc(&here) else {
        return fail(format!("{folder} has no table of contents ({TOC_NAME})."));
    };
    let imported = map_file_with(&toc, &TagSet::default(), false)?;
    let files: HashMap<String, String> = section_files(&here)
        .into_iter()
        .map(|(guid, rel)| (guid, join(folder, &rel)))
        .collect();
    let mut build = Build {
        notebook,
        root,
        folder: folder.split('/').map(str::to_owned).collect(),
        files: &files,
        book: OneNoteBook {
            root: root.to_path_buf(),
            ..OneNoteBook::default()
        },
        colors: 0,
        warnings: Vec::new(),
        dir_override: None,
    };
    let children = build.nodes(&imported.nodes, dir);
    let Build {
        mut book,
        mut warnings,
        ..
    } = build;
    warnings.extend(imported.unread.iter().map(unread_message));
    let id = format!("{notebook}/{dir}");
    book.groups.insert(
        0,
        OneGroup {
            id: id.clone(),
            dir: dir.to_owned(),
            folder: folder.to_owned(),
        },
    );
    Ok(LoadedNode {
        node: SectionNode::Group(SectionGroup {
            id,
            name: name.to_owned(),
            children,
        }),
        sections: book.sections,
        groups: book.groups,
        texts: book.texts,
        warnings,
    })
}

/// One page of a section to write.
#[derive(Clone, Debug)]
pub struct SavePage {
    pub id: String,
    pub title: String,
    /// 0 for a page, 1 for a subpage, 2 for a sub-subpage.
    pub level: u8,
    /// The page file text as the session holds it (frontmatter, markdown, canvas block).
    pub text: String,
}

/// Why a section was not written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// The section file changed outside NoteCraft since it was read.
    Conflict,
    /// The write failed; the text is for the person.
    Failed(String),
}

/// What a write did.
#[derive(Clone, Debug, PartialEq)]
pub enum WriteOutcome {
    /// Some page would lose something in OneNote format and the person has not agreed: page id
    /// to the lines that say what.
    NeedsConfirm(BTreeMap<String, Vec<String>>),
    Written(Written),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub hash: u64,
    /// Page GUIDs after the write, in the order of the pages given.
    pub guids: Vec<Option<String>>,
    pub regenerated: usize,
    pub copied: usize,
}

/// Pictures for the export mapping: the media cache, by section folder.
struct CacheMedia {
    root: PathBuf,
}

impl Media for CacheMedia {
    fn read(&self, scope: &str, target: &str) -> Option<Vec<u8>> {
        let folder = self.root.join(scope);
        let path = crate::session::attachment_path_in(Some(&folder), target)?;
        let meta = fs::metadata(&path).ok()?;
        (meta.is_file() && meta.len() <= 64 * 1024 * 1024)
            .then(|| fs::read(path).ok())
            .flatten()
    }
}

pub(crate) fn read_options_files(path: &Path) -> impl Fn(&str) -> Option<Vec<u8>> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_owned();
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let onefiles = dir.join(format!("{stem}_onefiles"));
    move |name: &str| {
        let rel = Path::new(name);
        if !rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return None;
        }
        let full = onefiles.join(rel);
        let meta = fs::metadata(&full).ok()?;
        (meta.is_file() && meta.len() <= 512 * 1024 * 1024)
            .then(|| fs::read(full).ok())
            .flatten()
    }
}

pub(crate) fn unix_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

/// Keep a copy of `bytes` in the history folder, newest [`KEEP_COPIES`] per section file.
pub(crate) fn keep_copy(root: &Path, file: &str, bytes: &[u8]) {
    let dir = history_sections_dir(root);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let base: String = file
        .chars()
        .map(|c| if c == '/' { '_' } else { c })
        .collect();
    let name = format!("{base}.{:016x}.bak", hash_bytes(bytes));
    if craft_atomic::atomic_write(&dir.join(&name), bytes).is_err() {
        tracing::warn!("cannot keep a copy of {file} before replacing it");
        return;
    }
    let mut mine: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with(&format!("{base}.")) && n.ends_with(".bak"))
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    mine.sort();
    while mine.len() > KEEP_COPIES {
        let (_, old) = mine.remove(0);
        let _ = fs::remove_file(old);
    }
}

/// The strokes and shapes a page shows, to tell whether they were touched since the file was
/// read (docs/onenote-write.md 19.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InkSnapshot {
    pub strokes: Vec<notecraft_core::Stroke>,
    pub shapes: Vec<notecraft_core::Shape>,
}

impl InkSnapshot {
    /// The strokes and shapes of the canvas block in a page's text.
    pub fn of_text(text: &str) -> Self {
        let canvas = notecraft_storage::read_canvas(text);
        Self {
            strokes: canvas.strokes,
            shapes: canvas.shapes,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.shapes.is_empty()
    }
}

fn export_page_of(
    page: &SavePage,
    base: Option<&Page>,
    rewrite_ink: bool,
    plan: &WritePlan,
) -> ExportPage {
    let (title_fm, created, _) = match parse_frontmatter(&page.text) {
        Some(front) => (
            front.title().map(str::trim).map(str::to_owned),
            front.scalar("created").and_then(parse_stamp),
            front.scalar("modified").and_then(parse_stamp),
        ),
        None => (None, None, None),
    };
    let _ = title_fm;
    let source = match find_canvas_block(&page.text) {
        Some(block) => page
            .text
            .get(..block.block.start)
            .unwrap_or(&page.text)
            .to_owned(),
        None => page.text.clone(),
    };
    let canvas = notecraft_storage::read_canvas(&page.text);
    let text_origin = crate::onenote_export::text_origin(&source, &canvas.containers);
    // The ink a OneNote page has stays in the file (foreign objects are re-attached) unless the
    // person drew, erased, or moved something: then the page's own strokes and shapes are
    // written and the old containers are left behind.
    let ink = if rewrite_ink {
        crate::onenote_export::canvas_ink(&canvas.strokes, &canvas.shapes)
    } else {
        crate::onenote_export::CanvasInk::default()
    };
    ExportPage {
        title: page.title.clone(),
        level: page.level.saturating_add(1).min(3),
        created: base.and_then(|b| b.created).or(created),
        modified: Some(unix_seconds()),
        source,
        ink: ink.ink,
        ink_textured: ink.ink_textured,
        shapes: ink.shapes,
        shape_notes: ink.shape_notes,
        text_origin,
        path: plan.link_paths.get(&page.id).cloned().unwrap_or_default(),
        guid: None,
        links: plan.links.clone(),
    }
}

/// The first words of the line that asks before a page with shapes OneNote cannot draw as
/// shapes is saved (docs/onenote-write.md 19.2).
pub const SHAPE_WARNING: &str = "Shapes that OneNote cannot keep as shapes (turned, filled, or of a kind OneNote does not have) will be saved as plain ink outlines or without their fill, and cannot be edited as shapes afterwards";

fn loss_lines(report: &ExportReport, base: Option<&Page>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (kind, n) in report.counts() {
        let first = report
            .items
            .iter()
            .find(|i| i.kind == kind)
            .map(|i| i.detail.clone())
            .unwrap_or_default();
        if kind == notecraft_onenote_export::ReportKind::ShapeApproximated {
            out.push(format!("{SHAPE_WARNING} ({n}): {}", clip(&first, 80)));
            continue;
        }
        let label = notecraft_onenote_export::kind_label(kind);
        out.push(if first.is_empty() {
            format!("{label} ({n})")
        } else {
            format!("{label} ({n}), for example {}", clip(&first, 60))
        });
    }
    if let Some(b) = base {
        let unknown = b
            .warnings
            .iter()
            .filter(|w| matches!(w.kind, WarnKind::UnknownObject | WarnKind::UnknownProperty))
            .count();
        if unknown > 0 {
            out.push(format!(
                "{unknown} OneNote objects or properties NoteCraft does not understand (kept where they hang from the page, otherwise not kept)"
            ));
        }
    }
    out
}

fn clip(text: &str, max: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if flat.chars().count() <= max {
        flat
    } else {
        let cut: String = flat.chars().take(max).collect();
        format!("{cut}...")
    }
}

/// Write the section file of `sec` from the pages the session holds.
///
/// `regenerate` names the pages written from their text; every other page is copied from the
/// file as it is. A page in `regenerate` that would lose something and is not in `confirmed`
/// stops the write with [`WriteOutcome::NeedsConfirm`]; nothing is written then.
pub fn write_section_file(
    root: &Path,
    sec: &OneSection,
    pages: &[SavePage],
    regenerate: &BTreeSet<String>,
    confirmed: &BTreeSet<String>,
) -> Result<WriteOutcome, SaveError> {
    let plan = WritePlan {
        regenerate: regenerate.clone(),
        confirmed: confirmed.clone(),
        ..WritePlan::default()
    };
    write_section_plan(root, sec, pages, &plan)
}

/// A page taken from another section file (a move, or a restore from the Recycle Bin): the
/// page as the reader found it and its object space, which is copied as it is.
#[derive(Clone, Debug)]
pub struct Incoming {
    pub page: Page,
    pub space: notecraft_onenote::write::layout::SpaceOut,
}

/// A copy of `space` whose own page metadata says the page has `level` (1 to 3). The reader
/// takes the level from there, not from the section's list, so a copied page that changes
/// level needs both (docs/onenote-write.md section 12).
fn with_level(
    space: &notecraft_onenote::write::layout::SpaceOut,
    level: u8,
) -> notecraft_onenote::write::layout::SpaceOut {
    use notecraft_onenote::propset::PropValue;
    use notecraft_onenote::write::layout::ObjBody;
    let mut out = space.clone();
    let Some(meta) = out
        .roots
        .iter()
        .find(|(role, _)| *role == 2)
        .map(|(_, o)| *o)
    else {
        return out;
    };
    for obj in out.objects.iter_mut().filter(|o| o.oid == meta) {
        if let ObjBody::Props(props) = &mut obj.body {
            for prop in props
                .props
                .iter_mut()
                .filter(|p| p.id == notecraft_onenote::pid::prop::PAGE_LEVEL)
            {
                prop.value = PropValue::U32(u32::from(level.max(1)));
            }
        }
    }
    out
}

/// What a section write does beyond copying the pages as they are (structure changes).
#[derive(Clone, Debug, Default)]
pub struct WritePlan {
    /// Pages written from their text.
    pub regenerate: BTreeSet<String>,
    /// Pages the person agreed to save although the format loses something on them.
    pub confirmed: BTreeSet<String>,
    /// Copied pages whose place in the section list (their level) is set from
    /// [`SavePage::level`].
    pub relevel: BTreeSet<String>,
    /// Pages in `regenerate` whose strokes or shapes were drawn, erased, or moved since the
    /// file was read: their ink is written from the page and the old ink containers are not
    /// kept. Any other regenerated page keeps the ink objects it has (docs/onenote-write.md
    /// 19.1).
    pub ink_changed: BTreeSet<String>,
    /// The tag gallery the `#name` tags of the regenerated pages are looked up in (the
    /// session's; the built-in gallery when left at the default).
    pub tags: TagSet,
    /// Pages that come from another file, by page id (not in the file being replaced).
    pub incoming: BTreeMap<String, Incoming>,
    /// Every page a `[[link]]` can point to, with the GUIDs OneNote follows (docs/
    /// onenote-write.md section 24). Without it page links are written as their text.
    pub links: Option<std::sync::Arc<LinkMap>>,
    /// The path links on each page are resolved from, by page id (the path of the page by its
    /// title, `Work/Plan.md`).
    pub link_paths: BTreeMap<String, String>,
}

/// [`write_section_file`] with the extras of a structure change: pages that moved in, pages
/// whose level changed. A page the file holds that is not in `pages` (and that the section
/// shows, see `sec.pages`) is dropped from the file.
pub fn write_section_plan(
    root: &Path,
    sec: &OneSection,
    pages: &[SavePage],
    plan: &WritePlan,
) -> Result<WriteOutcome, SaveError> {
    let regenerate = &plan.regenerate;
    let confirmed = &plan.confirmed;
    let path = root.join(&sec.file);
    let disk = fs::read(&path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            SaveError::Failed(format!("{} is missing", sec.file))
        } else {
            SaveError::Failed(format!("{} cannot be read: {err}", sec.file))
        }
    })?;
    if hash_bytes(&disk) != sec.hash {
        return Err(SaveError::Conflict);
    }
    let files = read_options_files(&path);
    let base = read_section(&disk, &files, &ReadOptions::default())
        .map_err(|e| SaveError::Failed(format!("{} cannot be read: {e}", sec.file)))?
        .value;
    let spaces = source_spaces(&disk)
        .map_err(|e| SaveError::Failed(format!("{} cannot be copied: {e}", sec.file)))?;
    let guid_index: HashMap<&str, usize> = base
        .pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((p.guid.as_deref()?, i)))
        .collect();
    let media = CacheMedia {
        root: media_dir(root),
    };
    // Plan every page first: what is copied, what is written, and what would be lost.
    struct Planned {
        page: Page,
        source: PageSource,
    }
    let mut planned: Vec<Planned> = Vec::new();
    let mut needs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let (mut regenerated, mut copied) = (0usize, 0usize);
    for sp in pages {
        if let Some(inc) = plan.incoming.get(&sp.id) {
            let mut page = inc.page.clone();
            let level = sp.level.saturating_add(1).min(3);
            page.level = level;
            copied += 1;
            planned.push(Planned {
                page,
                source: PageSource::Copy(with_level(&inc.space, level)),
            });
            continue;
        }
        let guid = sec
            .pages
            .iter()
            .find(|p| p.id == sp.id)
            .and_then(|p| p.guid.clone());
        let at = guid
            .as_deref()
            .and_then(|g| guid_index.get(g).copied())
            .filter(|i| !used.contains(i));
        let (Some(i), false) = (at, regenerate.contains(&sp.id)) else {
            let base_page = at.and_then(|i| base.pages.get(i));
            let mut report = ExportReport::default();
            let rewrite_ink = plan.ink_changed.contains(&sp.id);
            let mut mapped = export_page_with(
                &export_page_of(sp, base_page, rewrite_ink, plan),
                &sec.name,
                &sec.dir,
                &plan.tags,
                &media,
                &mut report,
            );
            let lines = loss_lines(&report, base_page);
            if !lines.is_empty() && !confirmed.contains(&sp.id) {
                needs.insert(sp.id.clone(), lines);
            }
            let source = match at.and_then(|i| spaces.get(i)) {
                Some(old) if rewrite_ink => PageSource::RegenerateNoInk(old.clone()),
                Some(old) => PageSource::Regenerate(old.clone()),
                None => PageSource::Fresh,
            };
            if let Some(b) = base_page {
                mapped.guid = b.guid.clone();
                mapped.created = b.created.or(mapped.created);
            }
            if let Some(i) = at {
                used.insert(i);
            }
            regenerated += 1;
            planned.push(Planned {
                page: mapped,
                source,
            });
            continue;
        };
        used.insert(i);
        let (Some(page), Some(space)) = (base.pages.get(i), spaces.get(i)) else {
            return Err(SaveError::Failed(format!(
                "{} changed while it was being saved",
                sec.file
            )));
        };
        copied += 1;
        let mut page = page.clone();
        let mut space = space.clone();
        if plan.relevel.contains(&sp.id) {
            let level = sp.level.saturating_add(1).min(3);
            page.level = level;
            space = with_level(&space, level);
        }
        planned.push(Planned {
            page,
            source: PageSource::Copy(space),
        });
    }
    if !needs.is_empty() {
        return Ok(WriteOutcome::NeedsConfirm(needs));
    }
    let given = planned.len();
    // Pages the import did not show (deleted in OneNote, conflict pages, unreadable ones) stay
    // in the file after the pages the person sees.
    let known: BTreeSet<&str> = sec.pages.iter().filter_map(|p| p.guid.as_deref()).collect();
    for (i, p) in base.pages.iter().enumerate() {
        if used.contains(&i) {
            continue;
        }
        let shown = p.guid.as_deref().is_some_and(|g| known.contains(g));
        if shown {
            // The person removed this page.
            continue;
        }
        if let Some(space) = spaces.get(i) {
            planned.push(Planned {
                page: p.clone(),
                source: PageSource::Copy(space.clone()),
            });
        }
    }
    let mut tree = base.clone();
    tree.pages = planned.iter().map(|p| p.page.clone()).collect();
    let sources: Vec<PageSource> = planned.iter().map(|p| p.source.clone()).collect();
    let mut opts = write_options();
    opts.seed = hash_bytes(&disk) ^ (unix_seconds() as u64);
    let written = write_section_with(&tree, &sources, &opts)
        .map_err(|e| SaveError::Failed(format!("the section could not be written: {e}")))?;
    let problems = strict::check(&written.bytes);
    if !problems.is_empty() {
        tracing::error!(?problems, "a section failed the strict self-check");
        return Err(SaveError::Failed(
            "the section failed its own check and was not written (a bug; please report it)"
                .to_owned(),
        ));
    }
    let back = read_section(&written.bytes, &files, &ReadOptions::default())
        .map_err(|e| SaveError::Failed(format!("the written section cannot be read back: {e}")))?
        .value;
    if back.pages.len() != tree.pages.len() {
        return Err(SaveError::Failed(
            "the written section lost pages on read back and was not saved".to_owned(),
        ));
    }
    if !sec.ours {
        keep_copy(root, &sec.file, &disk);
    }
    craft_atomic::atomic_write(&path, &written.bytes).map_err(|err| {
        SaveError::Failed(format!(
            "{} cannot be written: {err}. If OneNote has the notebook open, close it there or switch the notebook to Markdown.",
            sec.file
        ))
    })?;
    Ok(WriteOutcome::Written(Written {
        hash: hash_bytes(&written.bytes),
        guids: back
            .pages
            .iter()
            .take(given)
            .map(|p| p.guid.clone())
            .collect(),
        regenerated,
        copied,
    }))
}

/// A section file as it is on disk now, read again after an outside change.
#[derive(Clone, Debug, PartialEq)]
pub struct Reread {
    pub hash: u64,
    /// Page GUID and page text, in file order.
    pub pages: Vec<(Option<String>, String)>,
}

fn find_section<'a>(nodes: &'a [ImportNode], guid: &str) -> Option<&'a ImportSection> {
    nodes.iter().find_map(|n| match n {
        ImportNode::Section(s) if s.guid.as_deref() == Some(guid) => Some(s),
        ImportNode::Group(g) => find_section(&g.children, guid),
        ImportNode::Section(_) => None,
    })
}

/// What a section file holds now, read again after an outside change (docs/onenote-write.md
/// section 32): the file is gone, it is there but cannot be read (OneNote may be writing it),
/// or its pages.
#[derive(Clone, Debug, PartialEq)]
pub enum Outside {
    /// The section file is not where it was (moved, renamed, or deleted).
    Missing,
    /// The file is there but cannot be read now; the text is for the person.
    Unreadable(String),
    Read(Reread),
}

/// The section `sec` as its file has it: read through the table of contents (so page links
/// read as they did when the notebook was opened), else from the section file alone, so a
/// table of contents that cannot be read or no longer lists the section does not hide it.
fn reread_import(root: &Path, sec: &OneSection) -> Result<ImportSection, String> {
    let guid = sec.guid.as_deref();
    if let (Some(guid), Some(toc)) = (guid, find_toc(root)) {
        if let Ok(imported) = map_file_with(&toc, &TagSet::default(), false) {
            if let Some(found) = find_section(&imported.nodes, guid) {
                return Ok(found.clone());
            }
        }
    }
    let imported = map_file_with(&root.join(&sec.file), &TagSet::default(), false)
        .map_err(|e| format!("{} cannot be read: {e}", sec.file))?;
    let mut sections: Vec<&ImportSection> = Vec::new();
    collect_sections(&imported.nodes, &mut sections);
    let matched = guid.and_then(|g| {
        sections
            .iter()
            .find(|s| s.guid.as_deref() == Some(g))
            .copied()
    });
    match (matched, sections.as_slice()) {
        (Some(found), _) | (None, &[found]) => Ok(found.clone()),
        _ => Err(format!("{} has no section NoteCraft can read", sec.file)),
    }
}

fn collect_sections<'a>(nodes: &'a [ImportNode], out: &mut Vec<&'a ImportSection>) {
    for node in nodes {
        match node {
            ImportNode::Section(s) => out.push(s),
            ImportNode::Group(g) => collect_sections(&g.children, out),
        }
    }
}

/// Read the section `sec` again from its file, saying whether the file is gone or cannot be
/// read (its media is cached again too).
pub fn read_outside(root: &Path, sec: &OneSection) -> Outside {
    let bytes = match fs::read(root.join(&sec.file)) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Outside::Missing,
        Err(err) => return Outside::Unreadable(format!("{} cannot be read: {err}", sec.file)),
    };
    let found = match reread_import(root, sec) {
        Ok(found) => found,
        Err(why) => return Outside::Unreadable(why),
    };
    let media = media_dir(root).join(&sec.dir);
    Outside::Read(Reread {
        hash: hash_bytes(&bytes),
        pages: found
            .pages
            .iter()
            .map(|p| (p.guid.clone(), extract(&media, p)))
            .collect(),
    })
}

/// Read the section `sec` again from its file (its media is cached again too).
pub fn reread_section(root: &Path, sec: &OneSection) -> Option<Reread> {
    match read_outside(root, sec) {
        Outside::Read(again) => Some(again),
        Outside::Missing | Outside::Unreadable(_) => None,
    }
}

/// What the section file has now for one page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutsidePage {
    Text(String),
    /// The file was read and the page is not in it (deleted or moved away in OneNote).
    PageMissing,
    /// The section file itself is gone.
    FileMissing,
    /// The section file cannot be read now; the text is for the person.
    Unreadable(String),
}

impl Reread {
    /// The text of the page with the OneNote page GUID `guid` in this read.
    pub fn page(&self, guid: Option<&str>) -> OutsidePage {
        guid.and_then(|g| {
            self.pages
                .iter()
                .find(|(pg, _)| pg.as_deref() == Some(g))
                .map(|(_, text)| OutsidePage::Text(text.clone()))
        })
        .unwrap_or(OutsidePage::PageMissing)
    }
}

/// The page `page_id` of `sec` as its file has it now.
pub fn outside_page(root: &Path, sec: &OneSection, page_id: &str) -> OutsidePage {
    let guid = sec
        .pages
        .iter()
        .find(|p| p.id == page_id)
        .and_then(|p| p.guid.clone());
    match read_outside(root, sec) {
        Outside::Missing => OutsidePage::FileMissing,
        Outside::Unreadable(why) => OutsidePage::Unreadable(why),
        Outside::Read(again) => again.page(guid.as_deref()),
    }
}

/// The text page `page_id` has in the file of `sec` on disk now.
pub fn outside_text(root: &Path, sec: &OneSection, page_id: &str) -> Option<String> {
    match outside_page(root, sec, page_id) {
        OutsidePage::Text(text) => Some(text),
        _ => None,
    }
}

/// The strokes and shapes of every page of `sec` as its file has them now, by page id (the
/// fallback for a page whose baseline was not kept).
pub fn ink_baselines(root: &Path, sec: &OneSection) -> Option<BTreeMap<String, InkSnapshot>> {
    let again = reread_section(root, sec)?;
    let mut out = BTreeMap::new();
    for (guid, text) in again.pages {
        let Some(guid) = guid else { continue };
        if let Some(page) = sec
            .pages
            .iter()
            .find(|p| p.guid.as_deref() == Some(guid.as_str()))
        {
            out.insert(page.id.clone(), InkSnapshot::of_text(&text));
        }
    }
    Some(out)
}
