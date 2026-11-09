#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;

use serde_json::json;

use super::*;
use crate::cmd::Registry;
use crate::open::open_folder;
use crate::stamp::{Clock, Stamp};

const BASIC: &str = include_str!("../../../../../testdata/notecraft/ink-basic.notecraft");

struct Fixture {
    dir: tempfile::TempDir,
    templates: tempfile::TempDir,
    session: Session,
    nb: String,
}

fn fixture() -> Fixture {
    let dir = tempfile::TempDir::new().unwrap();
    for (rel, text) in [
        ("Work/A.md", "alpha\n"),
        ("Home/D.md", "delta\n"),
        ("Canvas/B.notecraft", BASIC),
    ] {
        let path = dir.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let templates = tempfile::TempDir::new().unwrap();
    let mut session = Session::new();
    session.set_clock(Clock::fixed(Stamp::new(2026, 11, 7, 9, 0).unwrap()));
    let opened = open_folder(dir.path()).unwrap();
    let nb = opened.notebook.id.clone();
    session.open_notebook(opened.notebook);
    session.set_notebook_root(&nb, dir.path());
    session.set_templates_dir(Some(templates.path().join("templates")));
    Fixture {
        dir,
        templates,
        session,
        nb,
    }
}

fn run(
    s: &mut Session,
    id: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, crate::cmd::CommandError> {
    Registry::builtin().run(s, id, args).map(|out| out.value)
}

fn pages(s: &Session, section: &str) -> Vec<String> {
    s.current_notebook()
        .unwrap()
        .section(section)
        .map(|sec| sec.pages.iter().map(|p| p.title.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn the_built_in_templates_make_original_pages_in_one_undo_step() {
    let mut f = fixture();
    let work = format!("{}/Work", f.nb);
    let names: Vec<String> = f
        .session
        .page_templates()
        .iter()
        .map(|t| t.name.clone())
        .collect();
    for name in [
        "Blank",
        "Simple Lecture Notes",
        "Meeting Notes",
        "To Do List",
        "Project Overview",
    ] {
        assert!(names.contains(&name.to_owned()), "{name}");
    }

    let out = run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "meeting", "section": work }),
    )
    .unwrap();
    let page = out["page"].as_str().unwrap().to_owned();
    assert_eq!(page, format!("{}/Work/Meeting Notes.md", f.nb));
    assert_eq!(f.session.selection().page.as_deref(), Some(page.as_str()));
    let text = fs::read_to_string(f.dir.path().join("Work/Meeting Notes.md")).unwrap();
    assert!(text.contains("Date: 11/7/2026"), "{text}");
    assert!(text.contains("## Agenda") && text.contains("- [ ] "));
    assert_eq!(pages(&f.session, &work), ["A", "Meeting Notes"]);

    // The same template again is numbered, never overwritten.
    run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "meeting" }),
    )
    .unwrap();
    assert_eq!(
        pages(&f.session, &work),
        ["A", "Meeting Notes", "Meeting Notes 2"]
    );

    // One undo step each.
    assert_eq!(f.session.undo().as_deref(), Some("New page"));
    assert_eq!(pages(&f.session, &work), ["A", "Meeting Notes"]);
    assert_eq!(f.session.undo().as_deref(), Some("New page"));
    assert_eq!(pages(&f.session, &work), ["A"]);
    assert!(!f.dir.path().join("Work/Meeting Notes.md").exists());
    assert_eq!(f.session.redo().as_deref(), Some("New page"));
    assert_eq!(
        fs::read_to_string(f.dir.path().join("Work/Meeting Notes.md")).unwrap(),
        text
    );

    // Blank is an empty page named like any new page.
    let out = run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "blank" }),
    )
    .unwrap();
    assert!(out["page"].as_str().unwrap().ends_with("Untitled Page.md"));
    assert!(run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "nonsense" })
    )
    .is_err());
}

#[test]
fn without_a_template_the_command_opens_the_pane_and_closes_the_others() {
    let mut f = fixture();
    run(&mut f.session, "search.open", json!({})).unwrap();
    assert!(f.session.search().open);
    let out = run(&mut f.session, "insert.page_template", json!({})).unwrap();
    assert!(f.session.templates_state().open);
    assert!(!f.session.search().open);
    assert!(out["templates"].as_array().unwrap().len() >= 5);
    // Another pane takes its place.
    run(&mut f.session, "history.recycle_bin", json!({})).unwrap();
    assert!(!f.session.templates_state().open && f.session.recycle().open);
    run(&mut f.session, "search.open", json!({})).unwrap();
    assert!(!f.session.recycle().open);
    run(&mut f.session, "insert.page_template", json!({})).unwrap();
    run(&mut f.session, "insert.page_template_close", json!({})).unwrap();
    assert!(!f.session.templates_state().open);
}

#[test]
fn the_current_page_is_saved_as_a_template_without_its_id_ink_or_times() {
    let mut f = fixture();
    // Show the canvas page, which has an id, times, positions, and ink.
    let canvas = format!("{}/Canvas/B.notecraft", f.nb);
    run(&mut f.session, "nav.page.select", json!({ "id": canvas })).unwrap();
    let out = run(
        &mut f.session,
        "insert.page_template_save",
        json!({ "name": "Weekly review" }),
    )
    .unwrap();
    assert_eq!(out["template"], "user:Weekly review");

    let saved = fs::read_to_string(f.templates.path().join("templates/Weekly review.md")).unwrap();
    assert!(saved.contains("Budget review"), "{saved}");
    assert!(!saved.contains("pg_01J9Z4B2M7XR"), "{saved}");
    assert!(!saved.contains("notecraft-canvas") && !saved.contains("notecraft:container"));
    assert!(
        saved.contains("paper: lined"),
        "the page style is kept: {saved}"
    );

    let list = f.session.page_templates();
    let mine = list.iter().find(|t| t.id == "user:Weekly review").unwrap();
    assert!(mine.user && mine.category == "My Templates");

    // A name that is taken is refused, a missing name too.
    assert!(run(
        &mut f.session,
        "insert.page_template_save",
        json!({ "name": "Weekly review" })
    )
    .is_err());
    assert!(run(
        &mut f.session,
        "insert.page_template_save",
        json!({ "name": "  " })
    )
    .is_err());

    // A page made from it carries the text and the paper, and a fresh page has no id.
    let work = format!("{}/Work", f.nb);
    let out = run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "user:Weekly review", "section": work }),
    )
    .unwrap();
    let page = out["page"].as_str().unwrap();
    assert!(page.ends_with("Work/Weekly review.md"));
    let made = fs::read_to_string(f.dir.path().join("Work/Weekly review.md")).unwrap();
    assert!(
        made.contains("Budget review") && made.contains("paper: lined"),
        "{made}"
    );
    assert!(!made.contains("pg_01J9Z4B2M7XR"));
    use crate::view::PageStyle;
    assert_ne!(f.session.style_of(page), PageStyle::default());

    // Deleting a template of your own removes the file; built-in ones cannot be deleted.
    run(
        &mut f.session,
        "insert.page_template_delete",
        json!({ "template": "user:Weekly review" }),
    )
    .unwrap();
    assert!(!f
        .templates
        .path()
        .join("templates/Weekly review.md")
        .exists());
    assert!(run(
        &mut f.session,
        "insert.page_template_delete",
        json!({ "template": "meeting" })
    )
    .is_err());
    assert!(run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "user:Weekly review" })
    )
    .is_err());
}

#[test]
fn saving_a_template_needs_a_settings_folder() {
    let mut f = fixture();
    f.session.set_templates_dir(None);
    assert!(run(
        &mut f.session,
        "insert.page_template_save",
        json!({ "name": "x" })
    )
    .is_err());
    assert_eq!(
        f.session.page_templates().len(),
        crate::templates::built_in_templates().len()
    );
}

#[test]
fn a_section_default_template_starts_new_pages_and_is_one_undo_step() {
    let mut f = fixture();
    let work = format!("{}/Work", f.nb);
    let home = format!("{}/Home", f.nb);
    assert_eq!(f.session.section_default_template(&work), None);

    let out = run(
        &mut f.session,
        "insert.page_template_default",
        json!({ "template": "todo", "section": work }),
    )
    .unwrap();
    assert_eq!(out["template"], "todo");
    assert_eq!(
        f.session.section_default_template(&work).as_deref(),
        Some("todo")
    );
    let config = fs::read_to_string(f.dir.path().join("Work/.section.toml")).unwrap();
    assert!(config.contains("default_template = \"todo\""), "{config}");

    // New Page in that section starts from it; another section does not.
    run(&mut f.session, "nav.section.select", json!({ "id": work })).unwrap();
    run(&mut f.session, "page.new", json!({})).unwrap();
    let text = fs::read_to_string(f.dir.path().join("Work/Untitled Page.md")).unwrap();
    assert!(text.contains("## Today"), "{text}");
    run(&mut f.session, "nav.section.select", json!({ "id": home })).unwrap();
    run(&mut f.session, "page.new", json!({})).unwrap();
    assert_eq!(
        fs::read_to_string(f.dir.path().join("Home/Untitled Page.md")).unwrap(),
        ""
    );

    // The default is itself an undo step.
    assert!(f.session.undo().is_some(), "page.new");
    assert!(f.session.undo().is_some(), "page.new");
    assert_eq!(f.session.undo().as_deref(), Some("Default template"));
    assert_eq!(f.session.section_default_template(&work), None);
    assert_eq!(f.session.redo().as_deref(), Some("Default template"));
    assert_eq!(
        f.session.section_default_template(&work).as_deref(),
        Some("todo")
    );

    // "blank", none, and the empty string clear it; the settings keep their other keys.
    run(
        &mut f.session,
        "insert.page_template_default",
        json!({ "section": work }),
    )
    .unwrap();
    assert_eq!(f.session.section_default_template(&work), None);
    assert!(!fs::read_to_string(f.dir.path().join("Work/.section.toml"))
        .unwrap()
        .contains("default_template"));

    // Unknown templates and section groups are refused.
    assert!(run(
        &mut f.session,
        "insert.page_template_default",
        json!({ "template": "nope", "section": work })
    )
    .is_err());
}

#[test]
fn a_default_that_is_missing_falls_back_to_a_blank_page() {
    let mut f = fixture();
    let work = format!("{}/Work", f.nb);
    fs::write(
        f.dir.path().join("Work/.section.toml"),
        "kind = \"section\"\ndefault_template = \"user:Gone\"\nunknown = 7\n",
    )
    .unwrap();
    run(&mut f.session, "nav.section.select", json!({ "id": work })).unwrap();
    run(&mut f.session, "page.new", json!({})).unwrap();
    assert_eq!(
        fs::read_to_string(f.dir.path().join("Work/Untitled Page.md")).unwrap(),
        ""
    );
    // Unknown keys survive a rewrite of the settings.
    run(
        &mut f.session,
        "insert.page_template_default",
        json!({ "template": "lecture", "section": work }),
    )
    .unwrap();
    let config = fs::read_to_string(f.dir.path().join("Work/.section.toml")).unwrap();
    assert!(config.contains("unknown = 7") && config.contains("default_template = \"lecture\""));
}
