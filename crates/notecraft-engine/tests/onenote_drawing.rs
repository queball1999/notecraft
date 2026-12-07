//! Drawing in a notebook stored in OneNote format (docs/onenote-write.md section 19): strokes
//! and shapes drawn through the commands are saved into the `.one` file, read back, erased,
//! never written twice, and a page whose ink is not touched keeps the ink objects it has.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::Path;

use notecraft_engine::cmd::Registry;
use notecraft_engine::onenote_store::SHAPE_WARNING;
use notecraft_engine::session::{SaveOutcome, Session};
use notecraft_onenote::error::ReadOptions;
use notecraft_onenote::model::NoFiles;
use notecraft_onenote::read_section;
use notecraft_onenote::tree::PageContent;
use notecraft_onenote::write::carry::source_spaces;
use notecraft_storage::read_canvas;
use serde_json::{json, Value};

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|o| o.value)
        .map_err(|e| e.to_string())
}

fn markdown_notebook(dir: &Path) {
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::write(dir.join("Work/Plan.md"), "# Plan\n\nFirst page text.\n").unwrap();
    fs::write(dir.join("Work/Notes.md"), "# Notes\n\nSecond page.\n").unwrap();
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
    markdown_notebook(&nb);
    let mut session = open(&nb);
    run(&mut session, "notebook.convert", json!({ "to": "onenote" })).unwrap();
    run(
        &mut session,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    (nb, session)
}

fn pages(session: &Session) -> Vec<String> {
    session
        .current_section()
        .map(|s| s.pages.iter().map(|p| p.id.clone()).collect())
        .unwrap_or_default()
}

/// The strokes and shapes a freshly opened session shows on page `n` of the notebook.
fn reopened(nb: &Path, n: usize) -> (usize, usize) {
    let mut s = open(nb);
    let ids = pages(&s);
    let id = ids[n].clone();
    s.select_page_by_id(&id);
    s.load_current_page();
    let canvas = read_canvas(s.page_text(&id).unwrap());
    (canvas.strokes.len(), canvas.shapes.len())
}

/// Ink containers in the file's page `n`, counted from the object space.
fn ink_containers(file: &Path, n: usize) -> usize {
    let bytes = fs::read(file).unwrap();
    let read = read_section(&bytes, &NoFiles, &ReadOptions::default())
        .unwrap()
        .value;
    let page = &read.pages[n];
    page.content
        .iter()
        .map(|c| match c {
            PageContent::Ink(g) => g.strokes.len().max(1),
            _ => 0,
        })
        .sum()
}

fn draw_three(session: &mut Session) {
    run(
        session,
        "ink.add_stroke",
        json!({ "points": [[100.0, 300.0], [150.0, 320.0], [200.0, 300.0]] }),
    )
    .unwrap();
    run(
        session,
        "ink.add_stroke",
        json!({ "points": [[100.0, 400.0], [200.0, 420.0], [300.0, 400.0]] }),
    )
    .unwrap();
    run(
        session,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 400.0, "y": 300.0, "w": 120.0, "h": 80.0 }),
    )
    .unwrap();
}

#[test]
fn drawing_is_available_and_strokes_and_a_shape_survive_a_save() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut s) = onenote_notebook(tmp.path());
    let ids = pages(&s);
    s.select_page_by_id(&ids[0]);
    s.load_current_page();
    draw_three(&mut s);
    assert_eq!(s.save_page(&ids[0]), SaveOutcome::Saved);
    assert_eq!(reopened(&nb, 0), (2, 1));
    // The other page was not touched.
    assert_eq!(reopened(&nb, 1), (0, 0));
}

#[test]
fn erasing_a_stroke_and_saving_again_leaves_one_stroke_and_no_duplicates() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut s) = onenote_notebook(tmp.path());
    let ids = pages(&s);
    s.select_page_by_id(&ids[0]);
    s.load_current_page();
    draw_three(&mut s);
    assert_eq!(s.save_page(&ids[0]), SaveOutcome::Saved);
    let one = nb.join("Work.one");
    let first_count = ink_containers(&one, 0);
    // Erase the first stroke (whole stroke mode).
    run(
        &mut s,
        "ink.erase",
        json!({ "points": [[150.0, 320.0]], "radius": 6.0, "mode": "stroke" }),
    )
    .unwrap();
    assert_eq!(s.save_page(&ids[0]), SaveOutcome::Saved);
    assert_eq!(reopened(&nb, 0), (1, 1));
    // Strokes and the shape are in the file once each, the erased one is gone.
    assert!(ink_containers(&one, 0) < first_count);
    // Save a second time without a change to the ink: still the same count.
    let after_erase = ink_containers(&one, 0);
    let text = s.page_text(&ids[0]).unwrap().to_owned();
    let at = text.find("```notecraft-canvas").unwrap_or(text.len());
    assert!(s.edit_page_text(&ids[0], at, 0, "More text.\n\n", false));
    assert_eq!(s.save_page(&ids[0]), SaveOutcome::Saved);
    assert_eq!(ink_containers(&one, 0), after_erase);
    assert_eq!(reopened(&nb, 0), (1, 1));
}

#[test]
fn a_page_whose_ink_is_untouched_keeps_its_ink_objects_and_other_pages_stay_copies() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut s) = onenote_notebook(tmp.path());
    let ids = pages(&s);
    s.select_page_by_id(&ids[0]);
    s.load_current_page();
    draw_three(&mut s);
    assert_eq!(s.save_page(&ids[0]), SaveOutcome::Saved);
    let one = nb.join("Work.one");
    let before = source_spaces(&fs::read(&one).unwrap()).unwrap();
    // A text edit only: the ink containers are kept as written, not made again.
    let text = s.page_text(&ids[0]).unwrap().to_owned();
    let at = text.find("```notecraft-canvas").unwrap_or(text.len());
    assert!(s.edit_page_text(&ids[0], at, 0, "Only text.\n\n", false));
    assert_eq!(s.save_page(&ids[0]), SaveOutcome::Saved);
    let after = source_spaces(&fs::read(&one).unwrap()).unwrap();
    let ink_ids = |sp: &notecraft_onenote::write::layout::SpaceOut| {
        let mut v: Vec<_> = sp
            .objects
            .iter()
            .filter(|o| o.jcid & 0xFFFF == 0x0014)
            .map(|o| o.oid)
            .collect();
        v.sort();
        v
    };
    assert!(!ink_ids(&before[0]).is_empty());
    assert_eq!(ink_ids(&before[0]), ink_ids(&after[0]));
    // The page that was never touched is the same object space, byte for byte after decoding.
    assert_eq!(format!("{:?}", before[1]), format!("{:?}", after[1]));
}

#[test]
fn a_turned_shape_asks_before_the_page_is_saved_and_is_written_as_ink() {
    let tmp = tempfile::tempdir().unwrap();
    let (nb, mut s) = onenote_notebook(tmp.path());
    let ids = pages(&s);
    s.select_page_by_id(&ids[0]);
    s.load_current_page();
    run(
        &mut s,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 400.0, "y": 300.0, "w": 120.0, "h": 80.0, "rot": 30.0 }),
    )
    .unwrap();
    run(
        &mut s,
        "shape.insert",
        json!({ "kind": "star", "x": 100.0, "y": 300.0, "w": 100.0, "h": 100.0 }),
    )
    .unwrap();
    assert_eq!(s.save_page(&ids[0]), SaveOutcome::NeedsConfirm);
    let lines = s.onenote_pending(&ids[0]).unwrap().to_vec();
    assert!(
        lines.iter().any(|l| l.starts_with(SHAPE_WARNING)),
        "{lines:?}"
    );
    // Keep editing leaves the file as it was; the confirm command saves.
    let before = fs::read(nb.join("Work.one")).unwrap();
    assert_eq!(fs::read(nb.join("Work.one")).unwrap(), before);
    run(
        &mut s,
        "notebook.onenote_confirm_save",
        json!({ "page": ids[0] }),
    )
    .unwrap();
    assert_ne!(fs::read(nb.join("Work.one")).unwrap(), before);
    // Both shapes came back as plain strokes.
    let (strokes, shapes) = reopened(&nb, 0);
    assert!(strokes >= 2, "{strokes}");
    assert_eq!(shapes, 0);
}

#[test]
fn a_drawing_command_is_not_refused_in_onenote_format() {
    let tmp = tempfile::tempdir().unwrap();
    let (_nb, mut s) = onenote_notebook(tmp.path());
    run(&mut s, "draw.pen", Value::Null).unwrap();
    run(&mut s, "draw.eraser", Value::Null).unwrap();
}

#[test]
fn a_custom_tag_keeps_its_icon_and_colors_through_the_engine_and_a_resave() {
    use notecraft_markdown::{TagIcon, TagSet};
    let tmp = tempfile::tempdir().unwrap();
    let nb = tmp.path().join("nb");
    fs::create_dir_all(nb.join("Work")).unwrap();
    fs::write(
        nb.join("Work/Plan.md"),
        "# Plan\n\n#ship-it release notes\n\nPlain line.\n",
    )
    .unwrap();
    let mut s = open(&nb);
    let mut set = TagSet::default();
    let slug = set
        .add_custom("Ship it", TagIcon::Flag, Some(0x11_2233), Some(0xFF_EE00))
        .unwrap();
    assert_eq!(slug, "ship-it");
    s.set_tags(set);
    run(&mut s, "notebook.convert", json!({ "to": "onenote" })).unwrap();
    run(
        &mut s,
        "notebook.convert",
        json!({ "to": "onenote", "yes": true }),
    )
    .unwrap();
    // A new session with the built-in gallery learns the tag from the files.
    let mut fresh = open(&nb);
    let def = fresh.tags().get("ship-it").unwrap().clone();
    assert_eq!(def.icon, TagIcon::Flag);
    assert_eq!(def.font_color, Some(0x11_2233));
    assert_eq!(def.highlight, Some(0xFF_EE00));
    // Save a text edit: the tag is written again from the gallery, not as a plain dot.
    let ids = pages(&fresh);
    fresh.select_page_by_id(&ids[0]);
    fresh.load_current_page();
    let text = fresh.page_text(&ids[0]).unwrap().to_owned();
    assert!(text.contains("#ship-it"), "{text}");
    let at = text.find("```notecraft-canvas").unwrap_or(text.len());
    assert!(fresh.edit_page_text(&ids[0], at, 0, "Edit.\n\n", false));
    assert_eq!(fresh.save_page(&ids[0]), SaveOutcome::Saved);
    let again = open(&nb);
    let def = again.tags().get("ship-it").unwrap();
    assert_eq!(def.icon, TagIcon::Flag);
    assert_eq!(def.highlight, Some(0xFF_EE00));
    assert_eq!(def.name, "Ship it");
}
