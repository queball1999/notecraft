//! `read_toc`, `read_notebook`, and `read_package`: the notebook level entry points
//! (docs/onenote-import.md sections 4.1 and 4.3).

use crate::cab::{read_cab, CabEntry};
use crate::error::{Read, ReadError, ReadErrorKind, ReadOptions, Result, WarnKind, Warnings};
use crate::guid::ExGuid;
use crate::header::{sniff, FileKind};
use crate::model::Files;
use crate::pid::{jcid, prop};
use crate::propset::PropValue;
use crate::read::{open_store, read_section};
use crate::store::ROLE_ACTIVE;
use crate::tree::{Notebook, NotebookEntry, SectionGroup, SkippedSection, Toc, TocSection};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const MAX_GROUP_DEPTH: usize = 16;

/// Read a `.onetoc2` table of contents: the notebook color and the section entries.
///
/// The specification lists NotebookColor, TOCEntryIndex_OidIndex, FolderChildFilename, and
/// NotebookElementOrderingID by name but not by PropertyID, so the entries are found by
/// structure: the root object's array of references to table of contents objects, in array
/// order; the section file name is the string property of an entry; the identity is
/// FileIdentityGuid (PropertyID 0x1C001D94, [MS-ONESTORE] 2.7.2). The corpus pins the rest.
pub fn read_toc(bytes: &[u8], opts: &ReadOptions) -> Result<Read<Toc>> {
    let mut warnings = Warnings::new(opts.limits.max_warnings);
    let store = open_store(bytes, true, opts, &mut warnings)?;
    let limits = &opts.limits;
    let mut toc = Toc {
        guid_file: store.guid_file.to_string(),
        ..Toc::default()
    };
    let Some(space) = store.space(store.root_space) else {
        return Err(ReadError::new(
            ReadErrorKind::BadReference,
            0,
            "root object space is not declared",
        ));
    };
    if let Some(e) = &space.error {
        return Err(e.clone().clamp_to(bytes.len()));
    }
    let Some(view) = space.active_view(limits, &mut warnings) else {
        return Err(ReadError::new(
            ReadErrorKind::BadReference,
            0,
            "table of contents has no active revision",
        ));
    };
    let root: Option<ExGuid> = view.roots.get(&ROLE_ACTIVE).copied();
    let Some(root) = root else {
        warnings.push(
            WarnKind::DanglingObjectReference,
            0,
            "table of contents has no default content root",
        );
        return Ok(Read {
            value: toc,
            warnings: warnings.finish(),
        });
    };
    let Some(root_obj) = view.objects.get(&root).copied() else {
        warnings.push(
            WarnKind::DanglingObjectReference,
            0,
            "table of contents root object is not declared",
        );
        return Ok(Read {
            value: toc,
            warnings: warnings.finish(),
        });
    };
    if root_obj.jcid & jcid::MASK != jcid::TOC {
        warnings.push(
            WarnKind::UnknownObject,
            root_obj.decl.offset,
            "table of contents root is not a jcidPersistablePropertyContainerForTOC",
        );
    }
    let ps = store.propset(&root_obj, limits, &mut warnings)?;
    toc.enable_history = ps.bool(prop::ENABLE_HISTORY);
    let mut found_entries = false;
    for p in &ps.props {
        let PropValue::Oids(list) = &p.value else {
            continue;
        };
        let mut entries = Vec::new();
        for oid in list {
            let Some(vo) = view.objects.get(oid).copied() else {
                continue;
            };
            if vo.jcid & jcid::MASK != jcid::TOC {
                continue;
            }
            let Ok(eps) = store.propset(&vo, limits, &mut warnings) else {
                continue;
            };
            entries.push(toc_entry(&eps, entries.len() as u32, limits, &mut warnings));
        }
        if !entries.is_empty() && !found_entries {
            toc.sections = dedupe_entries(entries);
            found_entries = true;
        }
    }
    if !found_entries {
        warnings.push(
            WarnKind::Other,
            0,
            "no section entries found in the table of contents",
        );
    }
    warnings.push(
        WarnKind::UnknownProperty,
        root_obj.decl.offset,
        "the table of contents properties NotebookColor, FolderChildFilename, and NotebookElementOrderingID have no PropertyID in the specifications; entries are found by structure",
    );
    Ok(Read {
        value: toc,
        warnings: warnings.finish(),
    })
}

/// A file name as a table of contents entry compares: lowercase, without `.one`.
fn entry_key(name: &str) -> String {
    let lower = name.to_lowercase();
    lower.strip_suffix(".one").unwrap_or(&lower).to_owned()
}

/// One entry per file name. OneNote adds a new entry object for every section when it opens a
/// notebook another program wrote, and the list of the table of contents then holds the old
/// entries followed by the new ones (observed, docs/onenote-write.md section 27). OneNote shows
/// each section once, so the last entry of a name wins: it takes the place of the last one,
/// and it keeps the color of an earlier one when it has none of its own.
fn dedupe_entries(entries: Vec<TocSection>) -> Vec<TocSection> {
    let mut last: HashMap<String, usize> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        if !e.file_name.is_empty() {
            last.insert(entry_key(&e.file_name), i);
        }
    }
    if last.len() + entries.iter().filter(|e| e.file_name.is_empty()).count() == entries.len() {
        return entries;
    }
    let mut colors: HashMap<String, crate::tree::Rgb> = HashMap::new();
    for e in &entries {
        if let Some(c) = e.color {
            colors.insert(entry_key(&e.file_name), c);
        }
    }
    entries
        .into_iter()
        .enumerate()
        .filter(|(i, e)| e.file_name.is_empty() || last.get(&entry_key(&e.file_name)) == Some(i))
        .map(|(_, mut e)| {
            if e.color.is_none() {
                e.color = colors.get(&entry_key(&e.file_name)).copied();
            }
            e
        })
        .collect()
}

/// The name of a section read from the file `file_stem` (its name without `.one`). OneNote
/// names a section after its file: renaming a section in OneNote renames the file and leaves
/// any SectionDisplayName ([MS-ONE] 2.2.91) in it as it was (observed, docs/onenote-write.md
/// section 27). So the display name is used only while it still matches the file name (the
/// file name is the display name with the characters a file name cannot hold replaced);
/// otherwise the file name is the section name.
pub fn section_name_for_file(display: Option<&str>, file_stem: &str) -> Option<String> {
    let stem = file_stem.trim();
    let display = display.map(str::trim).filter(|d| !d.is_empty());
    if stem.is_empty() {
        return display.map(str::to_owned);
    }
    let fold = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    match display {
        Some(d) if fold(d) == fold(stem) => Some(d.to_owned()),
        _ => Some(stem.to_owned()),
    }
}

fn toc_entry(
    eps: &crate::propset::PropSet,
    order: u32,
    limits: &crate::error::Limits,
    warnings: &mut Warnings,
) -> TocSection {
    let guid = eps
        .guid(prop::FILE_IDENTITY_GUID)
        .map(|g| g.to_string())
        .unwrap_or_default();
    let mut file_name = String::new();
    for p in &eps.props {
        if p.id == prop::FILE_IDENTITY_GUID {
            continue;
        }
        if let PropValue::Bytes(b) = &p.value {
            if b.len() >= 4 && b.len() % 2 == 0 {
                let s = crate::propset::decode_wz(b, limits, warnings);
                if !s.is_empty() && !s.chars().any(|c| c.is_control()) {
                    file_name = s;
                    break;
                }
            }
        }
    }
    TocSection {
        guid,
        file_name,
        color: eps
            .u32(crate::observed::ids::prop::SECTION_COLOR)
            .and_then(crate::model::colorref),
        order: eps
            .u32(crate::observed::ids::prop::TOC_ORDER)
            .unwrap_or(order),
    }
}

/// Reaches files by path relative to one folder: sections, their onefiles folders, and
/// nested tables of contents.
pub trait Folder {
    /// Bytes of a file by relative path using `/` separators.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// Every relative path that exists (empty when the caller cannot list).
    fn list(&self) -> Vec<String>;
}

/// Adapter: the onefiles lookup of one section inside a folder.
struct OneFiles<'a> {
    folder: &'a dyn Folder,
    dir: &'a str,
    stem: &'a str,
}

impl Files for OneFiles<'_> {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let rel = if self.dir.is_empty() {
            format!("{}_onefiles/{name}", self.stem)
        } else {
            format!("{}/{}_onefiles/{name}", self.dir, self.stem)
        };
        self.folder.read(&rel)
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name)
}

/// Read a notebook folder: the table of contents and the section files it names, found through
/// `folder`. Sections that fail become `Skipped` entries.
pub fn read_notebook(
    toc_bytes: &[u8],
    folder: &dyn Folder,
    opts: &ReadOptions,
) -> Result<Read<Notebook>> {
    let mut warnings = Warnings::new(opts.limits.max_warnings);
    let toc = read_toc(toc_bytes, opts)?;
    warnings.extend(toc.warnings.clone());
    let all = folder.list();
    let (entries, groups) = assemble(Some(&toc.value), "", &all, folder, opts, &mut warnings, 0);
    Ok(Read {
        value: Notebook {
            name: None,
            color: toc.value.color,
            entries,
            groups,
        },
        warnings: warnings.finish(),
    })
}

/// A folder name that is never a section group: a dot folder and OneNote's own recycle bin
/// (`OneNote_RecycleBin`). A table of contents entry with such a name is ignored too.
fn hidden_name(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case("OneNote_RecycleBin")
}

/// Sections of one folder (in table of contents order, then any others by name) and its
/// section groups (subfolders with their own table of contents, ordered by name).
fn assemble(
    toc: Option<&Toc>,
    dir: &str,
    all: &[String],
    folder: &dyn Folder,
    opts: &ReadOptions,
    warnings: &mut Warnings,
    depth: usize,
) -> (Vec<NotebookEntry>, Vec<SectionGroup>) {
    let prefix = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    // Files directly in this folder.
    let here: BTreeSet<&str> = all
        .iter()
        .filter_map(|p| p.strip_prefix(prefix.as_str()))
        .filter(|rest| !rest.contains('/'))
        .collect();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut entries = Vec::new();
    let mut group_colors: BTreeMap<String, Option<crate::tree::Rgb>> = BTreeMap::new();
    let mut file_guids: Option<Vec<String>> = None;
    if let Some(toc) = toc {
        for s in toc.sections.iter().filter(|s| !hidden_name(&s.file_name)) {
            let candidates = [s.file_name.clone(), format!("{}.one", s.file_name)];
            // The file as the folder spells it (names compare ignoring case, as on Windows).
            let found: Option<String> = candidates.iter().filter(|c| !c.is_empty()).find_map(|c| {
                if here.is_empty() {
                    return Some(c.clone());
                }
                here.get(c.as_str())
                    .or_else(|| here.iter().find(|h| h.eq_ignore_ascii_case(c)))
                    .map(|h| (*h).to_owned())
            });
            let found = found.as_ref();
            if found.is_some_and(|name| used.contains(name)) {
                // Two entries for one file: the section is read once.
                continue;
            }
            let mut chosen: Option<(String, Vec<u8>)> = None;
            if let Some(name) = found {
                if let Some(b) = folder.read(&join(dir, name)) {
                    chosen = Some((name.clone(), b));
                }
            }
            if chosen.is_none()
                && !here.is_empty()
                && renamed(&s.guid, &here, dir, folder, &mut file_guids)
            {
                // The entry names a file that is gone, and its section file is here under
                // another name (renamed in OneNote): that file is the section, read below.
                continue;
            }
            match chosen {
                Some((name, bytes)) => {
                    used.insert(name.clone());
                    entries.push(read_one(
                        s.color, &bytes, dir, &name, folder, opts, warnings,
                    ));
                }
                None if is_group_dir(all, dir, &s.file_name) => {
                    // A section group (observed): its entry names the folder and carries the
                    // group color. The folder is read below.
                    group_colors.insert(s.file_name.clone(), s.color);
                }
                None => entries.push(NotebookEntry::Skipped(SkippedSection {
                    name: s.file_name.clone(),
                    error: ReadError::new(
                        ReadErrorKind::BadReference,
                        0,
                        "section file named by the table of contents was not supplied",
                    ),
                })),
            }
        }
    }
    // Sections the table of contents did not list.
    for name in &here {
        if !name.to_lowercase().ends_with(".one") || used.contains(*name) {
            continue;
        }
        if toc.is_some() {
            warnings.push(
                WarnKind::Other,
                0,
                format!("section file {name} is not in the table of contents; added at the end"),
            );
        }
        if let Some(bytes) = folder.read(&join(dir, name)) {
            entries.push(read_one(None, &bytes, dir, name, folder, opts, warnings));
        }
    }
    // Section groups: subfolders that hold their own table of contents.
    let mut groups = Vec::new();
    if depth < MAX_GROUP_DEPTH {
        let mut subdirs: BTreeMap<String, ()> = BTreeMap::new();
        for p in all {
            let Some(rest) = p.strip_prefix(prefix.as_str()) else {
                continue;
            };
            if let Some((first, tail)) = rest.split_once('/') {
                if !hidden_name(first)
                    && !tail.contains('/')
                    && tail.to_lowercase().ends_with(".onetoc2")
                {
                    subdirs.insert(first.to_string(), ());
                }
            }
        }
        for name in subdirs.keys() {
            let sub = join(dir, name);
            let toc_path = all
                .iter()
                .find(|p| {
                    p.strip_prefix(format!("{sub}/").as_str())
                        .is_some_and(|t| !t.contains('/') && t.to_lowercase().ends_with(".onetoc2"))
                })
                .cloned();
            let sub_toc = toc_path
                .and_then(|p| folder.read(&p))
                .and_then(|b| read_toc(&b, opts).ok())
                .map(|r| {
                    warnings.extend(r.warnings);
                    r.value
                });
            let (e, g) = assemble(
                sub_toc.as_ref(),
                &sub,
                all,
                folder,
                opts,
                warnings,
                depth + 1,
            );
            groups.push(SectionGroup {
                name: name.clone(),
                color: group_colors.get(name).copied().flatten(),
                entries: e,
                groups: g,
            });
        }
    }
    (entries, groups)
}

/// Whether a `.one` file of this folder carries `guid` as its guidFile ([MS-ONESTORE] 2.3.1):
/// the section of a table of contents entry whose file was renamed. The GUIDs of the folder's
/// files are read once, on the first call.
fn renamed(
    guid: &str,
    here: &BTreeSet<&str>,
    dir: &str,
    folder: &dyn Folder,
    cache: &mut Option<Vec<String>>,
) -> bool {
    if guid.is_empty() {
        return false;
    }
    let guids = cache.get_or_insert_with(|| {
        here.iter()
            .filter(|n| n.to_lowercase().ends_with(".one"))
            .filter_map(|n| folder.read(&join(dir, n)))
            .filter(|b| sniff(b) == FileKind::Section)
            .filter_map(|b| {
                let g: [u8; 16] = b.get(16..32)?.try_into().ok()?;
                Some(crate::guid::Guid(g).to_string())
            })
            .collect()
    });
    guids.iter().any(|g| g.eq_ignore_ascii_case(guid))
}

/// Whether `name` is a subfolder of `dir` that holds files (a section group, observed).
fn is_group_dir(all: &[String], dir: &str, name: &str) -> bool {
    if name.is_empty() || name.contains('/') {
        return false;
    }
    let sub = format!("{}/", join(dir, name));
    all.iter().any(|p| p.starts_with(sub.as_str()))
}

fn read_one(
    toc_color: Option<crate::tree::Rgb>,
    bytes: &[u8],
    dir: &str,
    name: &str,
    folder: &dyn Folder,
    opts: &ReadOptions,
    warnings: &mut Warnings,
) -> NotebookEntry {
    let files = OneFiles {
        folder,
        dir,
        stem: stem(name),
    };
    match read_section(bytes, &files, opts) {
        Ok(r) => {
            warnings.extend(r.warnings);
            let mut section = r.value;
            if section.color.is_none() {
                section.color = toc_color;
            }
            // A real section file has no SectionDisplayName (observed): OneNote shows the file
            // name without its extension as the section name, also after a rename that left
            // an older display name in the file.
            section.display_name =
                section_name_for_file(section.display_name.as_deref(), stem(name));
            NotebookEntry::Section(Box::new(section))
        }
        Err(e) => {
            warnings.push(
                WarnKind::SkippedSection,
                e.offset,
                format!("section {name} could not be read: {e}"),
            );
            NotebookEntry::Skipped(SkippedSection {
                name: name.to_string(),
                error: e,
            })
        }
    }
}

struct PackageFolder {
    files: HashMap<String, Vec<u8>>,
}

impl Folder for PackageFolder {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }

    fn list(&self) -> Vec<String> {
        let mut v: Vec<String> = self.files.keys().cloned().collect();
        v.sort();
        v
    }
}

/// Read a `.onepkg`: unpack the cabinet in memory, find the notebook table of contents by
/// content, and read the notebook (docs/onenote-import.md sections 4.1 and 4.3).
pub fn read_package(bytes: &[u8], opts: &ReadOptions) -> Result<Read<Notebook>> {
    let mut warnings = Warnings::new(opts.limits.max_warnings);
    if sniff(bytes) != FileKind::Cab {
        return Err(ReadError::new(
            ReadErrorKind::BadCab,
            0,
            "package is not a Cabinet file",
        ));
    }
    let entries: Vec<CabEntry> = read_cab(bytes, &opts.limits, &mut warnings)?;
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for e in entries {
        files.insert(e.path, e.data);
    }
    let folder = PackageFolder { files };
    let all = folder.list();
    // The root notebook folder holds the shallowest table of contents.
    let root_toc = all
        .iter()
        .filter(|p| p.to_lowercase().ends_with(".onetoc2"))
        .min_by_key(|p| (p.matches('/').count(), (*p).clone()))
        .cloned();
    let (dir, toc) = match &root_toc {
        Some(p) => {
            let dir = p
                .rsplit_once('/')
                .map(|(d, _)| d.to_string())
                .unwrap_or_default();
            let toc = folder.read(p).and_then(|b| match read_toc(&b, opts) {
                Ok(r) => {
                    warnings.extend(r.warnings);
                    Some(r.value)
                }
                Err(e) => {
                    warnings.push(
                        WarnKind::SkippedSection,
                        e.offset,
                        format!("table of contents {p} could not be read: {e}"),
                    );
                    None
                }
            });
            (dir, toc)
        }
        None => {
            // One section needs no order, so a package of one section is not worth a line.
            let sections = all
                .iter()
                .filter(|p| p.to_lowercase().ends_with(".one"))
                .count();
            if sections > 1 {
                warnings.push(
                    WarnKind::Other,
                    0,
                    "the package has no table of contents; sections are read in name order",
                );
            }
            (String::new(), None)
        }
    };
    // Entries that are neither sections nor tables of contents are listed as skipped.
    let skipped = all
        .iter()
        .filter(|p| {
            let l = p.to_lowercase();
            !l.ends_with(".one") && !l.ends_with(".onetoc2") && !l.ends_with(".onebin")
        })
        .count();
    if skipped > 0 {
        warnings.push(
            WarnKind::SkippedSection,
            0,
            format!("{skipped} package entries are not sections or tables of contents"),
        );
    }
    let name = if dir.is_empty() {
        None
    } else {
        dir.rsplit('/').next().map(str::to_string)
    };
    let (entries, groups) = assemble(toc.as_ref(), &dir, &all, &folder, opts, &mut warnings, 0);
    Ok(Read {
        value: Notebook {
            name,
            color: toc.as_ref().and_then(|t| t.color),
            entries,
            groups,
        },
        warnings: warnings.finish(),
    })
}
