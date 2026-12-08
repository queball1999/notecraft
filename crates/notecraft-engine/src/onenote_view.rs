//! A notebook stored in OneNote format, shown the way the folder reader shows a Markdown one
//! (docs/onenote-write.md section 22.7). The command line and the MCP server work on
//! `NotebookTree`, pages named by path, and page text; this builds those from a headless
//! session that opened the folder through `file.open_notebook`, so the page ids are the
//! session's own and every engine command works on them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use notecraft_model::{Section, SectionNode};
use notecraft_storage::{
    NotebookConfig, NotebookTree, PageEntry, PageKind, SectionConfig, SectionEntry, TreeNode,
};

use crate::cmd::Registry;
use crate::session::Session;

/// Most pages read.
const MAX_PAGES: usize = 20_000;

/// What the view holds.
pub struct OneNoteView {
    /// The sections and pages as a folder scan would list them. A page's `rel_path` is
    /// `<section path>/<title>.md`, made unique; it is a name to show and to look up, not a
    /// file.
    pub tree: NotebookTree,
    /// The session page id of each page, by `rel_path`.
    pub page_ids: BTreeMap<String, String>,
    /// The session section id of each section, by section path.
    pub section_ids: BTreeMap<String, String>,
    /// The markdown of each page, by session page id.
    pub texts: BTreeMap<String, String>,
    /// Sections that could not be read, and the like.
    pub warnings: Vec<String>,
}

fn file_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "Untitled".to_owned()
    } else {
        cleaned.to_owned()
    }
}

fn section_entry(
    section: &Section,
    dir: &str,
    taken: &mut BTreeMap<String, String>,
    view_ids: &mut BTreeMap<String, String>,
) -> SectionEntry {
    let rel = if dir.is_empty() {
        file_name(&section.name)
    } else {
        format!("{dir}/{}", file_name(&section.name))
    };
    view_ids.insert(rel.clone(), section.id.clone());
    let mut pages = Vec::new();
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    for page in &section.pages {
        let stem = file_name(&page.title);
        let n = used.entry(stem.to_lowercase()).or_insert(0);
        *n += 1;
        let unique = if *n == 1 {
            stem.clone()
        } else {
            format!("{stem} ({n})")
        };
        let file = format!("{unique}.md");
        let rel_path = format!("{rel}/{file}");
        taken.insert(rel_path.clone(), page.id.clone());
        pages.push(PageEntry {
            rel_path,
            file_name: file,
            title: page.title.clone(),
            level: page.level,
            collapsed: page.collapsed,
            kind: PageKind::Markdown,
        });
    }
    SectionEntry {
        rel_path: rel,
        name: section.name.clone(),
        color: Some(section.color),
        pages,
        config: SectionConfig::default(),
    }
}

fn nodes_of(
    nodes: &[SectionNode],
    dir: &str,
    page_ids: &mut BTreeMap<String, String>,
    section_ids: &mut BTreeMap<String, String>,
) -> Vec<TreeNode> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            SectionNode::Section(s) => {
                out.push(TreeNode::Section(section_entry(
                    s,
                    dir,
                    page_ids,
                    section_ids,
                )));
            }
            SectionNode::Group(g) => {
                let rel = if dir.is_empty() {
                    file_name(&g.name)
                } else {
                    format!("{dir}/{}", file_name(&g.name))
                };
                let children = nodes_of(&g.children, &rel, page_ids, section_ids);
                out.push(TreeNode::Group(notecraft_storage::GroupEntry {
                    rel_path: rel,
                    name: g.name.clone(),
                    color: None,
                    children,
                    config: SectionConfig::default(),
                }));
            }
        }
    }
    out
}

/// Open the notebook folder `root` (stored in OneNote format) headlessly and list it.
/// `Err` is a plain message for the person.
pub fn open_view(root: &Path) -> Result<OneNoteView, String> {
    let mut session = open_session(root)?;
    let registry = Registry::builtin();
    let Some(notebook) = session.notebooks().first().cloned() else {
        return Err("the notebook has no sections".to_owned());
    };
    let mut page_ids = BTreeMap::new();
    let mut section_ids = BTreeMap::new();
    let nodes = nodes_of(&notebook.sections, "", &mut page_ids, &mut section_ids);
    let mut texts = BTreeMap::new();
    let mut warnings = Vec::new();
    for (n, id) in page_ids.values().enumerate() {
        if n >= MAX_PAGES {
            warnings.push(format!("only the first {MAX_PAGES} pages were read"));
            break;
        }
        if registry
            .run(
                &mut session,
                "nav.page.select",
                serde_json::json!({ "id": id }),
            )
            .is_err()
        {
            continue;
        }
        session.load_current_page();
        if let Some(text) = session.page_text(id) {
            texts.insert(id.clone(), text.to_owned());
        }
    }
    let tree = NotebookTree {
        root: PathBuf::from(root),
        id: notebook.id.clone(),
        name: notebook.name.clone(),
        color: Some(notebook.color),
        nodes,
        config: NotebookConfig::default(),
        warnings: Vec::new(),
        entry_count: page_ids.len(),
    };
    Ok(OneNoteView {
        tree,
        page_ids,
        section_ids,
        texts,
        warnings,
    })
}

/// A headless session with the notebook folder `root` open (`file.open_notebook`).
pub fn open_session(root: &Path) -> Result<Session, String> {
    let mut session = Session::new();
    Registry::builtin()
        .run(
            &mut session,
            "file.open_notebook",
            serde_json::json!({ "path": root.to_string_lossy() }),
        )
        .map_err(|e| e.to_string())?;
    Ok(session)
}
