//! The notebook level: names, order, levels, page links, and the entry points
//! (docs/onenote-import.md section 5, rows "Notebook", "Section group", "Section", "Page").

use std::collections::HashMap;

use notecraft_markdown::TagSet;
use notecraft_onenote::tree::{Notebook, NotebookEntry, Page, Section, SectionGroup};
use notecraft_onenote::{ReadErrorKind, ReadWarning, WarnKind};
use notecraft_storage::paths::{page_file_name, sanitize_file_name};

use crate::ctx::Shared;
use crate::links::PageLinks;
use crate::output::{
    ImportGroup, ImportNode, ImportPage, ImportSection, Imported, Summary, Unread,
};
use crate::page::{map_page, Planned};
use crate::report::{Kind, Report, Scope};
use crate::tags::Tags;
use crate::util::{clean_name, clip, is_hollow_stem, rgb, Taken};

/// The name of the report page and its section.
pub const REPORT_NAME: &str = "Import report";
/// The name of a page whose title has no text.
const UNTITLED: &str = "Untitled Page";
/// Deepest group nesting followed.
const MAX_GROUPS: usize = 16;

/// What the caller says about the import.
#[derive(Clone, Debug)]
pub struct ImportOptions {
    /// The notebook name (the file or folder name the caller read).
    pub notebook_name: String,
    /// Named in the report ("Imported from ...").
    pub source_name: String,
    /// The gallery of the session; the import adds the custom tags the notebook needs.
    pub tags: TagSet,
    /// The name to give a section that has none (a single `.one` file: its file name).
    pub fallback_section_name: Option<String>,
    /// Put the "Import report" section first (an import into a new notebook). A notebook that
    /// stays in OneNote format has no report page: its pages are the file's pages.
    pub report_page: bool,
}

struct PPage<'a> {
    page: &'a Page,
    stem: String,
    title: String,
    level: u8,
    /// `Section / Title`, for the report.
    display: String,
    target: Option<String>,
}

enum PNode<'a> {
    Section {
        dir: String,
        name: String,
        color: Option<u32>,
        pages: Vec<PPage<'a>>,
        section: &'a Section,
        path: Vec<String>,
    },
    Group {
        dir: String,
        name: String,
        children: Vec<PNode<'a>>,
    },
}

struct Planner<'a> {
    report: Report,
    summary: Summary,
    unread: Vec<Unread>,
    unnamed: usize,
    fallback: Option<String>,
    marker: std::marker::PhantomData<&'a ()>,
}

/// The folder name for a section or group: the sanitized name, or `fallback` when the name has
/// nothing readable left.
fn dir_name(name: &str, fallback: &str) -> String {
    let dir = sanitize_file_name(name);
    if is_hollow_stem(&dir) {
        fallback.to_owned()
    } else {
        dir
    }
}

fn bad_in_link(s: &str) -> bool {
    s.contains(['[', ']', '|'])
}

impl<'a> Planner<'a> {
    fn plan_entries(
        &mut self,
        entries: &'a [NotebookEntry],
        groups: &'a [SectionGroup],
        path: &[String],
        taken: &mut Taken,
        depth: usize,
    ) -> Vec<PNode<'a>> {
        let mut out = Vec::new();
        for entry in entries {
            match entry {
                NotebookEntry::Skipped(s) => {
                    self.summary.skipped_sections += 1;
                    self.unread.push(Unread {
                        what: s.name.clone(),
                        section: true,
                        reason: if s.error.kind == ReadErrorKind::Encrypted {
                            "password protected".to_owned()
                        } else {
                            s.error.to_string()
                        },
                    });
                    if s.error.kind == ReadErrorKind::Encrypted {
                        self.report
                            .add(Scope::Section(s.name.clone()), Kind::SectionEncrypted, "");
                    } else {
                        self.report.add(
                            Scope::Section(s.name.clone()),
                            Kind::SectionUnreadable,
                            s.error.to_string(),
                        );
                    }
                }
                NotebookEntry::Section(section) => {
                    out.push(self.plan_section(section, path, taken));
                }
            }
        }
        if depth < MAX_GROUPS {
            for g in groups {
                self.summary.groups += 1;
                let name = clean_name(&g.name).unwrap_or_else(|| "Section group".to_owned());
                let dir = taken.claim(&dir_name(&name, "Section group"));
                let mut sub_path = path.to_vec();
                sub_path.push(dir.clone());
                let mut inner = Taken::default();
                let children =
                    self.plan_entries(&g.entries, &g.groups, &sub_path, &mut inner, depth + 1);
                out.push(PNode::Group {
                    dir,
                    name,
                    children,
                });
            }
        }
        out
    }

    fn plan_section(
        &mut self,
        section: &'a Section,
        path: &[String],
        taken: &mut Taken,
    ) -> PNode<'a> {
        let named = section.display_name.as_deref().and_then(clean_name);
        let name = match named {
            Some(n) => n,
            None => match self.fallback.take() {
                Some(f) => f,
                None => {
                    self.unnamed += 1;
                    format!("Section {}", self.unnamed)
                }
            },
        };
        let dir = taken.claim(&dir_name(&name, "Section"));
        let mut sec_path = path.to_vec();
        sec_path.push(dir.clone());
        let mut stems = Taken::default();
        let mut pages: Vec<PPage<'a>> = Vec::new();
        let mut prev_level = 0u8;
        for page in &section.pages {
            // A title made of ink (object characters only) has no text: "Untitled Page".
            let title = clean_name(&page.title).unwrap_or_else(|| UNTITLED.to_owned());
            let display = format!("{name} / {title}");
            let skip = |me: &mut Self, kind: Kind, detail: String| {
                me.report.add(
                    Scope::Page {
                        path: display.clone(),
                        link: None,
                    },
                    kind,
                    detail,
                );
            };
            if page.deleted {
                self.summary.deleted_pages += 1;
                skip(self, Kind::PageDeleted, String::new());
                continue;
            }
            if page.conflict {
                self.summary.conflict_pages += 1;
                skip(self, Kind::PageConflict, String::new());
                continue;
            }
            if page.encrypted {
                self.summary.failed_pages += 1;
                self.unread.push(Unread {
                    what: display.clone(),
                    section: false,
                    reason: "password protected".to_owned(),
                });
                skip(self, Kind::PageEncrypted, String::new());
                continue;
            }
            if let Some(e) = &page.unreadable {
                self.summary.failed_pages += 1;
                self.unread.push(Unread {
                    what: display.clone(),
                    section: false,
                    reason: e.to_string(),
                });
                skip(self, Kind::PageUnreadable, e.to_string());
                continue;
            }
            let file = page_file_name(&title, "notecraft");
            let base = file.strip_suffix(".notecraft").unwrap_or(&file);
            // A name of only substitute characters tells nothing: use the untitled name.
            let base = if is_hollow_stem(base) { UNTITLED } else { base };
            let stem = stems.claim(base);
            let wanted = page.level.saturating_sub(1).min(2);
            let level = if pages.is_empty() {
                0
            } else {
                wanted.min(prev_level.saturating_add(1))
            };
            prev_level = level;
            pages.push(PPage {
                page,
                stem,
                title,
                level,
                display,
                target: None,
            });
        }
        PNode::Section {
            dir,
            name,
            color: section.color.map(rgb),
            pages,
            section,
            path: sec_path,
        }
    }
}

/// How many pages have each (lowercase) page name, over the whole notebook.
fn count_stems(nodes: &[PNode<'_>], counts: &mut HashMap<String, usize>) {
    for n in nodes {
        match n {
            PNode::Section { pages, .. } => {
                for p in pages {
                    *counts.entry(p.stem.to_lowercase()).or_default() += 1;
                }
            }
            PNode::Group { children, .. } => count_stems(children, counts),
        }
    }
}

/// Give every page its `[[...]]` target (docs/markdown.md section 5.2: the name when it is
/// unique, else the path) and register it by GUID.
fn set_targets(nodes: &mut [PNode<'_>], counts: &HashMap<String, usize>, links: &mut PageLinks) {
    for n in nodes {
        match n {
            PNode::Section { pages, path, .. } => {
                for p in pages {
                    let unique = counts.get(&p.stem.to_lowercase()).copied().unwrap_or(0) <= 1;
                    let target = if unique {
                        p.stem.clone()
                    } else {
                        format!("{}/{}", path.join("/"), p.stem)
                    };
                    if !bad_in_link(&target) {
                        if let Some(g) = &p.page.guid {
                            links.insert(g, target.clone());
                            links.add_form(g, p.stem.clone());
                            let long = format!("{}/{}", path.join("/"), p.stem);
                            if !bad_in_link(&long) {
                                links.add_form(g, long);
                            }
                        }
                        p.target = Some(target);
                    }
                }
            }
            PNode::Group { children, .. } => set_targets(children, counts, links),
        }
    }
}

fn map_nodes(shared: &mut Shared, nodes: Vec<PNode<'_>>) -> Vec<ImportNode> {
    let mut out = Vec::new();
    for n in nodes {
        match n {
            PNode::Group {
                dir,
                name,
                children,
            } => {
                let children = map_nodes(shared, children);
                out.push(ImportNode::Group(ImportGroup {
                    dir,
                    name,
                    children,
                }));
            }
            PNode::Section {
                dir,
                name,
                color,
                pages,
                section,
                ..
            } => {
                shared.summary.sections += 1;
                note_reader(
                    &mut shared.report,
                    Scope::Section(name.clone()),
                    &section.warnings,
                );
                let mut mapped = Vec::new();
                for p in pages {
                    shared.summary.pages += 1;
                    mapped.push(map_page(
                        shared,
                        Planned {
                            page: p.page,
                            stem: p.stem,
                            title: p.title,
                            level: p.level,
                            scope: Scope::Page {
                                path: p.display,
                                link: p.target,
                            },
                        },
                    ));
                }
                out.push(ImportNode::Section(ImportSection {
                    dir,
                    name,
                    color,
                    guid: Some(section.guid.clone()).filter(|g| !g.is_empty()),
                    pages: mapped,
                }));
            }
        }
    }
    out
}

/// Put reader warnings that matter to the person into the report.
fn note_reader(report: &mut Report, scope: Scope, warnings: &[ReadWarning]) {
    for w in warnings {
        match w.kind {
            WarnKind::UnknownProperty
            | WarnKind::SkippedSection
            | WarnKind::TooManyWarnings
            | WarnKind::DeletedPage
            | WarnKind::ConflictPage => {}
            kind => report.add(
                scope.clone(),
                Kind::Reader,
                format!("{kind:?}: {}", clip(&w.detail, 160)),
            ),
        }
    }
}

fn run(
    entries: &[NotebookEntry],
    groups: &[SectionGroup],
    reader_warnings: &[ReadWarning],
    opts: ImportOptions,
) -> Imported {
    let mut planner = Planner {
        report: Report::default(),
        summary: Summary::default(),
        unread: Vec::new(),
        unnamed: 0,
        fallback: opts.fallback_section_name.clone(),
        marker: std::marker::PhantomData,
    };
    let mut top = Taken::default();
    // The report page is the first thing in the notebook.
    let report_dir = opts.report_page.then(|| top.claim(REPORT_NAME));
    let mut plan = planner.plan_entries(entries, groups, &[], &mut top, 0);
    let mut counts = HashMap::new();
    count_stems(&plan, &mut counts);
    let mut links = PageLinks::default();
    set_targets(&mut plan, &counts, &mut links);
    if planner.summary.groups > 0 {
        planner.report.add(
            Scope::Notebook,
            Kind::Groups,
            format!("{} section groups, ordered by name", planner.summary.groups),
        );
    }
    note_reader(&mut planner.report, Scope::Notebook, reader_warnings);
    let unread = std::mem::take(&mut planner.unread);
    let mut shared = Shared {
        tags: Tags::new(opts.tags),
        report: planner.report,
        links,
        summary: planner.summary,
    };
    let mut nodes = map_nodes(&mut shared, plan);
    let Shared {
        tags,
        report,
        summary,
        ..
    } = shared;
    let (tag_set, custom_tags) = tags.finish();
    let mut summary = summary;
    summary.custom_tags = custom_tags.len();
    let text = report.render(&opts.source_name, &summary);
    let mut all = Vec::new();
    if let Some(report_dir) = report_dir {
        all.push(ImportNode::Section(ImportSection {
            dir: report_dir,
            name: REPORT_NAME.to_owned(),
            color: None,
            guid: None,
            pages: vec![ImportPage {
                file: format!("{REPORT_NAME}.md"),
                title: REPORT_NAME.to_owned(),
                level: 0,
                text,
                attachments: Vec::new(),
                guid: None,
            }],
        }));
    }
    all.append(&mut nodes);
    Imported {
        name: opts.notebook_name,
        nodes: all,
        tags: tag_set,
        custom_tags,
        summary,
        has_findings: !report.is_empty(),
        unread,
    }
}

/// Map a whole notebook. `reader_warnings` are the warnings the reader returned with it.
pub fn import_notebook(
    nb: &Notebook,
    reader_warnings: &[ReadWarning],
    opts: ImportOptions,
) -> Imported {
    run(&nb.entries, &nb.groups, reader_warnings, opts)
}

/// Map one section (a single `.one` file) as a notebook of one section.
pub fn import_section(
    section: &Section,
    reader_warnings: &[ReadWarning],
    opts: ImportOptions,
) -> Imported {
    let entries = [NotebookEntry::Section(Box::new(section.clone()))];
    run(&entries, &[], reader_warnings, opts)
}
