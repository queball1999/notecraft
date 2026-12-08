//! Page templates in a notebook stored in OneNote format (docs/onenote-write.md section 23,
//! build_plan/05 PR 3.21 step c): a page saved as a template makes the same page again (text,
//! page color, rule lines), a section has a default template, and both survive a reopen from the
//! files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::session::Session;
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

fn onenote_notebook(tmp: &Path) -> (std::path::PathBuf, Session) {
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
    (nb, session)
}

fn section_id(session: &Session, name: &str) -> String {
    session.notebooks()[0]
        .all_sections()
        .into_iter()
        .find(|s| s.name == name)
        .map(|s| s.id.clone())
        .unwrap_or_else(|| panic!("no section {name}"))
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

fn title_of(session: &Session, id: &str) -> String {
    session.notebooks()[0]
        .all_sections()
        .into_iter()
        .flat_map(|s| s.pages.iter())
        .find(|p| p.id == id)
        .map(|p| p.title.clone())
        .unwrap()
}

fn show(session: &mut Session, id: &str) {
    session.select_page_by_id(id);
    session.load_current_page();
}

#[test]
fn a_saved_page_makes_the_same_page_in_a_onenote_notebook() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    session.set_templates_dir(Some(tmp.path().join("templates")));

    // A page with a color and rule lines becomes a template.
    let plan = page_id(&session, "Plan");
    show(&mut session, &plan);
    run(
        &mut session,
        "view.page_color",
        json!({ "color": "#FFF8E1" }),
    )
    .unwrap();
    run(
        &mut session,
        "view.rule_lines",
        json!({ "style": "college" }),
    )
    .unwrap();
    let style = session.page_style();
    let saved = run(
        &mut session,
        "insert.page_template_save",
        json!({ "name": "Camp plan" }),
    )
    .unwrap();
    let template = saved["template"].as_str().unwrap().to_owned();
    assert_eq!(template, "user:Camp plan");
    assert!(session
        .page_templates()
        .iter()
        .any(|t| t.id == template && t.user));

    // A new page from it, in the other section: same text, color, and rule lines.
    let home = section_id(&session, "Home");
    let made = run(
        &mut session,
        "insert.page_template",
        json!({ "template": template, "section": home }),
    )
    .unwrap();
    let page = made["page"].as_str().unwrap().to_owned();
    assert!(session
        .page_text(&page)
        .unwrap()
        .contains("The tent is green."));
    assert_eq!(session.page_style(), style);
    let title = title_of(&session, &page);

    // One undo removes it, one redo puts it back (the same step as New Page).
    run(&mut session, "edit.undo", Value::Null).unwrap();
    assert!(!session.notebooks()[0]
        .all_sections()
        .into_iter()
        .flat_map(|s| s.pages.iter())
        .any(|p| p.id == page));
    run(&mut session, "edit.redo", Value::Null).unwrap();

    // The files say the same: reopen the notebook and read the page back.
    let mut again = open(&nb);
    let id = page_id(&again, &title);
    show(&mut again, &id);
    assert!(again.page_text(&id).unwrap().contains("The tent is green."));
    assert_eq!(again.page_style().color, style.color, "page color");
    assert_eq!(
        again.page_style().rule_lines,
        style.rule_lines,
        "rule lines"
    );

    // A built-in template works there too, and deleting the user template is the same command.
    let todo = run(
        &mut session,
        "insert.page_template",
        json!({ "template": "meeting", "section": home }),
    )
    .unwrap();
    assert!(session
        .page_text(todo["page"].as_str().unwrap())
        .unwrap()
        .contains("Agenda"));
    run(
        &mut session,
        "insert.page_template_delete",
        json!({ "template": template }),
    )
    .unwrap();
    assert!(!session.page_templates().iter().any(|t| t.id == template));
}

#[test]
fn a_section_default_template_starts_new_pages_and_is_one_undo_step() {
    let data = tempfile::tempdir().unwrap();
    let _guard = override_data_dir(data.path());
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut session) = onenote_notebook(tmp.path());
    session.set_templates_dir(Some(tmp.path().join("templates")));
    let work = section_id(&session, "Work");
    let home = section_id(&session, "Home");

    let plan = page_id(&session, "Plan");
    show(&mut session, &plan);
    run(
        &mut session,
        "insert.page_template_save",
        json!({ "name": "Camp plan" }),
    )
    .unwrap();

    // Make it the default of Work.
    let out = run(
        &mut session,
        "insert.page_template_default",
        json!({ "template": "user:Camp plan", "section": work }),
    )
    .unwrap();
    assert_eq!(out["template"], "user:Camp plan");
    assert_eq!(
        session.section_default_template(&work).as_deref(),
        Some("user:Camp plan")
    );
    assert_eq!(session.section_default_template(&home), None);

    // New Page in Work starts from it; in Home it is blank.
    let made = run(&mut session, "page.new", json!({ "section": work })).unwrap();
    let id = made["id"].as_str().unwrap().to_owned();
    assert!(session
        .page_text(&id)
        .unwrap()
        .contains("The tent is green."));
    let blank = run(&mut session, "page.new", json!({ "section": home })).unwrap();
    assert!(!session
        .page_text(blank["id"].as_str().unwrap())
        .unwrap()
        .contains("The tent is green."));

    // The default is kept for the notebook, not for the session: a reopen still has it, and it
    // follows the section when it is renamed.
    let again = open(&nb);
    let work_again = section_id(&again, "Work");
    assert_eq!(
        again.section_default_template(&work_again).as_deref(),
        Some("user:Camp plan")
    );
    let renamed = run(
        &mut session,
        "section.rename",
        json!({ "id": work, "name": "Projects" }),
    )
    .unwrap();
    let renamed = renamed["id"].as_str().unwrap().to_owned();
    assert_eq!(
        session.section_default_template(&renamed).as_deref(),
        Some("user:Camp plan")
    );

    // Undo the rename, then the default itself; redo brings it back.
    run(&mut session, "edit.undo", Value::Null).unwrap();
    // Two page.new steps sit between the default and now: undo them too.
    run(&mut session, "edit.undo", Value::Null).unwrap();
    run(&mut session, "edit.undo", Value::Null).unwrap();
    run(&mut session, "edit.undo", Value::Null).unwrap();
    assert_eq!(session.section_default_template(&work), None);
    let again = open(&nb);
    assert_eq!(
        again.section_default_template(&section_id(&again, "Work")),
        None
    );
    for _ in 0..3 {
        run(&mut session, "edit.redo", Value::Null).unwrap();
    }
    run(&mut session, "edit.redo", Value::Null).unwrap();
    let work = section_id(&session, "Projects");
    assert_eq!(
        session.section_default_template(&work).as_deref(),
        Some("user:Camp plan")
    );

    // "No default" clears it.
    run(
        &mut session,
        "insert.page_template_default",
        json!({ "section": work }),
    )
    .unwrap();
    assert_eq!(session.section_default_template(&work), None);
}
