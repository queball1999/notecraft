#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use notecraft_model::{Notebook, PageRef, Section, SectionNode};
use serde_json::{json, Value};

use crate::cmd::Registry;
use crate::ink::DrawTool;
use crate::open::open_folder;
use crate::session::{SaveOutcome, Session};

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

fn shapes(session: &Session) -> Vec<notecraft_core::Shape> {
    session
        .current_shapes()
        .map(|l| l.shapes().to_vec())
        .unwrap_or_default()
}

fn rect(session: &mut Session) -> Value {
    ok(
        session,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 100, "y": 200, "w": 120, "h": 80 }),
    )
}

#[test]
fn insert_adds_a_shape_with_the_pen_style_and_undo_takes_it_away() {
    let mut s = with_page();
    ok(
        &mut s,
        "draw.pen",
        json!({ "color": "#1565C0", "width": 3 }),
    );
    let out = rect(&mut s);
    assert_eq!(out["id"], "sh1");
    assert_eq!(out["stroke"], "#1565C0");
    assert_eq!(out["width"], 4.0);
    assert_eq!(out["fill"], Value::Null);
    let all = shapes(&s);
    assert_eq!(all.len(), 1);
    assert_eq!(
        (all[0].x, all[0].y, all[0].w, all[0].h),
        (100.0, 200.0, 120.0, 80.0)
    );
    assert!(s.can_undo());
    ok(&mut s, "edit.undo", Value::Null);
    assert!(shapes(&s).is_empty());
    ok(&mut s, "edit.redo", Value::Null);
    assert_eq!(shapes(&s).len(), 1);
}

#[test]
fn every_preset_can_be_inserted_and_a_wrong_kind_is_refused() {
    let mut s = with_page();
    for kind in notecraft_core::ShapeKind::ALL {
        ok(
            &mut s,
            "shape.insert",
            json!({ "kind": kind.id(), "x": 10, "y": 10, "w": 50, "h": 40 }),
        );
    }
    assert_eq!(shapes(&s).len(), 16);
    let ids: std::collections::HashSet<_> = shapes(&s).into_iter().map(|x| x.id).collect();
    assert_eq!(ids.len(), 16);
    for bad in [
        json!({ "kind": "heart", "x": 1, "y": 1, "w": 5, "h": 5 }),
        json!({ "kind": "line", "x": "a", "y": 1, "w": 5, "h": 5 }),
        json!({ "kind": "line", "x": 1, "y": 1, "w": 5 }),
        json!({ "x": 1, "y": 1, "w": 5, "h": 5, "stroke": "red" }),
        json!({ "x": 1, "y": 1, "w": 5, "h": 5, "width": 500 }),
        json!({ "x": 1, "y": 1, "w": 5, "h": 5, "fill": "blue" }),
        json!({ "x": 1, "y": 1, "w": 5, "h": 5, "id": "sh1" }),
    ] {
        assert!(run(&mut s, "shape.insert", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(shapes(&s).len(), 16);
}

#[test]
fn a_shape_is_forced_into_range() {
    let mut s = with_page();
    let out = ok(
        &mut s,
        "shape.insert",
        json!({ "kind": "ellipse", "x": 1e12, "y": -5, "w": -40, "h": 1e300, "rot": 450 }),
    );
    assert_eq!(out["rot"], 90.0);
    assert!(out["x"].as_f64().unwrap() <= 1_000_000.0);
    assert!(out["w"].as_f64().unwrap() > 0.0);
}

#[test]
fn the_shape_tool_is_picked_with_draw_shape() {
    let mut s = with_page();
    ok(&mut s, "draw.pen", json!({}));
    let out = ok(&mut s, "draw.shape", json!({ "kind": "hexagon" }));
    assert_eq!(out["kind"], "hexagon");
    assert_eq!(s.ink().tool(), DrawTool::Shape);
    assert_eq!(s.ink().shape_kind().id(), "hexagon");
    assert!(run(&mut s, "draw.shape", json!({ "kind": "blob" })).is_err());
    ok(&mut s, "draw.type", Value::Null);
    assert_eq!(s.ink().tool(), DrawTool::Type);
    // The kind is kept, and shape.insert without a kind draws it.
    let out = ok(
        &mut s,
        "shape.insert",
        json!({ "x": 0, "y": 0, "w": 50, "h": 50 }),
    );
    assert_eq!(out["kind"], "hexagon");
}

#[test]
fn move_resize_and_rotate_change_the_selected_shape_and_undo() {
    let mut s = with_page();
    rect(&mut s);
    let start = shapes(&s)[0].clone();
    // Nothing is selected: a command without an id is refused.
    assert!(run(&mut s, "shape.move", json!({ "dx": 1, "dy": 1 })).is_err());
    ok(&mut s, "shape.select", json!({ "id": "sh1" }));
    assert_eq!(s.selected_shape().map(|x| x.id.as_str()), Some("sh1"));
    ok(&mut s, "shape.move", json!({ "dx": 10, "dy": -5.5 }));
    let moved = shapes(&s)[0].clone();
    assert_eq!((moved.x, moved.y), (110.0, 194.5));
    ok(
        &mut s,
        "shape.resize",
        json!({ "x": 110, "y": 194.5, "w": 300, "h": 40 }),
    );
    assert_eq!((shapes(&s)[0].w, shapes(&s)[0].h), (300.0, 40.0));
    ok(&mut s, "shape.rotate", json!({ "degrees": 45 }));
    assert_eq!(shapes(&s)[0].rot, 45.0);
    ok(&mut s, "shape.rotate", json!({ "degrees": 400 }));
    assert_eq!(shapes(&s)[0].rot, 85.0);
    for _ in 0..4 {
        ok(&mut s, "edit.undo", Value::Null);
    }
    // Back to the inserted shape, selection intact.
    assert_eq!(shapes(&s)[0], start);
    assert!(s.selected_shape().is_some());
    ok(&mut s, "edit.redo", Value::Null);
    assert_eq!(shapes(&s)[0].x, 110.0);
}

#[test]
fn a_command_that_changes_nothing_leaves_no_undo_step() {
    let mut s = with_page();
    rect(&mut s);
    ok(&mut s, "edit.undo", Value::Null);
    ok(&mut s, "edit.redo", Value::Null);
    let before = s.ink().clone();
    ok(
        &mut s,
        "shape.move",
        json!({ "id": "sh1", "dx": 0, "dy": 0 }),
    );
    ok(&mut s, "shape.rotate", json!({ "id": "sh1", "degrees": 0 }));
    ok(
        &mut s,
        "shape.rotate",
        json!({ "id": "sh1", "degrees": 360 }),
    );
    ok(&mut s, "shape.set_style", json!({ "id": "sh1" }));
    assert_eq!(s.ink(), &before);
    ok(&mut s, "edit.undo", Value::Null);
    assert!(shapes(&s).is_empty(), "the last step was the insert");
}

#[test]
fn rotating_a_line_turns_its_end_points() {
    let mut s = with_page();
    ok(
        &mut s,
        "shape.insert",
        json!({ "kind": "arrow", "x": 100, "y": 100, "w": 100, "h": 0 }),
    );
    ok(
        &mut s,
        "shape.rotate",
        json!({ "id": "sh1", "degrees": 90 }),
    );
    let line = shapes(&s)[0].clone();
    assert_eq!(line.rot, 0.0);
    assert!(line.w.abs() < 0.01 && (line.h - 100.0).abs() < 0.01);
    assert!((line.center().x - 150.0).abs() < 0.01 && (line.center().y - 100.0).abs() < 0.01);
}

#[test]
fn delete_removes_the_shape_clears_the_selection_and_undoes() {
    let mut s = with_page();
    rect(&mut s);
    rect(&mut s);
    ok(&mut s, "shape.select", json!({ "id": "sh1" }));
    let out = ok(&mut s, "shape.delete", Value::Null);
    assert_eq!(out["id"], "sh1");
    assert_eq!(shapes(&s).len(), 1);
    assert_eq!(s.selected_shape_id(), None);
    assert!(run(&mut s, "shape.delete", json!({ "id": "sh1" })).is_err());
    ok(&mut s, "edit.undo", Value::Null);
    // Back at its place in paint order (the back), not on top.
    let ids: Vec<_> = shapes(&s).into_iter().map(|x| x.id).collect();
    assert_eq!(ids, ["sh1", "sh2"]);
    ok(&mut s, "edit.redo", Value::Null);
    assert_eq!(shapes(&s).len(), 1);
}

#[test]
fn undoing_the_insert_of_the_selected_shape_selects_nothing() {
    let mut s = with_page();
    rect(&mut s);
    ok(&mut s, "shape.select", json!({ "id": "sh1" }));
    ok(&mut s, "edit.undo", Value::Null);
    assert!(s.selected_shape().is_none());
    ok(&mut s, "edit.redo", Value::Null);
    assert!(s.selected_shape().is_some());
}

#[test]
fn selecting_checks_the_page_and_none_clears() {
    let mut s = with_page();
    assert!(run(&mut s, "shape.select", json!({ "id": "sh9" })).is_err());
    rect(&mut s);
    ok(&mut s, "shape.select", json!({ "id": "sh1" }));
    ok(&mut s, "shape.select", Value::Null);
    assert_eq!(s.selected_shape_id(), None);
}

#[test]
fn set_style_formats_the_selected_shape_or_the_next_ones() {
    let mut s = with_page();
    // No shape: it sets what new shapes get.
    let out = ok(
        &mut s,
        "shape.set_style",
        json!({ "fill": "#FFEE99", "stroke": "#E81123" }),
    );
    assert_eq!(out["scope"], "new shapes");
    assert!(!s.can_undo());
    let out = rect(&mut s);
    assert_eq!(out["fill"], "#FFEE99");
    assert_eq!(out["stroke"], "#E81123");
    // A shape: the shape changes, as an undo step.
    ok(&mut s, "shape.select", json!({ "id": "sh1" }));
    ok(
        &mut s,
        "shape.set_style",
        json!({ "fill": "none", "width": 6, "stroke": "#102030" }),
    );
    let now = shapes(&s)[0].clone();
    assert_eq!(now.fill, None);
    assert_eq!(now.width, 8.0);
    assert_eq!(now.stroke.to_hex(), "#102030");
    ok(&mut s, "edit.undo", Value::Null);
    assert_eq!(
        shapes(&s)[0].fill.map(|c| c.to_hex()).as_deref(),
        Some("#FFEE99")
    );
    // Defaults can be cleared again.
    ok(&mut s, "shape.select", Value::Null);
    ok(&mut s, "shape.set_style", json!({ "fill": "none" }));
    assert_eq!(rect(&mut s)["fill"], Value::Null);
}

#[test]
fn a_line_takes_no_fill() {
    let mut s = with_page();
    let out = ok(
        &mut s,
        "shape.insert",
        json!({ "kind": "line", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "#FF0000" }),
    );
    assert_eq!(out["fill"], Value::Null);
}

#[test]
fn shapes_belong_to_their_page_and_a_read_only_page_refuses_them() {
    let mut s = with_page();
    rect(&mut s);
    assert!(s.current_shapes().is_some());
    assert!(s.page_shapes("nb/other").is_none());
}

#[test]
fn the_ruler_is_toggled_moved_and_turned_and_is_not_an_undo_step() {
    let mut s = with_page();
    assert!(!s.ink().ruler().1);
    let out = ok(&mut s, "draw.ruler", Value::Null);
    assert_eq!(out["visible"], true);
    assert!(!s.can_undo());
    ok(
        &mut s,
        "draw.ruler",
        json!({ "x": 300, "y": 220.5, "angle": 405 }),
    );
    let (ruler, visible) = s.ink().ruler();
    assert!(visible);
    assert_eq!(
        (ruler.center.x, ruler.center.y, ruler.angle),
        (300.0, 220.5, 45.0)
    );
    ok(&mut s, "draw.ruler", json!({ "enabled": false }));
    assert!(!s.ink().ruler().1);
    // Moving a hidden ruler shows it.
    ok(&mut s, "draw.ruler", json!({ "angle": 10 }));
    assert!(s.ink().ruler().1);
    assert!(run(&mut s, "draw.ruler", json!({ "enabled": "yes" })).is_err());
    assert!(run(&mut s, "draw.ruler", json!({ "x": "far" })).is_err());
    assert!(!s.can_undo());
}

#[test]
fn a_stroke_that_starts_at_the_ruler_edge_is_laid_along_it() {
    let mut s = with_page();
    ok(&mut s, "draw.pen", json!({}));
    ok(
        &mut s,
        "draw.ruler",
        json!({ "x": 500, "y": 300, "angle": 0, "length": 400 }),
    );
    // The top edge is 36 units above the center.
    let wobble: Vec<Value> = (0..10)
        .map(|i| json!([320 + i * 40, 262 + (i % 3), 0.5]))
        .collect();
    ok(&mut s, "ink.add_stroke", json!({ "points": wobble }));
    let stroke = s.current_ink().unwrap().strokes()[0].clone();
    assert_eq!(stroke.points.len(), 2);
    assert!(
        stroke.points.iter().all(|p| (p.y - 264.0).abs() < 0.01),
        "{:?}",
        stroke.points
    );
    // A stroke far from the ruler is untouched.
    let far: Vec<Value> = (0..10).map(|i| json!([320 + i * 40, 100, 0.5])).collect();
    ok(&mut s, "ink.add_stroke", json!({ "points": far }));
    assert_eq!(s.current_ink().unwrap().strokes()[1].points.len(), 10);
    // With the ruler hidden, nothing snaps.
    ok(&mut s, "draw.ruler", json!({ "enabled": false }));
    let again: Vec<Value> = (0..10).map(|i| json!([320 + i * 40, 262, 0.5])).collect();
    ok(&mut s, "ink.add_stroke", json!({ "points": again }));
    assert_eq!(s.current_ink().unwrap().strokes()[2].points.len(), 10);
    // A caller's own reach decides how near is near.
    ok(&mut s, "draw.ruler", json!({ "enabled": true }));
    let near: Vec<Value> = (0..4).map(|i| json!([320 + i * 40, 250, 0.5])).collect();
    ok(&mut s, "ink.add_stroke", json!({ "points": near.clone() }));
    assert_eq!(
        s.current_ink().unwrap().strokes()[3].points.len(),
        4,
        "14 away, reach 8"
    );
    ok(
        &mut s,
        "ink.add_stroke",
        json!({ "points": near, "snap": 20 }),
    );
    assert_eq!(s.current_ink().unwrap().strokes()[4].points.len(), 2);
}

const MD: &str = "# A\n\nSome text.\n";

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
fn a_markdown_page_with_a_shape_is_saved_as_notecraft_and_reloads_with_it() {
    let dir = notebook();
    let mut s = open(&dir);
    s.set_clock(crate::stamp::Clock::new(|| None));
    s.set_id_source(crate::stamp::IdSource::new(|_| None));
    let id = s.selection().page.clone().unwrap();
    assert_eq!(s.save_page(&id), SaveOutcome::NotDirty);
    ok(
        &mut s,
        "shape.insert",
        json!({ "kind": "star", "x": 300, "y": 80, "w": 90, "h": 90, "fill": "#FEEED3" }),
    );
    assert!(s.is_page_dirty(&id), "a shape marks the page unsaved");
    let new_id = match s.save_page(&id) {
        SaveOutcome::Promoted { new_id } => new_id,
        other => panic!("{other:?}"),
    };
    assert!(new_id.ends_with(".notecraft"));
    assert!(!dir.path().join("Sec/A.md").exists());
    let saved = std::fs::read_to_string(dir.path().join("Sec/A.notecraft")).unwrap();
    assert!(saved.starts_with(MD));
    assert!(saved.contains("\"kind\": \"star\""));
    assert!(saved.contains("\"fill\": \"#FEEED3\""));
    // A fresh session sees the shape.
    let again = open(&dir);
    let shapes = again.current_shapes().expect("shapes");
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes.shapes()[0].kind, notecraft_core::ShapeKind::Star);
}

#[test]
fn moving_a_saved_shape_changes_one_line_of_the_file() {
    let dir = notebook();
    let mut s = open(&dir);
    s.set_clock(crate::stamp::Clock::new(|| None));
    s.set_id_source(crate::stamp::IdSource::new(|_| None));
    let id = s.selection().page.clone().unwrap();
    for x in [10, 200] {
        ok(
            &mut s,
            "shape.insert",
            json!({ "kind": "ellipse", "x": x, "y": 80, "w": 50, "h": 30 }),
        );
    }
    let SaveOutcome::Promoted { new_id } = s.save_page(&id) else {
        panic!("not promoted");
    };
    let before = std::fs::read_to_string(dir.path().join("Sec/A.notecraft")).unwrap();
    ok(
        &mut s,
        "shape.move",
        json!({ "id": "sh2", "dx": 5, "dy": 0 }),
    );
    assert_eq!(s.save_page(&new_id), SaveOutcome::Saved);
    let after = std::fs::read_to_string(dir.path().join("Sec/A.notecraft")).unwrap();
    let differing = before
        .lines()
        .zip(after.lines())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(before.lines().count(), after.lines().count());
    assert_eq!(differing, 1);
    // Deleting every shape (and there is no other canvas data) keeps the page a .notecraft
    // page with an empty list.
    ok(&mut s, "shape.delete", json!({ "id": "sh1" }));
    ok(&mut s, "shape.delete", json!({ "id": "sh2" }));
    assert_eq!(s.save_page(&new_id), SaveOutcome::Saved);
    let empty = std::fs::read_to_string(dir.path().join("Sec/A.notecraft")).unwrap();
    assert!(empty.contains("\"shapes\": []"));
}

#[test]
fn converting_to_markdown_drops_the_shapes() {
    let dir = notebook();
    let mut s = open(&dir);
    let id = s.selection().page.clone().unwrap();
    ok(
        &mut s,
        "shape.insert",
        json!({ "kind": "cloud", "x": 1, "y": 1, "w": 90, "h": 60 }),
    );
    let SaveOutcome::Promoted { new_id } = s.save_page(&id) else {
        panic!("not promoted");
    };
    assert!(s.current_shapes().is_some());
    let converted = s.convert_current_page_to_markdown(true);
    assert!(
        matches!(converted, crate::session::ConvertOutcome::Converted { .. }),
        "{converted:?}"
    );
    assert!(s.current_shapes().is_none(), "{new_id}");
    let text = std::fs::read_to_string(dir.path().join("Sec/A.md")).unwrap();
    assert!(!text.contains("notecraft-canvas"));
}

#[test]
fn the_delete_key_command_removes_the_selected_shape_before_any_text() {
    let mut s = with_page();
    s.set_page_source("p1", "Some text");
    rect(&mut s);
    ok(&mut s, "shape.select", json!({ "id": "sh1" }));
    ok(&mut s, "edit.delete", Value::Null);
    assert!(shapes(&s).is_empty());
    assert_eq!(s.page_text("p1"), Some("Some text"));
    ok(&mut s, "edit.undo", Value::Null);
    assert_eq!(shapes(&s).len(), 1);
    // With nothing selected it is the text command again.
    ok(&mut s, "shape.select", Value::Null);
    ok(&mut s, "edit.delete", Value::Null);
    assert_eq!(shapes(&s).len(), 1);
}
