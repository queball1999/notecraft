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
        "Detailed Lecture Notes",
        "Simple Meeting Notes",
        "Detailed Meeting Notes",
        "To Do List",
        "Prioritized To Do List",
        "Weekly Planner",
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
fn a_saved_template_keeps_ink_shapes_positions_and_style_but_not_the_id_or_times() {
    let mut f = fixture();
    // Show the canvas page, which has an id, times, positions, ink, and a shape.
    let canvas = format!("{}/Canvas/B.notecraft", f.nb);
    run(&mut f.session, "nav.page.select", json!({ "id": canvas })).unwrap();
    let out = run(
        &mut f.session,
        "insert.page_template_save",
        json!({ "name": "Weekly review" }),
    )
    .unwrap();
    assert_eq!(out["template"], "user:Weekly review");

    // A page with a canvas block is a `.notecraft` template.
    assert!(!f
        .templates
        .path()
        .join("templates/Weekly review.md")
        .exists());
    let saved =
        fs::read_to_string(f.templates.path().join("templates/Weekly review.notecraft")).unwrap();
    assert!(saved.contains("Budget review"), "{saved}");
    assert!(!saved.contains("pg_01J9Z4B2M7XR"), "{saved}");
    assert!(saved.contains("notecraft-canvas") && saved.contains("notecraft:container"));
    assert!(
        saved.contains("paper: lined"),
        "the page style is kept: {saved}"
    );
    let read = notecraft_storage::read_canvas(&saved);
    assert_eq!(read.strokes.len(), 2, "ink is kept");
    assert_eq!(read.shapes.len(), 1, "shapes are kept");
    assert_eq!(read.containers.len(), 2, "container places are kept");

    let list = f.session.page_templates();
    let mine = list.iter().find(|t| t.id == "user:Weekly review").unwrap();
    assert!(mine.user && mine.category == "My Templates");
    let view = f.session.template_view("user:Weekly review").unwrap();
    assert_eq!(view.ink.as_ref().map(|l| l.strokes().len()), Some(2));
    assert!(view.text.contains("Budget review"));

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

    // A page made from it is a `.notecraft` page with the ink, the shape, the places, and the
    // paper, and it has no id yet.
    let work = format!("{}/Work", f.nb);
    let out = run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "user:Weekly review", "section": work }),
    )
    .unwrap();
    let page = out["page"].as_str().unwrap().to_owned();
    assert!(page.ends_with("Work/Weekly review.notecraft"), "{page}");
    let made = fs::read_to_string(f.dir.path().join("Work/Weekly review.notecraft")).unwrap();
    assert!(
        made.contains("Budget review") && made.contains("paper: lined"),
        "{made}"
    );
    assert!(!made.contains("pg_01J9Z4B2M7XR"));
    let again = notecraft_storage::read_canvas(&made);
    assert_eq!(
        (
            again.strokes.len(),
            again.shapes.len(),
            again.containers.len()
        ),
        (2, 1, 2)
    );
    use crate::view::PageStyle;
    assert_ne!(f.session.style_of(&page), PageStyle::default());
    // The session shows the ink and the places of the new page.
    f.session.load_current_page();
    assert_eq!(f.session.current_ink().map(|l| l.strokes().len()), Some(2));
    assert!(f.session.container(&page, "c1").pos.is_some());

    // One undo step removes the page again.
    assert_eq!(f.session.undo().as_deref(), Some("New page"));
    assert!(!f.dir.path().join("Work/Weekly review.notecraft").exists());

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
        .join("templates/Weekly review.notecraft")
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
fn a_plain_page_is_saved_as_a_markdown_template_without_its_id() {
    let mut f = fixture();
    let page = format!("{}/Work/A.md", f.nb);
    run(&mut f.session, "nav.page.select", json!({ "id": page })).unwrap();
    f.session.load_current_page();
    let out = run(
        &mut f.session,
        "insert.page_template_save",
        json!({ "name": "Plain" }),
    )
    .unwrap();
    assert_eq!(out["template"], "user:Plain");
    let saved = fs::read_to_string(f.templates.path().join("templates/Plain.md")).unwrap();
    assert!(saved.contains("alpha") && !saved.contains("notecraft-canvas"));
    assert!(!f
        .templates
        .path()
        .join("templates/Plain.attachments")
        .exists());
}

/// A tiny valid PNG (1x1), as the pictures tests make one.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0xa7, 0x35, 0x81, 0x84, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn pictures_are_copied_with_a_template_and_into_the_new_pages_section() {
    let mut f = fixture();
    // A page with a placed picture in the Home section.
    let text = "Hello\n\n![logo](attachments/3f9a2c-logo.png)\n\n```notecraft-canvas\n{\n  \"format\": 1,\n  \"images\": [\n    { \"id\": \"i1\", \"src\": \"attachments/3f9a2c-logo.png\", \"x\": 300, \"y\": 200 }\n  ]\n}\n```\n";
    fs::write(f.dir.path().join("Home/P.notecraft"), text).unwrap();
    fs::create_dir_all(f.dir.path().join("Home/attachments")).unwrap();
    fs::write(f.dir.path().join("Home/attachments/3f9a2c-logo.png"), PNG).unwrap();
    let opened = open_folder(f.dir.path()).unwrap();
    f.session = Session::new();
    f.session
        .set_clock(Clock::fixed(Stamp::new(2026, 11, 7, 9, 0).unwrap()));
    let nb = opened.notebook.id.clone();
    f.session.open_notebook(opened.notebook);
    f.session.set_notebook_root(&nb, f.dir.path());
    f.session
        .set_templates_dir(Some(f.templates.path().join("templates")));
    let page = format!("{nb}/Home/P.notecraft");
    run(&mut f.session, "nav.page.select", json!({ "id": page })).unwrap();
    f.session.load_current_page();

    run(
        &mut f.session,
        "insert.page_template_save",
        json!({ "name": "Logo page" }),
    )
    .unwrap();
    let kept = f
        .templates
        .path()
        .join("templates/Logo page.attachments/3f9a2c-logo.png");
    assert_eq!(fs::read(&kept).unwrap(), PNG, "the picture is kept");
    let tpl = f.session.template_text("user:Logo page").unwrap();
    assert_eq!(tpl.files.len(), 1);

    // Applying it in another section copies the picture into that section's attachments.
    let work = format!("{nb}/Work");
    let out = run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "user:Logo page", "section": work }),
    )
    .unwrap();
    let new_page = out["page"].as_str().unwrap().to_owned();
    assert!(new_page.ends_with("Work/Logo page.notecraft"), "{new_page}");
    let copied = f.dir.path().join("Work/attachments/3f9a2c-logo.png");
    assert_eq!(fs::read(&copied).unwrap(), PNG);
    let made = fs::read_to_string(f.dir.path().join("Work/Logo page.notecraft")).unwrap();
    assert_eq!(notecraft_storage::read_canvas(&made).objects.len(), 1);
    f.session.load_current_page();
    assert_eq!(f.session.page_objects(&new_page).len(), 1);

    // Undo removes the page and the copy; redo brings both back.
    assert_eq!(f.session.undo().as_deref(), Some("New page"));
    assert!(!copied.exists());
    assert_eq!(f.session.redo().as_deref(), Some("New page"));
    assert_eq!(fs::read(&copied).unwrap(), PNG);

    // A second page from it reuses the picture already there.
    run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "user:Logo page", "section": work }),
    )
    .unwrap();
    assert_eq!(fs::read(&copied).unwrap(), PNG);

    // Deleting the template removes its pictures too.
    run(
        &mut f.session,
        "insert.page_template_delete",
        json!({ "template": "user:Logo page" }),
    )
    .unwrap();
    assert!(!kept.exists());
    assert!(!f
        .templates
        .path()
        .join("templates/Logo page.attachments")
        .exists());
}

#[test]
fn a_built_in_with_shapes_makes_a_notecraft_page_and_blank_styles_set_the_page_style() {
    let mut f = fixture();
    let work = format!("{}/Work", f.nb);
    let out = run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "decor-header", "section": work }),
    )
    .unwrap();
    let page = out["page"].as_str().unwrap().to_owned();
    assert!(page.ends_with("Work/Untitled Page.notecraft"), "{page}");
    f.session.load_current_page();
    assert_eq!(
        f.session.current_shapes().map(|l| l.shapes().len()),
        Some(2),
        "the decorative shapes are on the page"
    );
    // A blank page style carries its page color and rule lines.
    let out = run(
        &mut f.session,
        "insert.page_template",
        json!({ "template": "blank-cream", "section": work }),
    )
    .unwrap();
    let cream = out["page"].as_str().unwrap().to_owned();
    let style = f.session.style_of(&cream);
    assert_eq!(style.color, Some([0xFF, 0xF8, 0xE1, 0xFF]));
    assert_eq!(style.rule_color, Some([0xC9, 0xB8, 0x8A, 0xFF]));
    assert_eq!(style.rule_lines, notecraft_canvas::RuleLines::Wide);
    // The preview of a template reads the same style.
    let view = f.session.template_view("blank-blue").unwrap();
    assert_eq!(
        view.style.rule_lines,
        notecraft_canvas::RuleLines::GridLarge
    );
    assert!(f.session.template_view("nonsense").is_none());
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
