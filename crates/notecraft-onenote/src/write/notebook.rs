//! Notebook writer: a [`Notebook`] as the files of a notebook folder, and as a `.onepkg`.
//!
//! The layout follows what OneNote packs (observed): `Open Notebook.onetoc2` at the top and in
//! every section group folder, section files next to it. docs/onenote-write.md section 1.7.

use super::cabw::{write_cab, Pack, PackEntry};
use super::emit::write_section;
use super::ids::{Fingerprint, IdSource};
use super::toc::write_toc;
use super::{NoteKind, WriteNote, WriteOptions, WriteResult, Written};
use crate::guid::Guid;
use crate::tree::{Notebook, NotebookEntry, Section, SectionGroup, Toc, TocSection};
use std::collections::HashSet;

/// The name of a table of contents file inside a notebook folder (observed).
pub const TOC_NAME: &str = "Open Notebook.onetoc2";
const MAX_GROUP_DEPTH: usize = 16;

fn file_safe(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_end_matches('.').trim().to_owned();
    if s.is_empty() {
        "Section".into()
    } else {
        s.chars().take(100).collect()
    }
}

fn unique(base: &str, ext: &str, used: &mut HashSet<String>) -> String {
    let mut n = 1usize;
    loop {
        let name = if n == 1 {
            format!("{base}{ext}")
        } else {
            format!("{base} ({n}){ext}")
        };
        if used.insert(name.to_lowercase()) {
            return name;
        }
        n += 1;
    }
}

/// The file names the sections of one folder get, in order, as [`notebook_files`] writes them
/// (a name made safe for a file system, numbered when it repeats). A page link needs the file
/// name of the section it points to before the files are written.
pub fn section_file_names(names: &[&str]) -> Vec<String> {
    let mut used: HashSet<String> = HashSet::new();
    used.insert(TOC_NAME.to_lowercase());
    names
        .iter()
        .map(|n| unique(&file_safe(n), ".one", &mut used))
        .collect()
}

struct Ctx<'a> {
    opts: &'a WriteOptions,
    counter: u64,
    entries: Vec<PackEntry>,
    notes: Vec<WriteNote>,
}

impl Ctx<'_> {
    fn next_opts(&mut self) -> WriteOptions {
        self.counter += 1;
        WriteOptions {
            seed: self
                .opts
                .seed
                .wrapping_add(self.counter.wrapping_mul(0x0100_0193)),
            page_detail: self.opts.page_detail,
            link_layout: self.opts.link_layout,
        }
    }

    fn folder(
        &mut self,
        prefix: &str,
        entries: &[NotebookEntry],
        groups: &[SectionGroup],
        color: Option<crate::tree::Rgb>,
        depth: usize,
    ) -> WriteResult<Guid> {
        let mut used: HashSet<String> = HashSet::new();
        used.insert(TOC_NAME.to_lowercase());
        let mut toc = Toc {
            color,
            ..Toc::default()
        };
        let mut ids = IdSource::new(self.next_opts().seed);
        let toc_guid = ids.guid();
        toc.guid_file = toc_guid.to_string();
        for (i, e) in entries.iter().enumerate() {
            match e {
                NotebookEntry::Section(s) => {
                    let mut sec: Section = (**s).clone();
                    let g = Guid::parse(&sec.guid).unwrap_or_else(|| ids.guid());
                    sec.guid = g.to_string();
                    let base = file_safe(
                        sec.display_name
                            .clone()
                            .unwrap_or_else(|| format!("Section {}", i + 1))
                            .as_str(),
                    );
                    let name = unique(&base, ".one", &mut used);
                    let o = self.next_opts();
                    let w = write_section(&sec, &o)?;
                    self.notes.extend(w.notes);
                    self.entries.push(PackEntry {
                        path: format!("{prefix}{name}"),
                        data: w.bytes,
                    });
                    toc.sections.push(TocSection {
                        guid: sec.guid.clone(),
                        file_name: name,
                        color: sec.color,
                        order: toc.sections.len() as u32,
                    });
                }
                NotebookEntry::Skipped(sk) => self.notes.push(WriteNote {
                    kind: NoteKind::Dropped,
                    where_: sk.name.clone(),
                    detail: "a section that could not be read was not written".into(),
                }),
            }
        }
        for g in groups {
            if depth >= MAX_GROUP_DEPTH {
                self.notes.push(WriteNote {
                    kind: NoteKind::Dropped,
                    where_: g.name.clone(),
                    detail: "section groups nested too deeply".into(),
                });
                continue;
            }
            let name = unique(&file_safe(&g.name), "", &mut used);
            let sub = format!("{prefix}{name}/");
            let gg = self.folder(&sub, &g.entries, &g.groups, g.color, depth + 1)?;
            toc.sections.push(TocSection {
                guid: gg.to_string(),
                file_name: name,
                color: g.color,
                order: toc.sections.len() as u32,
            });
        }
        let o = self.next_opts();
        let w = write_toc(&toc, &o)?;
        self.entries.push(PackEntry {
            path: format!("{prefix}{TOC_NAME}"),
            data: w.bytes,
        });
        Ok(toc_guid)
    }
}

fn entries_fingerprint(f: &mut Fingerprint, entries: &[NotebookEntry], groups: &[SectionGroup]) {
    for e in entries.iter().take(1000) {
        match e {
            NotebookEntry::Section(s) => {
                f.str(s.display_name.as_deref().unwrap_or(""));
                f.num(s.pages.len() as i64);
                for p in s.pages.iter().take(100) {
                    f.str(&p.title);
                }
            }
            NotebookEntry::Skipped(sk) => {
                f.str(&sk.name);
            }
        }
    }
    for g in groups.iter().take(1000) {
        f.str(&g.name);
        entries_fingerprint(f, &g.entries, &g.groups);
    }
}

fn notebook_fingerprint(nb: &Notebook) -> u64 {
    let mut f = Fingerprint::default();
    f.str(nb.name.as_deref().unwrap_or(""));
    entries_fingerprint(&mut f, &nb.entries, &nb.groups);
    f.value()
}

/// The files of a notebook folder: a table of contents, the sections, and the section group
/// folders, each with its own table of contents. Paths use `/`.
pub fn notebook_files(
    nb: &Notebook,
    opts: &WriteOptions,
) -> WriteResult<(Vec<PackEntry>, Vec<WriteNote>)> {
    // The notebook's own identifiers (and its sections') depend on what it holds, so two
    // notebooks written with the default seed do not share table of contents or section GUIDs.
    let mixed = WriteOptions {
        seed: opts.seed ^ notebook_fingerprint(nb),
        page_detail: opts.page_detail,
        link_layout: opts.link_layout,
    };
    let mut cx = Ctx {
        opts: &mixed,
        counter: 0,
        entries: Vec::new(),
        notes: Vec::new(),
    };
    cx.folder("", &nb.entries, &nb.groups, nb.color, 0)?;
    // Order (observed in a package OneNote made): the sections of a folder, then its section
    // group folders (each in the same order), then the folder's own table of contents last.
    let entries = cx.entries;
    Ok((entries, cx.notes))
}

/// A `.onepkg` Cabinet holding the notebook.
pub fn write_package(nb: &Notebook, opts: &WriteOptions, pack: Pack) -> WriteResult<Written> {
    let (entries, notes) = notebook_files(nb, opts)?;
    Ok(Written {
        bytes: write_cab(&entries, pack)?,
        notes,
    })
}
