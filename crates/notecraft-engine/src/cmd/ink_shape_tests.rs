#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Ink to Shape through the command registry: the mode toggle, a pen stroke that becomes a
//! shape, the two undo steps, and strokes that stay ink.

use notecraft_core::ShapeKind;
use notecraft_model::{Notebook, PageRef, Section, SectionNode};
use serde_json::{json, Value};

use crate::cmd::Registry;
use crate::open::open_folder;
use crate::session::Session;

fn with_page() -> Session {
    let section = Section {
        id: "s1".into(),
        name: "Notes".into(),
        color: 0,
        pages: vec![PageRef::new("p1", "One", 0)],
    };
    let notebook = Notebook {
        id: "nb".into(),
        name: "Notebook".into(),
        color: 0,
        sections: vec![SectionNode::Section(section)],
    };
    let mut session = Session::new();
    session.open_notebook(notebook);
    session
}

fn run(session: &mut Session, id: &str, args: Value) -> Result<Value, String> {
    Registry::builtin()
        .run(session, id, args)
        .map(|out| out.value)
        .map_err(|err| err.code().to_owned())
}

fn ok(session: &mut Session, id: &str, args: Value) -> Value {
    run(session, id, args).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// The points of a rectangle's outline from corner to corner, every 8 units, closing on the
/// start.
fn rectangle(x0: f32, y0: f32, x1: f32, y1: f32) -> Value {
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
    let mut points = Vec::new();
    for pair in corners.windows(2) {
        let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
        let steps = (((bx - ax).abs() + (by - ay).abs()) / 8.0).ceil().max(1.0) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            points.push(json!([ax + (bx - ax) * t, ay + (by - ay) * t, 0.5]));
        }
    }
    points.push(json!([x0, y0, 0.5]));
    Value::Array(points)
}

fn strokes(session: &Session) -> usize {
    session.current_ink().map_or(0, |layer| layer.len())
}

fn shapes(session: &Session) -> Vec<notecraft_core::Shape> {
    session
        .current_shapes()
        .map(|l| l.shapes().to_vec())
        .unwrap_or_default()
}

#[test]
fn the_mode_is_off_until_turned_on_and_toggles() {
    let mut s = with_page();
    assert!(!s.ink().ink_to_shape());
    assert_eq!(
        ok(&mut s, "draw.ink_to_shape", Value::Null)["enabled"],
        true
    );
    assert!(s.ink().ink_to_shape());
    assert_eq!(
        ok(&mut s, "draw.ink_to_shape", Value::Null)["enabled"],
        false
    );
    ok(&mut s, "draw.ink_to_shape", json!({ "enabled": true }));
    ok(&mut s, "draw.ink_to_shape", json!({ "enabled": true }));
    assert!(s.ink().ink_to_shape());
    assert!(run(&mut s, "draw.ink_to_shape", json!({ "enabled": "yes" })).is_err());
    ok(&mut s, "draw.ink_to_shape", json!({ "enabled": false }));
    assert!(!s.ink().ink_to_shape());
}

#[test]
fn with_the_mode_off_a_rectangle_stays_ink() {
    let mut s = with_page();
    let out = ok(
        &mut s,
        "ink.add_stroke",
        json!({ "points": rectangle(100.0, 100.0, 300.0, 220.0) }),
    );
    assert!(out.get("shape").is_none());
    assert_eq!((strokes(&s), shapes(&s).len()), (1, 0));
}

#[test]
fn a_rectangle_becomes_a_shape_in_the_pens_color_and_width_and_undo_restores_the_ink() {
    let mut s = with_page();
    ok(
        &mut s,
        "draw.pen",
        json!({ "color": "#E81123", "width": 3 }),
    );
    ok(&mut s, "draw.ink_to_shape", json!({ "enabled": true }));
    let out = ok(
        &mut s,
        "ink.add_stroke",
        json!({ "points": rectangle(100.0, 100.0, 300.0, 220.0) }),
    );
    assert_eq!(out["shape"], "sh1");
    assert_eq!(strokes(&s), 0);
    let all = shapes(&s);
    assert_eq!(all.len(), 1);
    let shape = &all[0];
    assert_eq!(shape.kind, ShapeKind::Rectangle);
    assert_eq!(shape.stroke.to_hex(), "#E81123");
    assert_eq!(shape.width, 4.0);
    assert!(shape.fill.is_none());
    assert!(
        (shape.w - 200.0).abs() < 4.0 && (shape.h - 120.0).abs() < 4.0,
        "{shape:?}"
    );

    // One undo step brings the drawn ink back and takes the shape away.
    assert_eq!(
        ok(&mut s, "edit.undo", Value::Null)["label"],
        "Ink to shape"
    );
    assert_eq!((strokes(&s), shapes(&s).len()), (1, 0));
    let stroke = s.current_ink().unwrap().strokes()[0].clone();
    assert_eq!(stroke.color.to_hex(), "#E81123");
    // The next undo takes the stroke itself away; redo twice puts it all back.
    ok(&mut s, "edit.undo", Value::Null);
    assert_eq!((strokes(&s), shapes(&s).len()), (0, 0));
    ok(&mut s, "edit.redo", Value::Null);
    assert_eq!((strokes(&s), shapes(&s).len()), (1, 0));
    ok(&mut s, "edit.redo", Value::Null);
    assert_eq!((strokes(&s), shapes(&s).len()), (0, 1));
}

#[test]
fn small_strokes_highlighter_strokes_and_scribbles_stay_ink() {
    let mut s = with_page();
    ok(&mut s, "draw.ink_to_shape", json!({ "enabled": true }));
    // A rectangle under the minimum size.
    let out = ok(
        &mut s,
        "ink.add_stroke",
        json!({ "points": rectangle(50.0, 50.0, 80.0, 70.0) }),
    );
    assert!(out.get("shape").is_none());
    // A zigzag.
    let zigzag: Vec<Value> = (0..40)
        .map(|i| json!([i as f32 * 8.0, if i % 2 == 0 { 0.0 } else { 90.0 }, 0.5]))
        .collect();
    ok(&mut s, "ink.add_stroke", json!({ "points": zigzag }));
    // A highlighter stroke is never turned into a shape.
    ok(&mut s, "draw.highlighter", Value::Null);
    ok(
        &mut s,
        "ink.add_stroke",
        json!({ "points": rectangle(100.0, 300.0, 300.0, 420.0) }),
    );
    assert_eq!((strokes(&s), shapes(&s).len()), (3, 0));
}

#[test]
fn a_line_and_an_ellipse_are_recognized_with_their_kind() {
    let mut s = with_page();
    ok(&mut s, "draw.ink_to_shape", json!({ "enabled": true }));
    let line: Vec<Value> = (0..=30)
        .map(|i| json!([100.0 + i as f32 * 10.0, 100.0 + i as f32 * 5.0, 0.5]))
        .collect();
    ok(&mut s, "ink.add_stroke", json!({ "points": line }));
    let ring: Vec<Value> = (0..=48)
        .map(|i| {
            let a = i as f32 / 48.0 * std::f32::consts::TAU;
            json!([400.0 + 120.0 * a.cos(), 300.0 + 70.0 * a.sin(), 0.5])
        })
        .collect();
    ok(&mut s, "ink.add_stroke", json!({ "points": ring }));
    let kinds: Vec<ShapeKind> = shapes(&s).iter().map(|x| x.kind).collect();
    assert_eq!(kinds, vec![ShapeKind::Line, ShapeKind::Ellipse]);
    assert_eq!(strokes(&s), 0);
}

#[test]
fn ink_to_shape_converts_a_chosen_stroke_on_request() {
    let mut s = with_page();
    ok(
        &mut s,
        "ink.add_stroke",
        json!({ "points": rectangle(100.0, 100.0, 300.0, 220.0) }),
    );
    let zigzag: Vec<Value> = (0..40)
        .map(|i| json!([i as f32 * 8.0, if i % 2 == 0 { 0.0 } else { 90.0 }, 0.5]))
        .collect();
    ok(&mut s, "ink.add_stroke", json!({ "points": zigzag }));
    // The topmost pen stroke is the zigzag: it stays.
    assert_eq!(ok(&mut s, "ink.to_shape", Value::Null)["converted"], false);
    assert_eq!(strokes(&s), 2);
    // A strict threshold refuses even the rectangle; the stroke is named by id.
    assert_eq!(
        ok(
            &mut s,
            "ink.to_shape",
            json!({ "id": "s1", "threshold": 1.0 })
        )["converted"],
        false
    );
    let out = ok(&mut s, "ink.to_shape", json!({ "id": "s1" }));
    assert_eq!(out["converted"], true);
    assert_eq!(out["shape"]["kind"], "rectangle");
    assert_eq!((strokes(&s), shapes(&s).len()), (1, 1));
    // Undo is one step.
    ok(&mut s, "edit.undo", Value::Null);
    assert_eq!((strokes(&s), shapes(&s).len()), (2, 0));
    // The stroke came back where it was, under the zigzag.
    assert_eq!(s.current_ink().unwrap().strokes()[0].id, "s1");
    // A stroke that is not there is nothing to convert; a bad threshold is refused.
    let gone = ok(&mut s, "ink.to_shape", json!({ "id": "nope" }));
    assert_eq!(gone["converted"], false);
    for bad in [json!({ "threshold": 2 }), json!({ "threshold": "high" })] {
        assert!(run(&mut s, "ink.to_shape", bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn without_a_page_the_command_is_refused() {
    let mut s = Session::new();
    assert!(run(&mut s, "ink.to_shape", Value::Null).is_err());
}

const MD: &str = "# A\n\nSome words.\n";

fn notebook() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join("Sec")).unwrap();
    std::fs::write(dir.path().join("Sec/A.md"), MD).unwrap();
    dir
}

fn open(dir: &tempfile::TempDir) -> Session {
    let mut session = Session::new();
    let opened = open_folder(dir.path()).unwrap();
    let id = opened.notebook.id.clone();
    session.open_notebook(opened.notebook);
    session.set_notebook_root(&id, dir.path());
    session.load_current_page();
    session
}

#[test]
fn a_converted_stroke_is_saved_as_a_shape_and_not_as_ink() {
    let dir = notebook();
    let mut s = open(&dir);
    let id = s.selection().page.clone().unwrap();
    ok(&mut s, "draw.ink_to_shape", json!({ "enabled": true }));
    ok(
        &mut s,
        "ink.add_stroke",
        json!({ "points": rectangle(100.0, 100.0, 300.0, 220.0) }),
    );
    assert!(
        s.is_page_dirty(&id),
        "the conversion leaves the page unsaved"
    );
    let new_id = match s.save_page(&id) {
        crate::session::SaveOutcome::Promoted { new_id } => new_id,
        other => panic!("{other:?}"),
    };
    assert!(new_id.ends_with(".notecraft"));
    let saved = std::fs::read_to_string(dir.path().join("Sec/A.notecraft")).unwrap();
    assert!(saved.contains("\"kind\": \"rectangle\""), "{saved}");
    assert!(!saved.contains("\"points\""), "no ink is left: {saved}");
    let again = open(&dir);
    assert_eq!(again.current_ink().map_or(0, |l| l.len()), 0);
    assert_eq!(again.current_shapes().unwrap().len(), 1);
}
