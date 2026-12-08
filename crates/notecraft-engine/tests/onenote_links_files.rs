//! Page links and file attachments in a notebook stored in OneNote format (docs/onenote-write.md
//! section 24, build_plan/05 PR 3.21 step e). A `[[Page]]` link, a piped link, a
//! `[[Section/Page]]` link, a link across sections, and a link to a page that does not exist are
//! typed in the session, saved, and read back from the files. The links that point to a page
//! are OneNote page links in the file (a field code with the `onenote:` target and the GUIDs of
//! the section and the page); a link to nothing is its source text. A rename rewrites the links
//! to the page in every section, in one undo step. Files the pages link to are embedded files
//! with their bytes in the file data store. Every file passes the writer's strict check.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::{AttachKind, Session};
use notecraft_onenote::observed::links::parse_onenote;
use notecraft_onenote::tree::{ElementContent, OutlineChild, PageContent, Section};
use notecraft_onenote::write::strict;
use notecraft_onenote::{read_section, NoFiles, ReadOptions};
use notecraft_storage::meta::override_data_dir;
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .map_err(|e| e.to_string())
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

/// A notebook in OneNote format with two sections.
fn notebook(tmp: &Path) -> (PathBuf, Session) {
    let nb = tmp.join("nb");
    fs::create_dir_all(nb.join("Work")).unwrap();
    fs::create_dir_all(nb.join("Home")).unwrap();
    for (rel, text) in [
        ("Work/Plan.md", "# Plan\n\nThe tent is green.\n"),
        ("Work/Notes.md", "# Notes\n\nSecond page.\n"),
        ("Home/List.md", "# List\n\nMilk and bread.\n"),
    ] {
        fs::write(nb.join(rel), text).unwrap();
    }
    let mut session = open(&nb);
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    let session = open(&nb);
    (nb, session)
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

fn show(session: &mut Session, id: &str) {
    session.select_page_by_id(id);
    session.load_current_page();
}

/// Where text can be added: before the canvas block the text ends with.
fn end_of(session: &Session, id: &str) -> usize {
    let text = session.page_text(id).unwrap();
    text.find("```notecraft-canvas").unwrap_or(text.len())
}

/// Append `text` to the page `title` and save every page that changed.
fn type_into(session: &mut Session, title: &str, text: &str) -> String {
    let id = page_id(session, title);
    show(session, &id);
    let end = end_of(session, &id);
    assert!(session.edit_page_text(&id, end, 0, text, false));
    for (_, outcome) in session.save_dirty() {
        assert!(
            matches!(outcome, notecraft_engine::session::SaveOutcome::Saved),
            "{outcome:?}"
        );
    }
    id
}

fn section_file(nb: &Path, name: &str) -> Section {
    let bytes = fs::read(nb.join(format!("{name}.one"))).unwrap();
    let problems = strict::check(&bytes);
    assert!(problems.is_empty(), "{name}: {problems:?}");
    read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value
}

/// Every hyperlink target of the page titled `title` in the section file, in order.
fn targets(section: &Section, title: &str) -> Vec<String> {
    fn walk(children: &[OutlineChild], out: &mut Vec<String>) {
        for c in children {
            match c {
                OutlineChild::Element(e) => {
                    for content in &e.content {
                        if let ElementContent::Text(rt) = content {
                            let mut before: Option<&String> = None;
                            for r in &rt.runs {
                                if let Some(l) = &r.format.link {
                                    if before != Some(l) {
                                        out.push(l.clone());
                                    }
                                }
                                before = r.format.link.as_ref();
                            }
                        }
                    }
                    walk(&e.children, out);
                }
                OutlineChild::Group(g) => walk(g, out),
            }
        }
    }
    let page = section.pages.iter().find(|p| p.title == title).unwrap();
    let mut out = Vec::new();
    for c in &page.content {
        if let PageContent::Outline(o) = c {
            walk(&o.children, &mut out);
        }
    }
    out
}

/// The embedded files of the page titled `title`: name and bytes.
fn files(section: &Section, title: &str) -> Vec<(String, Vec<u8>)> {
    fn walk(children: &[OutlineChild], out: &mut Vec<(String, Vec<u8>)>) {
        for c in children {
            match c {
                OutlineChild::Element(e) => {
                    for content in &e.content {
                        if let ElementContent::File(f) = content {
                            out.push((
                                f.name.clone().unwrap_or_default(),
                                f.data.as_ref().map(|d| d.to_vec()).unwrap_or_default(),
                            ));
                        }
                    }
                    walk(&e.children, out);
                }
                OutlineChild::Group(g) => walk(g, out),
            }
        }
    }
    let page = section.pages.iter().find(|p| p.title == title).unwrap();
    let mut out = Vec::new();
    for c in &page.content {
        if let PageContent::Outline(o) = c {
            walk(&o.children, &mut out);
        }
    }
    out
}

fn guid_of(section: &Section, title: &str) -> String {
    section
        .pages
        .iter()
        .find(|p| p.title == title)
        .and_then(|p| p.guid.clone())
        .unwrap()
        .trim_matches(['{', '}'])
        .replace('-', "")
        .to_lowercase()
}

fn section_guid(section: &Section) -> String {
    section
        .guid
        .trim_matches(['{', '}'])
        .replace('-', "")
        .to_lowercase()
}

const LINKS: &str = "\n\nSee [[Plan]], [[Plan|the plan]], [[Home/List]], [[Work/Plan|in Work]], [[Nope]] and [[Nope|shown]].\n";

#[test]
fn every_link_form_survives_a_save_and_a_reopen() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = notebook(tmp.path());
    type_into(&mut session, "Notes", LINKS);
    drop(session);

    // In the file: real OneNote page links for the five that point to a page, with the GUIDs
    // of the pages and the sections they point to; the link to nothing is plain text.
    let work = section_file(&nb, "Work");
    let home = section_file(&nb, "Home");
    let found = targets(&work, "Notes");
    assert_eq!(found.len(), 4, "{found:?}");
    let plan = parse_onenote(&found[0]).unwrap();
    assert_eq!(plan.file.as_deref(), Some("Work.one"));
    assert_eq!(plan.title.as_deref(), Some("Plan"));
    assert_eq!(plan.page_id, Some(guid_of(&work, "Plan")));
    assert_eq!(plan.section_id, Some(section_guid(&work)));
    assert!(found[0].ends_with("&end"), "{}", found[0]);
    assert_eq!(found[1], found[0]);
    let list = parse_onenote(&found[2]).unwrap();
    assert_eq!(list.file.as_deref(), Some("Home.one"));
    assert_eq!(list.page_id, Some(guid_of(&home, "List")));
    assert_eq!(list.section_id, Some(section_guid(&home)));
    assert_eq!(found[3], found[0]);
    // The text that shows: the link text, and the source text of the missing links.
    let page = work.pages.iter().find(|p| p.title == "Notes").unwrap();
    let mut shown = String::new();
    for c in &page.content {
        if let PageContent::Outline(o) = c {
            for ch in &o.children {
                if let OutlineChild::Element(e) = ch {
                    for content in &e.content {
                        if let ElementContent::Text(rt) = content {
                            shown.push_str(&rt.text);
                            shown.push('\n');
                        }
                    }
                }
            }
        }
    }
    assert!(
        shown.contains("See Plan, the plan, Home/List, in Work, [[Nope]] and [[Nope|shown]]."),
        "{shown}"
    );

    // Opened again, the page has the links it had.
    let mut again = open(&nb);
    let id = page_id(&again, "Notes");
    show(&mut again, &id);
    let text = again.page_text(&id).unwrap();
    assert!(
        text.contains(
            "See [[Plan]], [[Plan|the plan]], [[Home/List]], [[Plan|in Work]], [[Nope]] and [[Nope|shown]]."
        ),
        "{text}"
    );
    // A link that was written and read resolves to the page it pointed to.
    let resolved = again.resolve_page_link("Home/List");
    assert_eq!(resolved.page, Some(page_id(&again, "List")));
    let resolved = again.resolve_page_link("Nope");
    assert_eq!(resolved.page, None);
}

#[test]
fn a_rename_rewrites_the_links_in_every_section_and_undo_puts_them_back() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = notebook(tmp.path());
    type_into(
        &mut session,
        "Notes",
        "\n\nGo to [[Plan]] and [[Plan|the plan]].\n",
    );
    type_into(&mut session, "List", "\n\nAlso [[Plan]].\n");
    let plan = page_id(&session, "Plan");
    run(
        &mut session,
        "page.rename",
        json!({ "id": plan, "name": "Plan B" }),
    )
    .unwrap();
    session.save_dirty();

    let work = section_file(&nb, "Work");
    let home = section_file(&nb, "Home");
    for (section, title) in [(&work, "Notes"), (&home, "List")] {
        let t = targets(section, title);
        assert!(!t.is_empty(), "{title}");
        for link in &t {
            let parsed = parse_onenote(link).unwrap();
            assert_eq!(parsed.title.as_deref(), Some("Plan B"), "{link}");
            assert_eq!(parsed.page_id, Some(guid_of(&work, "Plan B")));
        }
    }
    let mut again = open(&nb);
    for (title, wants) in [
        ("Notes", "Go to [[Plan B]] and [[Plan B|the plan]]."),
        ("List", "Also [[Plan B]]."),
    ] {
        let id = page_id(&again, title);
        show(&mut again, &id);
        assert!(
            again.page_text(&id).unwrap().contains(wants),
            "{title}: {}",
            again.page_text(&id).unwrap()
        );
    }
    drop(again);

    // One undo step brings back the title and the links, in the files.
    run(&mut session, "edit.undo", Value::Null).unwrap();
    session.save_dirty();
    let work = section_file(&nb, "Work");
    let home = section_file(&nb, "Home");
    for (section, title) in [(&work, "Notes"), (&home, "List")] {
        for link in targets(section, title) {
            assert_eq!(parse_onenote(&link).unwrap().title.as_deref(), Some("Plan"));
        }
    }
    let mut again = open(&nb);
    let id = page_id(&again, "Notes");
    show(&mut again, &id);
    assert!(again
        .page_text(&id)
        .unwrap()
        .contains("Go to [[Plan]] and [[Plan|the plan]]."));
}

#[test]
fn files_the_pages_link_to_are_embedded_files() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = notebook(tmp.path());
    let id = page_id(&session, "Notes");
    show(&mut session, &id);
    let pdf = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n".to_vec();
    let txt = b"plain text\n".to_vec();
    let src = tmp.path().join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("budget.pdf"), &pdf).unwrap();
    fs::write(src.join("readme.txt"), &txt).unwrap();
    // The two ways a file reaches a page: the insert command (a file picked) and a link typed
    // by hand to a file the media folder holds.
    session
        .insert_attachment(&src.join("budget.pdf"), AttachKind::File)
        .unwrap();
    session
        .insert_attachment(&src.join("readme.txt"), AttachKind::File)
        .unwrap();
    // A link to a file outside the notebook is an ordinary hyperlink.
    let end = end_of(&session, &id);
    assert!(session.edit_page_text(
        &id,
        end,
        0,
        "\n[outside](C:/Users/me/outside.txt) and [site](https://example.org/a)\n",
        false
    ));
    for (_, outcome) in session.save_dirty() {
        assert!(
            matches!(outcome, notecraft_engine::session::SaveOutcome::Saved),
            "{outcome:?}"
        );
    }
    drop(session);

    let work = section_file(&nb, "Work");
    let embedded = files(&work, "Notes");
    assert_eq!(
        embedded,
        vec![
            ("budget.pdf".to_owned(), pdf.clone()),
            ("readme.txt".to_owned(), txt.clone())
        ]
    );
    let links = targets(&work, "Notes");
    assert_eq!(
        links,
        vec![
            "file:///C:/Users/me/outside.txt".to_owned(),
            "https://example.org/a".to_owned()
        ]
    );

    // Opened again, the files are still attachments of the page, with the same bytes.
    let mut again = open(&nb);
    let id = page_id(&again, "Notes");
    show(&mut again, &id);
    let text = again.page_text(&id).unwrap().to_owned();
    assert!(text.contains("[budget.pdf](attachments/"), "{text}");
    assert!(text.contains("[readme.txt](attachments/"), "{text}");
    assert!(
        text.contains("[outside](file:///C:/Users/me/outside.txt)"),
        "{text}"
    );
    let book = again
        .onenote_book(&again.notebooks()[0].id.clone())
        .unwrap();
    let dir = book.media_root().join("Work/attachments");
    let mut found: Vec<Vec<u8>> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| fs::read(e.unwrap().path()).unwrap())
        .collect();
    found.sort();
    let mut want = vec![pdf, txt];
    want.sort();
    assert_eq!(found, want);
}

#[test]
fn links_in_a_markdown_notebook_become_page_links_when_it_is_converted() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    fs::create_dir_all(nb.join("Work/attachments")).unwrap();
    fs::create_dir_all(nb.join("Home")).unwrap();
    fs::write(nb.join("Work/attachments/ab12cd-budget.pdf"), b"%PDF-1.4 x").unwrap();
    for (rel, text) in [
        ("Work/Plan.md", "# Plan\n\nThe tent is green.\n"),
        (
            "Work/Notes.md",
            "# Notes\n\nSee [[Plan]], [[Home/List|the list]] and [[Nope]].\n\n[budget.pdf](attachments/ab12cd-budget.pdf)\n",
        ),
        ("Home/List.md", "# List\n\nBack to [[Work/Notes]].\n"),
    ] {
        fs::write(nb.join(rel), text).unwrap();
    }
    let mut session = open(&nb);
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    drop(session);
    let work = section_file(&nb, "Work");
    let home = section_file(&nb, "Home");
    let notes = targets(&work, "Notes");
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_eq!(
        parse_onenote(&notes[0]).unwrap().page_id,
        Some(guid_of(&work, "Plan"))
    );
    let list = parse_onenote(&notes[1]).unwrap();
    assert_eq!(list.page_id, Some(guid_of(&home, "List")));
    assert_eq!(list.section_id, Some(section_guid(&home)));
    let back = targets(&home, "List");
    assert_eq!(
        parse_onenote(&back[0]).unwrap().page_id,
        Some(guid_of(&work, "Notes"))
    );
    assert_eq!(files(&work, "Notes").len(), 1);
    let mut again = open(&nb);
    let id = page_id(&again, "Notes");
    show(&mut again, &id);
    let text = again.page_text(&id).unwrap();
    assert!(
        text.contains("See [[Plan]], [[List|the list]] and [[Nope]]."),
        "{text}"
    );
}
