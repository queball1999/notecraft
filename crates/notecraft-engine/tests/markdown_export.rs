//! Export to Markdown and Save As Markdown (build_plan/05 PR 3.21 step e, docs/onenote-write.md
//! section 26): a page, a section, or a notebook, from a notebook stored in OneNote format or
//! from a Markdown notebook, with the report of what Markdown has no form for.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::Session;
use notecraft_storage::meta::override_data_dir;
use notecraft_storage::read_canvas;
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

const RICH: &str = "---\ntitle: Rich\nnotecraft:\n  paper: lined\n  color: \"#FFF8E1\"\n---\n# Rich page\n\nPlain with **bold**, *italic*, ~~struck~~ and <u>underlined</u> text, a [link](https://example.com) and [[Notes]], tagged #important.\n\n- one\n- two\n  - nested\n\n1. first\n2. second\n\n- [ ] a task\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n$$\\frac{a}{b}$$\n\nA footnote[^1] here.\n\n[^1]: The note.\n\n---\n\n[budget.pdf](attachments/ab12cd-budget.pdf)\n";

/// A Markdown notebook with a rich page (an attachment, to get ink and a shape), a plain page,
/// a second section, and a section group.
fn rich_notebook(dir: &Path) {
    fs::create_dir_all(dir.join("Work/attachments")).unwrap();
    fs::create_dir_all(dir.join("Home")).unwrap();
    fs::create_dir_all(dir.join("Group/Inner")).unwrap();
    fs::write(dir.join("Work/Rich.md"), RICH).unwrap();
    fs::write(dir.join("Work/Notes.md"), "# Notes\n\nSecond page.\n").unwrap();
    fs::write(dir.join("Home/List.md"), "# List\n\nMilk and bread.\n").unwrap();
    fs::write(dir.join("Group/Inner/Deep.md"), "# Deep\n\nIn a group.\n").unwrap();
    fs::write(
        dir.join("Work/attachments/ab12cd-budget.pdf"),
        b"%PDF-1.4 budget bytes",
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

fn show(session: &mut Session, id: &str) {
    session.select_page_by_id(id);
    session.load_current_page();
}

/// Draw ink and a shape on the page `title`, and save it.
fn draw(session: &mut Session, title: &str) {
    let id = page_id(session, title);
    show(session, &id);
    run(
        session,
        "ink.add_stroke",
        json!({ "points": [[100.0, 300.0], [150.0, 320.0], [200.0, 300.0]] }),
    )
    .unwrap();
    run(
        session,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 400.0, "y": 300.0, "w": 120.0, "h": 80.0 }),
    )
    .unwrap();
    session.save_dirty();
}

/// The rich notebook converted to OneNote format, opened again.
fn onenote_notebook(tmp: &Path) -> (PathBuf, Session) {
    let nb = tmp.join("nb");
    rich_notebook(&nb);
    let mut session = open(&nb);
    draw(&mut session, "Rich");
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    let session = open(&nb);
    (nb, session)
}

/// Every file under `dir` (relative path with `/`, bytes), sorted.
fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn export(session: &mut Session, args: Value) -> Value {
    run(session, "file.export_markdown", args).unwrap()
}

fn report(value: &Value) -> Vec<String> {
    value["report"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap().to_owned())
        .collect()
}

fn text_of(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}

#[test]
fn a_onenote_notebook_exports_as_a_markdown_notebook_that_opens() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let before = tree(&nb);
    let out = tmp.path().join("md");
    let done = export(
        &mut session,
        json!({ "scope": "notebook", "path": out.to_string_lossy() }),
    );
    assert_eq!(done["scope"], json!("notebook"));
    assert_eq!(done["source"], json!("onenote"));
    assert_eq!(done["format"], json!("markdown"));
    assert_eq!(done["folder"], json!(true));
    assert_eq!(done["pages"], json!(5));
    // The export is a copy: the notebook is exactly as it was.
    assert_eq!(tree(&nb), before);
    assert_eq!(
        run(&mut session, "notebook.format", Value::Null).unwrap()["format"],
        json!("onenote")
    );

    // The layout of a Markdown notebook, with its settings and nothing of OneNote's.
    let toml = text_of(&out, ".notecraft/notebook.toml");
    assert!(toml.contains("name = \"nb\""), "{toml}");
    assert!(toml.contains("Group"), "{toml}");
    assert!(!out.join("notecraft.toml").exists());
    let names: Vec<String> = tree(&out).into_iter().map(|(n, _)| n).collect();
    assert!(
        names
            .iter()
            .all(|n| !n.ends_with(".one") && !n.ends_with(".onetoc2")),
        "{names:?}"
    );
    assert!(text_of(&out, "Group/.section.toml").contains("kind = \"group\""));
    assert!(out.join("Group/Inner/.section.toml").is_file());
    assert!(text_of(&out, "Group/Inner/Deep.notecraft").contains("In a group."));

    // The rich page: every construct that has a Markdown form is in its Markdown form.
    let rich = text_of(&out, "Work/Rich.notecraft");
    for wanted in [
        "# Rich page",
        "**bold**",
        "*italic*",
        "~~struck~~",
        "<u>underlined</u>",
        "[link](https://example.com)",
        "[[Notes]]",
        "#important",
        "- one\n- two\n  - nested",
        "1. first\n2. second",
        "- [ ] a task",
        "| 1 | 2 |",
        "$$\\frac{a}{b}$$",
        "A footnote[^1] here.",
        "[^1]: The note.",
        "\n---\n",
        "paper: lined",
        "color: \"#FFF8E1\"",
    ] {
        assert!(rich.contains(wanted), "missing {wanted:?} in:\n{rich}");
    }
    // The attachment is stored next to the pages of its section, and the page links it.
    let files: Vec<(String, Vec<u8>)> = tree(&out.join("Work/attachments"));
    assert_eq!(files.len(), 1);
    assert!(files[0].0.ends_with("-budget.pdf"));
    assert_eq!(files[0].1, b"%PDF-1.4 budget bytes");
    assert!(rich.contains(&format!("[budget.pdf](attachments/{})", files[0].0)));
    // Ink and a shape are in the canvas block.
    let canvas = read_canvas(&rich);
    assert_eq!(canvas.strokes.len(), 1);
    assert_eq!(canvas.shapes.len(), 1);

    // It opens as a Markdown notebook with the same pages and the same text.
    let mut again = open(&out);
    assert_eq!(
        run(&mut again, "notebook.format", Value::Null).unwrap()["format"],
        json!("markdown")
    );
    let mut titles: Vec<String> = again.notebooks()[0]
        .all_sections()
        .into_iter()
        .flat_map(|s| s.pages.iter().map(|p| p.title.clone()))
        .collect();
    titles.sort();
    assert_eq!(
        titles,
        ["Conversion report", "Deep", "List", "Notes", "Rich"]
    );
    let id = page_id(&again, "Rich");
    show(&mut again, &id);
    assert_eq!(again.page_text(&id).unwrap(), rich);
    let canvas = read_canvas(again.page_text(&id).unwrap());
    assert_eq!((canvas.strokes.len(), canvas.shapes.len()), (1, 1));
}

#[test]
fn an_exported_notebook_is_copied_again_unchanged_and_survives_the_trip_back() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (_nb, mut session) = onenote_notebook(tmp.path());
    let out = tmp.path().join("md");
    export(
        &mut session,
        json!({ "scope": "notebook", "path": out.to_string_lossy() }),
    );
    // A Markdown notebook exports as a copy: the same files, with its own notebook id.
    let mut md = open(&out);
    let copy = tmp.path().join("md2");
    let done = export(
        &mut md,
        json!({ "scope": "notebook", "path": copy.to_string_lossy() }),
    );
    assert_eq!(done["source"], json!("markdown"));
    assert_eq!(done["findings"], json!(0));
    let mut a = tree(&out);
    let mut b = tree(&copy);
    a.retain(|(n, _)| n != ".notecraft/notebook.toml");
    b.retain(|(n, _)| n != ".notecraft/notebook.toml");
    assert_eq!(a, b);
    let toml_a = text_of(&out, ".notecraft/notebook.toml");
    let toml_b = text_of(&copy, ".notecraft/notebook.toml");
    assert_ne!(toml_a, toml_b, "the copy has its own id");
    assert!(toml_b.contains("name = \"nb\""));

    // The export converts to OneNote format and exports again with the same page text.
    run(
        &mut md,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true, "report_page": false }),
    )
    .unwrap();
    let mut back = open(&out);
    let again = tmp.path().join("md3");
    export(
        &mut back,
        json!({ "scope": "notebook", "path": again.to_string_lossy() }),
    );
    // The table header comes back as the header (its bold first row in OneNote,
    // docs/onenote-write.md 29.3), with no empty header and no added row (28.6): the tables
    // compare equal.
    let strip = |t: String| -> String {
        t.lines()
            .filter(|l| !l.starts_with("created:") && !l.starts_with("modified:"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let rich = text_of(&again, "Work/Rich.notecraft");
    assert_eq!(rich.matches("| A | B |").count(), 1, "{rich}");
    assert_eq!(rich.matches("|  |  |").count(), 0, "{rich}");
    assert!(!rich.contains("**A**"), "{rich}");
    for page in [
        "Work/Rich.notecraft",
        "Home/List.notecraft",
        "Group/Inner/Deep.notecraft",
    ] {
        assert_eq!(
            strip(text_of(&again, page)),
            strip(text_of(&copy, page)),
            "{page} changed on the second trip"
        );
    }
}

#[test]
fn a_page_with_an_attachment_is_a_folder_and_a_page_without_one_is_a_file() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (_nb, mut session) = onenote_notebook(tmp.path());
    // With an attachment: a folder named like the file, holding the page and `attachments/`.
    let rich = page_id(&session, "Rich");
    let target = tmp.path().join("Rich.md");
    let done = export(
        &mut session,
        json!({ "scope": "page", "page": rich, "path": target.to_string_lossy() }),
    );
    let folder = tmp.path().join("Rich");
    assert_eq!(done["folder"], json!(true));
    assert_eq!(done["path"], json!(folder.to_string_lossy()));
    assert_eq!(done["pages"], json!(1));
    // The page has ink and a shape, so it is a `.notecraft` page.
    let page = text_of(&folder, "Rich.notecraft");
    assert!(page.contains("**bold**") && page.contains("notecraft-canvas"));
    let attachments = tree(&folder.join("attachments"));
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].1, b"%PDF-1.4 budget bytes");
    assert!(page.contains(&format!("(attachments/{})", attachments[0].0)));
    assert!(!target.exists());

    // Without an attachment and without drawing: one plain `.md` file.
    let notes = page_id(&session, "Notes");
    let target = tmp.path().join("Notes.md");
    let done = export(
        &mut session,
        json!({ "page": notes, "path": target.to_string_lossy() }),
    );
    assert_eq!(done["folder"], json!(false));
    assert_eq!(done["scope"], json!("page"));
    let plain = fs::read_to_string(&target).unwrap();
    assert!(plain.contains("# Notes") && plain.contains("Second page."));
    assert!(!plain.contains("notecraft-canvas") && !plain.contains("notecraft:container"));
    assert!(report(&done)
        .iter()
        .any(|l| l.contains("place of each text box")));

    // With no page named, the page shown.
    show(&mut session, &notes);
    let shown = tmp.path().join("Shown.md");
    export(&mut session, json!({ "path": shown.to_string_lossy() }));
    assert!(fs::read_to_string(shown).unwrap().contains("Second page."));
}

#[test]
fn a_markdown_page_with_an_attachment_is_copied_with_its_file() {
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    rich_notebook(&nb);
    let mut session = open(&nb);
    let rich = page_id(&session, "Rich");
    fs::create_dir_all(tmp.path().join("out")).unwrap();
    let target = tmp.path().join("out/Rich copy.md");
    let done = export(
        &mut session,
        json!({ "scope": "page", "page": rich, "path": target.to_string_lossy() }),
    );
    assert_eq!(done["source"], json!("markdown"));
    let folder = tmp.path().join("out/Rich copy");
    assert_eq!(text_of(&folder, "Rich copy.md"), RICH);
    assert_eq!(
        fs::read(folder.join("attachments/ab12cd-budget.pdf")).unwrap(),
        b"%PDF-1.4 budget bytes"
    );
    // A page with no attachment is one file.
    let notes = page_id(&session, "Notes");
    let one = tmp.path().join("out/Notes.md");
    export(
        &mut session,
        json!({ "page": notes, "path": one.to_string_lossy() }),
    );
    assert_eq!(
        fs::read_to_string(one).unwrap(),
        "# Notes\n\nSecond page.\n"
    );
}

#[test]
fn a_notecraft_page_without_ink_or_shapes_exports_as_a_plain_md_page() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (_nb, mut session) = onenote_notebook(tmp.path());
    // A Markdown notebook whose pages are `.notecraft` pages (text boxes at positions), as an
    // export or a conversion from OneNote format makes them.
    let md = tmp.path().join("md");
    export(
        &mut session,
        json!({ "scope": "notebook", "path": md.to_string_lossy() }),
    );
    let list_text = text_of(&md, "Home/List.notecraft");
    assert!(list_text.contains("notecraft-canvas"), "{list_text}");
    // Give the page a picture and a tag, still no ink and no shapes.
    let with_more = list_text.replacen(
        "Milk and bread.",
        "Milk and bread. #idea\n\n![pic](attachments/0a0b0c-pic.png)",
        1,
    );
    fs::create_dir_all(md.join("Home/attachments")).unwrap();
    fs::write(md.join("Home/attachments/0a0b0c-pic.png"), b"png bytes").unwrap();
    fs::write(md.join("Home/List.notecraft"), &with_more).unwrap();
    let mut book = open(&md);
    let list = page_id(&book, "List");
    let target = tmp.path().join("Ideas.md");
    let done = export(
        &mut book,
        json!({ "scope": "page", "page": list, "path": target.to_string_lossy() }),
    );
    let folder = tmp.path().join("Ideas");
    assert_eq!(done["folder"], json!(true));
    let page = text_of(&folder, "Ideas.md");
    assert!(!folder.join("Ideas.notecraft").exists());
    assert!(
        page.contains("Milk and bread.") && page.contains("#idea"),
        "{page}"
    );
    assert!(page.contains("(attachments/0a0b0c-pic.png)"), "{page}");
    assert!(!page.contains("notecraft-canvas") && !page.contains("notecraft:container"));
    assert_eq!(
        fs::read(folder.join("attachments/0a0b0c-pic.png")).unwrap(),
        b"png bytes"
    );
    assert!(report(&done)
        .iter()
        .any(|l| l.contains("place of each text box")));
    // Without a picture: one plain file.
    let notes = page_id(&book, "Notes");
    let one = tmp.path().join("Notes.md");
    let done = export(
        &mut book,
        json!({ "page": notes, "path": one.to_string_lossy() }),
    );
    assert_eq!(done["folder"], json!(false));
    assert!(fs::read_to_string(&one).unwrap().contains("Second page."));
    // A page with ink and a shape keeps its `.notecraft` form.
    let rich = page_id(&book, "Rich");
    let target = tmp.path().join("Drawn.md");
    export(
        &mut book,
        json!({ "page": rich, "path": target.to_string_lossy() }),
    );
    let drawn = text_of(&tmp.path().join("Drawn"), "Drawn.notecraft");
    assert!(!read_canvas(&drawn).strokes.is_empty());
}

#[test]
fn a_section_exports_as_a_section_folder_from_either_format() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (_nb, mut session) = onenote_notebook(tmp.path());
    let out = tmp.path().join("Work-md");
    let done = export(
        &mut session,
        json!({ "scope": "section", "section": "Work", "path": out.to_string_lossy() }),
    );
    assert_eq!(done["scope"], json!("section"));
    assert_eq!(done["pages"], json!(2));
    let section = text_of(&out, ".section.toml");
    assert!(section.contains("kind = \"section\"") && section.contains("Rich.notecraft"));
    assert!(text_of(&out, "Rich.notecraft").contains("**bold**"));
    assert_eq!(tree(&out.join("attachments")).len(), 1);
    assert!(!out.join(".notecraft").exists());
    // A section of a group.
    let inner = tmp.path().join("Inner-md");
    let done = export(
        &mut session,
        json!({ "scope": "section", "section": "Group/Inner", "path": inner.to_string_lossy() }),
    );
    assert_eq!(done["pages"], json!(1));
    assert!(text_of(&inner, "Deep.notecraft").contains("In a group."));

    // A Markdown notebook: a copy of the section folder.
    let md = tmp.path().join("md-nb");
    rich_notebook(&md);
    let mut plain = open(&md);
    let copy = tmp.path().join("Work-copy");
    let done = export(
        &mut plain,
        json!({ "scope": "section", "section": "Work", "path": copy.to_string_lossy() }),
    );
    assert_eq!(done["source"], json!("markdown"));
    assert_eq!(done["pages"], json!(2));
    assert_eq!(tree(&copy), tree(&md.join("Work")));
}

#[test]
fn save_as_markdown_writes_the_notebook_and_opens_it_in_place_of_the_original() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let before = tree(&nb);
    let original = session.notebooks()[0].id.clone();
    let out = tmp.path().join("saved");
    let done = run(
        &mut session,
        "file.save_as_markdown",
        json!({ "path": out.to_string_lossy() }),
    )
    .unwrap();
    assert_eq!(done["opened"], json!(true));
    assert_eq!(done["original"], json!(original));
    // The new notebook is shown, in Markdown format, and it is the only one open.
    assert_eq!(session.notebooks().len(), 1);
    let shown = session.current_notebook().unwrap().id.clone();
    assert_ne!(shown, original);
    assert_eq!(done["notebook"], json!(shown));
    assert_eq!(session.notebook_root(&shown).unwrap(), out.as_path());
    assert_eq!(
        run(&mut session, "notebook.format", Value::Null).unwrap()["format"],
        json!("markdown")
    );
    // The original is kept, byte for byte.
    assert_eq!(tree(&nb), before);
    // The notebook can be edited and saved in its new folder; the original does not change.
    let id = page_id(&session, "Notes");
    show(&mut session, &id);
    let end = session.page_text(&id).unwrap().len();
    let at = session
        .page_text(&id)
        .unwrap()
        .find("```notecraft-canvas")
        .unwrap_or(end);
    assert!(session.edit_page_text(&id, at, 0, "Added line.\n\n", false));
    session.save_dirty();
    assert!(text_of(&out, "Work/Notes.notecraft").contains("Added line."));
    assert_eq!(tree(&nb), before);
}

#[test]
fn the_report_lists_what_markdown_has_no_form_for() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (_nb, mut session) = onenote_notebook(tmp.path());
    let out = tmp.path().join("md");
    let file = tmp.path().join("report.txt");
    let done = export(
        &mut session,
        json!({ "scope": "notebook", "path": out.to_string_lossy(), "report": file.to_string_lossy() }),
    );
    let lines = report(&done);
    assert_eq!(done["findings"], json!(lines.len()));
    for wanted in [
        "Table column widths, shading, and borders (not kept)",
        "Ink (pen tip and height not kept)",
        "are .notecraft pages",
        "OneNote page versions, OneNote's own Recycle Bin, and NoteCraft page history",
    ] {
        assert!(
            lines.iter().any(|l| l.contains(wanted)),
            "no line with {wanted:?} in {lines:#?}"
        );
    }
    // The same lines are in the report file.
    assert_eq!(done["report_path"], json!(file.to_string_lossy()));
    let text = fs::read_to_string(&file).unwrap();
    for line in &lines {
        assert!(text.contains(line.as_str()), "{line}");
    }
    // A Markdown notebook has nothing to report.
    let md = tmp.path().join("md-nb");
    rich_notebook(&md);
    let mut plain = open(&md);
    let copy = tmp.path().join("copy");
    let done = export(
        &mut plain,
        json!({ "scope": "notebook", "path": copy.to_string_lossy() }),
    );
    assert!(report(&done).is_empty());
}

#[test]
fn file_save_as_writes_markdown_copies_of_a_section_and_a_page() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (_nb, mut session) = onenote_notebook(tmp.path());
    let section = tmp.path().join("sec");
    let done = run(
        &mut session,
        "file.save_as",
        json!({ "format": "markdown-section", "section": "Home", "path": section.to_string_lossy() }),
    )
    .unwrap();
    assert_eq!(done["scope"], json!("section"));
    assert!(section.join("List.notecraft").is_file());
    let page = tmp.path().join("List.md");
    let list = page_id(&session, "List");
    run(
        &mut session,
        "file.save_as",
        json!({ "format": "markdown-page", "page": list, "path": page.to_string_lossy() }),
    )
    .unwrap();
    assert!(fs::read_to_string(&page)
        .unwrap()
        .contains("Milk and bread."));
    // `markdown` is still a copy of the whole notebook, and the notebook shown stays.
    let all = tmp.path().join("all");
    run(
        &mut session,
        "file.save_as",
        json!({ "format": "markdown", "path": all.to_string_lossy() }),
    )
    .unwrap();
    assert!(all.join(".notecraft/notebook.toml").is_file());
    assert_eq!(
        run(&mut session, "notebook.format", Value::Null).unwrap()["format"],
        json!("onenote")
    );
}

#[test]
fn bad_targets_are_refused_and_nothing_is_written() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    let before = tree(&nb);
    // A folder with files in it.
    let full = tmp.path().join("full");
    fs::create_dir_all(&full).unwrap();
    fs::write(full.join("keep.txt"), "x").unwrap();
    assert!(run(
        &mut session,
        "file.export_markdown",
        json!({ "scope": "notebook", "path": full.to_string_lossy() }),
    )
    .is_err());
    assert_eq!(fs::read_to_string(full.join("keep.txt")).unwrap(), "x");
    // Inside the notebook being exported.
    assert!(run(
        &mut session,
        "file.export_markdown",
        json!({ "scope": "notebook", "path": nb.join("inside").to_string_lossy() }),
    )
    .is_err());
    assert!(run(
        &mut session,
        "file.export_markdown",
        json!({ "scope": "section", "section": "Work", "path": nb.join("Work-md").to_string_lossy() }),
    )
    .is_err());
    // No path, a bad scope, a section that is not there, a missing parent folder.
    for args in [
        json!({ "scope": "notebook" }),
        json!({ "scope": "chapter", "path": tmp.path().join("x").to_string_lossy() }),
        json!({ "scope": "section", "section": "Nope", "path": tmp.path().join("y").to_string_lossy() }),
        json!({ "scope": "page", "path": tmp.path().join("no/such/Page.md").to_string_lossy() }),
    ] {
        assert!(
            run(&mut session, "file.export_markdown", args.clone()).is_err(),
            "{args}"
        );
    }
    assert_eq!(tree(&nb), before);
    assert!(!tmp.path().join("x").exists() && !tmp.path().join("y").exists());
}
