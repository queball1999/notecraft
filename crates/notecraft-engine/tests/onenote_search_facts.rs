//! Search by note tag, by attachment, and by page link in a notebook stored in OneNote format
//! (docs/onenote-write.md section 23, build_plan/05 PR 3.21 step c). One fixture is opened as a
//! Markdown folder and again after it is converted, and both give the same Find Tags items,
//! the same attachment hits, and the same backlinks. Every test injects its own data folder.
//!
//! Page links `[[Page]]` and file attachments that are not pictures are written to a OneNote
//! file as text (docs/onenote-write.md 3.7), so the fixture adds them to the pages of the
//! converted notebook in the session, the way a person typing them would.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::search::index_notebook;
use notecraft_engine::session::Session;
use notecraft_onenote::tree::{ElementContent, Notebook, NotebookEntry, OutlineChild, PageContent};
use notecraft_onenote::write::notebook::notebook_files;
use notecraft_onenote::write::WriteOptions;
use notecraft_onenote_export::{export_section, ExportPage, ExportReport, ExportSection, NoMedia};
use notecraft_storage::index::{Index, TagScope};
use notecraft_storage::meta::override_data_dir;
use notecraft_storage::{index_path, write_storage_kind, StorageKind};
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .map_err(|e| e.to_string())
}

const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n";

/// What a page that links to `Plan` and carries the PDF says.
const LIST_LINKS: &str = "See [[Plan]].\n\n[budget.pdf](attachments/ab12cd-budget.pdf)\n";

fn fixture(dir: &Path, with_links: bool) {
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::create_dir_all(dir.join("Home/attachments")).unwrap();
    let list = if with_links {
        format!("# List\n\nMilk and bread.\n\n{LIST_LINKS}")
    } else {
        "# List\n\nMilk and bread.\n".to_owned()
    };
    for (rel, text) in [
        (
            "Work/Plan.md",
            "# Plan\n\n#important call the vendor\n\n- [ ] buy a tent\n",
        ),
        ("Work/Notes.md", "# Notes\n\nSecond page. #idea\n"),
        ("Home/List.md", list.as_str()),
    ] {
        fs::write(dir.join(rel), text).unwrap();
    }
    if with_links {
        fs::write(dir.join("Home/attachments/ab12cd-budget.pdf"), PDF).unwrap();
    }
}

fn open(dir: &Path) -> Session {
    let mut session = Session::new();
    run(
        &mut session,
        "file.open_notebook",
        json!({ "path": dir.to_string_lossy() }),
    )
    .unwrap();
    session
}

fn convert(dir: &Path) {
    let mut session = open(dir);
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
}

fn page_id(session: &Session, title: &str) -> String {
    session.notebooks()[0]
        .all_sections()
        .into_iter()
        .flat_map(|s| s.pages.iter())
        .find(|p| p.title == title)
        .map(|p| p.id.clone())
        .unwrap_or_else(|| panic!("no page {title}"))
}

/// Type `LIST_LINKS` after the text of the page `List` and put the PDF in the media cache, as
/// an attachment the page carries (what opening a file with an embedded file does).
fn add_links_and_pdf(session: &mut Session) {
    let id = page_id(session, "List");
    let nb = session.notebooks()[0].id.clone();
    let text = session.page_text(&id).unwrap().to_owned();
    let at = text.find("Milk and bread.").unwrap() + "Milk and bread.".len();
    assert!(session.edit_page_text(&id, at, 0, &format!("\n\n{LIST_LINKS}"), false));
    let media = session.onenote_book(&nb).unwrap().media_root();
    let dir = media.join("Home/attachments");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("ab12cd-budget.pdf"), PDF).unwrap();
}

/// The Find Tags items as `tag|text|page title`, sorted.
fn find_tags(session: &mut Session) -> Vec<String> {
    let out = run(session, "tag.find", json!({ "scope": "notebook" })).unwrap();
    let mut items: Vec<String> = Vec::new();
    for group in out["groups"].as_array().unwrap() {
        for item in group["items"].as_array().unwrap() {
            items.push(format!(
                "{}|{}|{}",
                item["tag"].as_str().unwrap(),
                item["text"].as_str().unwrap().trim(),
                item["title"].as_str().unwrap()
            ));
        }
    }
    items.sort();
    items
}

/// The hits of a search as `kind|title`, sorted.
fn search(session: &mut Session, query: &str) -> Vec<String> {
    let out = run(session, "search.run", json!({ "query": query })).unwrap();
    let mut hits: Vec<String> = out["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            format!(
                "{}|{}",
                h["kind"].as_str().unwrap(),
                h["title"].as_str().unwrap()
            )
        })
        .collect();
    hits.sort();
    hits
}

/// The titles of the pages that link to the page titled `title`, from the index.
fn backlinks(root: &Path, title: &str) -> Vec<String> {
    let index = Index::open(&index_path(root)).unwrap();
    let side = index.sidebar().unwrap();
    let id = side
        .pages
        .iter()
        .find(|p| p.title == title)
        .map(|p| p.id.clone())
        .unwrap();
    let mut from: Vec<String> = index
        .links_to(&id)
        .unwrap()
        .iter()
        .map(|l| {
            side.pages
                .iter()
                .find(|p| p.id == l.source_page)
                .map(|p| p.title.clone())
                .unwrap()
        })
        .collect();
    from.sort();
    from
}

#[test]
fn tags_attachments_and_links_match_in_both_storage_formats() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();

    // Markdown: the folder index is the reference.
    let md_dir = tmp.path().join("md");
    fixture(&md_dir, true);
    let mut md = open(&md_dir);
    index_notebook(&md_dir, false).unwrap();
    let md_tags = find_tags(&mut md);
    let md_pdf = search(&mut md, "type:pdf");
    let md_name = search(&mut md, "budget");
    let md_back = backlinks(&md_dir, "Plan");
    assert_eq!(
        md_tags,
        [
            "idea|Second page.|Notes",
            "important|call the vendor|Plan",
            "todo|buy a tent|Plan"
        ]
    );
    assert_eq!(md_pdf, ["attachment|budget.pdf"]);
    assert_eq!(md_name, ["attachment|budget.pdf", "page|List"]);
    assert_eq!(md_back, ["List"]);
    drop(md);

    // The same notebook, converted to OneNote format and opened again from its files.
    let one_dir = tmp.path().join("one");
    fixture(&one_dir, false);
    convert(&one_dir);
    let mut one = open(&one_dir);
    assert!(one.is_onenote_notebook(&one.notebooks()[0].id.clone()));
    add_links_and_pdf(&mut one);
    assert_eq!(find_tags(&mut one), md_tags);
    assert_eq!(search(&mut one, "type:pdf"), md_pdf);
    assert_eq!(search(&mut one, "budget"), md_name);
    assert_eq!(backlinks(&one_dir, "Plan"), md_back);
    // The index is in the data folder, not in the notebook folder.
    assert!(!one_dir.join(".notecraft").exists());
    // Tags are found in a scope, like the folder index.
    let rows = Index::open(&index_path(&one_dir))
        .unwrap()
        .tagged_items(&TagScope::Folder("Work".to_owned()), &[])
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.page_path.starts_with("Work/")));
}

#[test]
fn the_index_command_counts_tags_and_links_of_a_onenote_notebook() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    fixture(&nb, false);
    convert(&nb);
    // A headless run (the command line) reads the files, so the links OneNote's file holds are
    // the ones indexed: none here, and the three note tags.
    let summary = index_notebook(&nb, false).unwrap();
    assert!(summary.pages >= 3);
    assert_eq!(summary.tagged_items, 3);
    assert_eq!(summary.tags, 3);
    assert_eq!(summary.links, 0);
    let index = Index::open(&index_path(&nb)).unwrap();
    let ideas = index
        .tagged_items(&TagScope::Notebook, &["idea".to_owned()])
        .unwrap();
    assert_eq!(ideas.len(), 1);
    // A second run with nothing changed reads nothing.
    let again = notecraft_engine::onenote_search::index_folder(&nb).unwrap();
    assert_eq!(again.text_built, 0);
    assert_eq!(again.facts_built, 0);
}

#[test]
fn an_edit_changes_the_rows_and_a_deleted_page_loses_them() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    fixture(&nb, false);
    convert(&nb);
    let mut session = open(&nb);
    add_links_and_pdf(&mut session);
    assert_eq!(find_tags(&mut session).len(), 3);
    assert_eq!(backlinks(&nb, "Plan"), ["List"]);
    // An edit that removes a tag changes the rows of that page only.
    let notes = page_id(&session, "Notes");
    let text = session.page_text(&notes).unwrap().to_owned();
    let at = text.find("#idea").unwrap();
    assert!(session.edit_page_text(&notes, at, "#idea".len(), "", false));
    assert_eq!(find_tags(&mut session).len(), 2);
    // Delete the page that holds two tags: its tag rows go with it, and the link from List to
    // it no longer resolves.
    let plan = page_id(&session, "Plan");
    run(&mut session, "page.delete", json!({ "id": plan })).unwrap();
    assert!(find_tags(&mut session).is_empty());
    let index = Index::open(&index_path(&nb)).unwrap();
    let unresolved: Vec<_> = index
        .all_links()
        .unwrap()
        .into_iter()
        .filter(|l| l.resolved_page.is_none())
        .collect();
    assert_eq!(unresolved.len(), 1);
    assert_eq!(unresolved[0].target_text, "Plan");
}

/// A notebook folder in OneNote format whose page `Notes` links to the page `Plan` with a link
/// to a OneNote page, the form OneNote writes (docs/onenote-import.md 13.4), so the link is in
/// the file and not only in the session.
fn notebook_with_a_page_link(dir: &Path) {
    const PLAN: &str = "{2B1E64A0-5C3D-4F0A-9A57-0C6D1E2F3A4B}";
    let page = |title: &str, source: &str| ExportPage {
        title: title.into(),
        level: 1,
        created: Some(1_760_000_000),
        modified: Some(1_760_003_600),
        source: source.into(),
        ..ExportPage::default()
    };
    let section = ExportSection {
        name: "Work".into(),
        pages: vec![
            page("Plan", "#important call the vendor\n"),
            page(
                "Notes",
                "Second page, see [the plan](https://example.org/plan).\n",
            ),
        ],
        ..ExportSection::default()
    };
    let mut tree = export_section(&section, &NoMedia, &mut ExportReport::default());
    tree.pages[0].guid = Some(PLAN.to_owned());
    let target = format!(
        "onenote:#Plan&section-id={{AAAAAAAA-0000-0000-0000-000000000000}}&page-id={PLAN}&end"
    );
    let mut patched = 0;
    for content in &mut tree.pages[1].content {
        let PageContent::Outline(outline) = content else {
            continue;
        };
        for child in &mut outline.children {
            let OutlineChild::Element(element) = child else {
                continue;
            };
            for part in &mut element.content {
                let ElementContent::Text(text) = part else {
                    continue;
                };
                for run in &mut text.runs {
                    if run.format.link.as_deref() == Some("https://example.org/plan") {
                        run.format.link = Some(target.clone());
                        patched += 1;
                    }
                }
            }
        }
    }
    assert!(patched > 0, "the link run was not found");
    let nb = Notebook {
        name: Some("Linked".into()),
        color: None,
        entries: vec![NotebookEntry::Section(Box::new(tree))],
        groups: Vec::new(),
    };
    let (files, _) = notebook_files(&nb, &WriteOptions::default()).unwrap();
    fs::create_dir_all(dir).unwrap();
    for f in files {
        let target = dir.join(f.path.replace('\\', "/"));
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(target, f.data).unwrap();
    }
    write_storage_kind(dir, StorageKind::OneNote).unwrap();
}

#[test]
fn a_page_link_in_the_file_is_indexed_and_resolved_for_a_headless_run() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("linked");
    notebook_with_a_page_link(&nb);
    // No session: the command line and the MCP server read the folder and call this.
    let summary = index_notebook(&nb, false).unwrap();
    assert_eq!(summary.links, 1, "{summary:?}");
    assert_eq!(summary.unresolved_links, 0);
    assert_eq!(backlinks(&nb, "Plan"), ["Notes"]);
    assert!(backlinks(&nb, "Notes").is_empty());
}
