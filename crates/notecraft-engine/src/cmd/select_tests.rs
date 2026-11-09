#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Tests for the selection commands (PR 3.3): the lasso pick rule across object kinds, move,
//! delete, and recolor with undo, the Arrange commands, Insert Space, and the settings.

use notecraft_core::Vec2;
use notecraft_model::{ObjectKind, PlacedObject};
use serde_json::{json, Value};

use super::*;
use crate::selection::ObjectRef;
use crate::session::TextCursor;
use crate::undo::tests::session_with_pages;

const PAGE: &str = "p1";

fn session(text: &str) -> Session {
    let mut session = session_with_pages();
    session.set_page_source(PAGE, text);
    session
}

fn run(session: &mut Session, id: &str, args: Value) -> Value {
    match Registry::builtin().run(session, id, args) {
        Ok(out) => out.value,
        Err(err) => panic!("{id} failed: {err}"),
    }
}

fn fails(session: &mut Session, id: &str, args: Value) -> bool {
    Registry::builtin().run(session, id, args).is_err()
}

fn stroke(s: &mut Session, points: Value) -> String {
    run(s, "ink.add_stroke", json!({ "points": points }))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn shape(s: &mut Session, x: f32, y: f32) -> String {
    run(
        s,
        "shape.insert",
        json!({ "kind": "rectangle", "x": x, "y": y, "w": 40, "h": 30 }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn text(s: &Session) -> String {
    s.page_text(PAGE).unwrap_or_default().to_owned()
}

fn stroke_ids(s: &Session) -> Vec<String> {
    s.current_ink()
        .map(|l| l.strokes().iter().map(|x| x.id.clone()).collect())
        .unwrap_or_default()
}

fn shape_ids(s: &Session) -> Vec<String> {
    s.current_shapes()
        .map(|l| l.shapes().iter().map(|x| x.id.clone()).collect())
        .unwrap_or_default()
}

fn first_point(s: &Session, id: &str) -> (f32, f32) {
    let p = s.current_ink().unwrap().get(id).unwrap().points[0];
    (p.x, p.y)
}

/// Everything an action may change, to compare before and after an undo.
fn snapshot(
    s: &Session,
) -> (
    Vec<notecraft_core::Stroke>,
    Vec<notecraft_core::Shape>,
    String,
    Vec<PlacedObject>,
    Vec<notecraft_model::Container>,
) {
    (
        s.current_ink()
            .map(|l| l.strokes().to_vec())
            .unwrap_or_default(),
        s.current_shapes()
            .map(|l| l.shapes().to_vec())
            .unwrap_or_default(),
        text(s),
        s.page_objects(PAGE).to_vec(),
        s.page_containers(PAGE),
    )
}

fn undo_label(s: &mut Session) -> Option<String> {
    s.undo()
}

const TEXT: &str = "intro\n\n<!-- notecraft:container id=c1 -->\nHello ![p](attachments/a.png)\n\n[Doc](attachments/d.pdf)\n\n<!-- notecraft:container id=c2 -->\nKeep me\n";

fn picture_box(x: f32, y: f32) -> Value {
    json!({ "kind": "picture", "src": "attachments/a.png", "nth": 0, "x": x, "y": y, "w": 100, "h": 60 })
}

fn file_box(x: f32, y: f32) -> Value {
    json!({ "kind": "file", "src": "attachments/d.pdf", "nth": 0, "x": x, "y": y, "w": 80, "h": 30 })
}

fn container_box(id: &str, x: f32, y: f32) -> Value {
    json!({ "kind": "container", "id": id, "x": x, "y": y, "w": 200, "h": 80 })
}

#[test]
fn a_loop_picks_strokes_by_sixty_percent_and_shapes_and_boxes_across_kinds() {
    let mut s = session(TEXT);
    // Ten points along y = 50: x = 0, 10, ... 90 (all inside) or half outside.
    let inside: Vec<Value> = (0..10).map(|i| json!([i * 10, 50])).collect();
    let mostly: Vec<Value> = (0..10)
        .map(|i| json!([if i < 6 { i * 10 } else { 300 + i }, 60]))
        .collect();
    let half: Vec<Value> = (0..10)
        .map(|i| json!([if i < 5 { i * 10 } else { 300 + i }, 70]))
        .collect();
    let s1 = stroke(&mut s, json!(inside));
    let s2 = stroke(&mut s, json!(mostly));
    let s3 = stroke(&mut s, json!(half));
    let sh1 = shape(&mut s, 20.0, 20.0);
    let sh2 = shape(&mut s, 500.0, 500.0);
    let out = run(
        &mut s,
        "select.region",
        json!({
            "polygon": [[0, 0], [100, 0], [100, 100], [0, 100]],
            "boxes": [
                picture_box(10.0, 10.0),
                file_box(400.0, 10.0),
                container_box("c1", 30.0, 10.0),
                container_box("c2", 0.0, 300.0),
            ],
        }),
    );
    assert_eq!(out["strokes"], 2, "{out}");
    assert_eq!(out["shapes"], 1);
    assert_eq!(out["pictures"], 1);
    assert_eq!(out["files"], 0);
    // The container box is 70 percent inside the loop (x from 30 to 100 of 30 to 230: 35 percent).
    assert_eq!(out["containers"], 0, "{out}");
    let picked = s.selected_objects();
    assert!(picked.contains(&ObjectRef::Stroke(s1)));
    assert!(picked.contains(&ObjectRef::Stroke(s2)));
    assert!(!picked.contains(&ObjectRef::Stroke(s3)));
    assert!(picked.contains(&ObjectRef::Shape(sh1)));
    assert!(!picked.contains(&ObjectRef::Shape(sh2)));
    // A bigger loop takes the containers and the file too, and a rectangle works the same.
    let out = run(
        &mut s,
        "select.region",
        json!({
            "rect": [0, 0, 700, 700],
            "boxes": [
                picture_box(10.0, 10.0),
                file_box(400.0, 10.0),
                container_box("c1", 30.0, 10.0),
                container_box("c2", 0.0, 300.0),
            ],
        }),
    );
    assert_eq!(
        (
            out["pictures"].as_u64(),
            out["files"].as_u64(),
            out["containers"].as_u64()
        ),
        (Some(1), Some(1), Some(2)),
        "{out}"
    );
    assert_eq!(out["strokes"], 3);
    assert_eq!(out["shapes"], 2);
    // Adding keeps what was picked; replacing with nothing clears.
    run(&mut s, "select.region", json!({ "rect": [0, 0, 5, 5] }));
    assert!(s.selected_objects().is_empty());
    run(
        &mut s,
        "select.region",
        json!({ "rect": [0, 0, 100, 100], "add": true }),
    );
    run(
        &mut s,
        "select.region",
        json!({ "rect": [450, 450, 700, 700], "add": true }),
    );
    assert_eq!(s.selected_objects().len(), 4);
    // Selection is not an undo step.
    assert_eq!(undo_label(&mut s).as_deref(), Some("Draw shape"));
}

#[test]
fn bad_regions_pick_nothing_and_bad_arguments_are_refused() {
    let mut s = session("x\n");
    stroke(&mut s, json!([[10, 10], [20, 20]]));
    let out = run(
        &mut s,
        "select.region",
        json!({ "polygon": [[0, 0], [100, 100]] }),
    );
    assert_eq!(out["count"], 0);
    // No region at all picks nothing.
    run(&mut s, "select.region", json!({}));
    assert!(s.selected_objects().is_empty());
    assert!(fails(&mut s, "select.region", json!({ "rect": [1, 2, 3] })));
    assert!(fails(&mut s, "select.region", json!({ "polygon": 4 })));
    assert!(fails(
        &mut s,
        "select.region",
        json!({ "rect": [0, 0, 5, 5], "boxes": 4 })
    ));
    // A box entry that does not parse is skipped, not fatal.
    let out = run(
        &mut s,
        "select.region",
        json!({ "rect": [0, 0, 100, 100], "boxes": [{ "kind": "nope" }, 4, { "kind": "picture" }] }),
    );
    assert_eq!(out["strokes"], 1);
    // Not-a-number points are dropped.
    let out = run(
        &mut s,
        "select.region",
        json!({ "polygon": [[0, 0], [null, 1], [100, 0], [100, 100], [0, 100]] }),
    );
    assert_eq!(out["strokes"], 1);
}

#[test]
fn select_set_names_objects_and_skips_missing_ones() {
    let mut s = session("x\n");
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    let out = run(
        &mut s,
        "select.set",
        json!({ "items": [
            { "kind": "stroke", "id": a },
            { "kind": "stroke", "id": "nope" },
            { "kind": "shape", "id": "sh9" },
            { "kind": "bogus" },
        ] }),
    );
    assert_eq!(out["count"], 1);
    run(&mut s, "select.clear", json!({}));
    assert!(s.selected_objects().is_empty());
}

#[test]
fn moving_a_selection_across_kinds_is_one_undo_step() {
    let mut s = session(TEXT);
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    let sh = shape(&mut s, 30.0, 40.0);
    // c1 has a place of its own; the picture flows and is measured.
    run(
        &mut s,
        "container.move",
        json!({ "id": "c1", "x": 50, "y": 60 }),
    );
    let before = snapshot(&s);
    let boxes = json!([picture_box(120.0, 130.0), container_box("c2", 5.0, 400.0)]);
    run(
        &mut s,
        "select.set",
        json!({ "items": [
            { "kind": "stroke", "id": a },
            { "kind": "shape", "id": sh },
            { "kind": "picture", "src": "attachments/a.png" },
            { "kind": "container", "id": "c1" },
            { "kind": "container", "id": "c2" },
        ] }),
    );
    let out = run(
        &mut s,
        "select.move",
        json!({ "dx": 15.5, "dy": 20, "boxes": boxes }),
    );
    assert_eq!(out["moved"], 5);
    assert_eq!(first_point(&s, &a), (25.5, 30.0));
    let moved = &s.current_shapes().unwrap().shapes()[0];
    assert_eq!((moved.x, moved.y), (45.5, 60.0));
    assert_eq!(s.page_objects(PAGE).len(), 1);
    assert_eq!(s.page_objects(PAGE)[0].pos, Vec2::new(135.5, 150.0));
    assert_eq!(s.container(PAGE, "c1").pos, Some(Vec2::new(65.5, 80.0)));
    // c2 flowed; it got a place from its measured box.
    assert_eq!(s.container(PAGE, "c2").pos, Some(Vec2::new(20.5, 420.0)));
    // The selection stays, so the next drag moves the same objects.
    assert_eq!(s.selected_objects().len(), 5);
    // One undo reverses everything.
    assert_eq!(undo_label(&mut s).as_deref(), Some("Move selection"));
    assert_eq!(snapshot(&s), before);
    assert!(s.redo().is_some());
    assert_eq!(first_point(&s, &a), (25.5, 30.0));
    assert_eq!(s.page_objects(PAGE).len(), 1);
}

#[test]
fn a_selection_cannot_be_moved_off_the_page() {
    let mut s = session("x\n");
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": a }] }),
    );
    // The stroke's box starts at about (9.5, 9.5), so the drag is held there.
    let out = run(&mut s, "select.move", json!({ "dx": -500, "dy": -2 }));
    assert!(out["dx"].as_f64().unwrap() > -10.0 && out["dx"].as_f64().unwrap() < -9.0);
    let (x, y) = first_point(&s, &a);
    assert!(x > 0.0 && x < 1.0, "{x}");
    assert_eq!(y, 8.0);
    assert!(fails(&mut s, "select.move", json!({ "dx": "a", "dy": 1 })));
    run(&mut s, "select.clear", json!({}));
    assert!(fails(&mut s, "select.move", json!({ "dx": 1, "dy": 1 })));
}

#[test]
fn deleting_a_selection_removes_every_kind_and_one_undo_brings_it_back() {
    let mut s = session(TEXT);
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    let b = stroke(&mut s, json!([[30, 10], [40, 20]]));
    let sh = shape(&mut s, 30.0, 40.0);
    let keep = shape(&mut s, 300.0, 40.0);
    run(
        &mut s,
        "container.move",
        json!({ "id": "c2", "x": 50, "y": 60 }),
    );
    run(
        &mut s,
        "picture.move",
        json!({ "src": "attachments/a.png", "x": 70, "y": 80 }),
    );
    let before = snapshot(&s);
    run(
        &mut s,
        "select.set",
        json!({ "items": [
            { "kind": "stroke", "id": a },
            { "kind": "shape", "id": sh },
            { "kind": "picture", "src": "attachments/a.png" },
            { "kind": "file", "src": "attachments/d.pdf" },
            { "kind": "container", "id": "c2" },
        ] }),
    );
    let out = run(&mut s, "select.delete", json!({}));
    assert_eq!(out["deleted"], 5);
    assert_eq!(stroke_ids(&s), std::slice::from_ref(&b));
    assert_eq!(shape_ids(&s), std::slice::from_ref(&keep));
    let now = text(&s);
    assert!(!now.contains("a.png") && !now.contains("d.pdf") && !now.contains("Keep me"));
    assert!(now.contains("intro") && now.contains("Hello") && now.contains("container id=c1"));
    assert!(s.page_objects(PAGE).is_empty());
    assert!(s.page_containers(PAGE).is_empty());
    assert!(s.selected_objects().is_empty());
    assert_eq!(undo_label(&mut s).as_deref(), Some("Delete selection"));
    assert_eq!(snapshot(&s), before);
    assert!(s.redo().is_some());
    assert_eq!(stroke_ids(&s), [b]);
}

#[test]
fn the_delete_key_command_deletes_the_selection_before_text() {
    let mut s = session("some text\n");
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": a }] }),
    );
    run(&mut s, "edit.delete", json!({}));
    assert!(stroke_ids(&s).is_empty());
    assert_eq!(text(&s), "some text\n");
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(stroke_ids(&s).len(), 1);
}

#[test]
fn deleting_one_of_two_pictures_with_the_same_link_renumbers_the_other() {
    let mut s = session("![a](x.png)\n\n![b](x.png)\n");
    run(
        &mut s,
        "picture.move",
        json!({ "src": "x.png", "nth": 1, "x": 5, "y": 6 }),
    );
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "picture", "src": "x.png", "nth": 0 }] }),
    );
    run(&mut s, "select.delete", json!({}));
    assert!(text(&s).contains("![b](x.png)") && !text(&s).contains("![a]"));
    let placed = s.page_objects(PAGE);
    assert_eq!(placed.len(), 1);
    assert_eq!((placed[0].kind, placed[0].nth), (ObjectKind::Picture, 0));
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(s.page_objects(PAGE)[0].nth, 1);
}

#[test]
fn the_draw_tab_color_and_width_recolor_the_selection() {
    let mut s = session("x\n");
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    let b = stroke(&mut s, json!([[30, 10], [40, 20]]));
    let sh = shape(&mut s, 30.0, 40.0);
    run(
        &mut s,
        "select.set",
        json!({ "items": [
            { "kind": "stroke", "id": a },
            { "kind": "shape", "id": sh },
        ] }),
    );
    let before = snapshot(&s);
    run(&mut s, "draw.color", json!({ "color": "#E81123" }));
    let red = notecraft_core::InkColor::parse("#E81123").unwrap();
    assert_eq!(s.current_ink().unwrap().get(&a).unwrap().color, red);
    assert_ne!(s.current_ink().unwrap().get(&b).unwrap().color, red);
    assert_eq!(s.current_shapes().unwrap().get(&sh).unwrap().stroke, red);
    // The pen picks the color up too.
    assert_eq!(s.ink().pen().color, red);
    assert_eq!(undo_label(&mut s).as_deref(), Some("Recolor selection"));
    assert_eq!(snapshot(&s), before);
    run(&mut s, "edit.redo", Value::Null);

    run(&mut s, "draw.thickness", json!({ "width": 6 }));
    assert_eq!(s.current_ink().unwrap().get(&a).unwrap().width, 8.0);
    assert_eq!(s.current_shapes().unwrap().get(&sh).unwrap().width, 8.0);
    assert_ne!(s.current_ink().unwrap().get(&b).unwrap().width, 8.0);
    assert_eq!(
        undo_label(&mut s).as_deref(),
        Some("Change width of selection")
    );

    // Shape fill reaches the selected shapes only.
    run(&mut s, "shape.set_style", json!({ "fill": "#FFEE99" }));
    let fill = notecraft_core::InkColor::parse("#FFEE99").unwrap();
    assert_eq!(
        s.current_shapes().unwrap().get(&sh).unwrap().fill,
        Some(fill)
    );
    assert_eq!(s.ink().shape_style().fill, None, "new shapes are unchanged");
    assert_eq!(undo_label(&mut s).as_deref(), Some("Fill selection"));
    assert_eq!(s.current_shapes().unwrap().get(&sh).unwrap().fill, None);
}

#[test]
fn a_textured_pen_stroke_becomes_plain_when_recolored() {
    let mut s = session("x\n");
    run(&mut s, "draw.pen", json!({ "texture": "rainbow" }));
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    assert_eq!(
        s.current_ink().unwrap().get(&a).unwrap().texture,
        notecraft_core::InkTexture::Rainbow
    );
    run(&mut s, "draw.type", json!({}));
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": a }] }),
    );
    run(&mut s, "draw.color", json!({ "color": "#00FF00" }));
    assert_eq!(
        s.current_ink().unwrap().get(&a).unwrap().texture,
        notecraft_core::InkTexture::Plain
    );
}

fn order(s: &Session) -> Vec<String> {
    stroke_ids(s)
}

#[test]
fn arrange_moves_strokes_in_paint_order_and_each_is_one_undo_step() {
    let mut s = session("x\n");
    let ids: Vec<String> = (0..5)
        .map(|i| stroke(&mut s, json!([[10 * i, 10], [10 * i + 5, 20]])))
        .collect();
    let pick = |s: &mut Session, which: &[usize]| {
        let items: Vec<Value> = which
            .iter()
            .map(|i| json!({ "kind": "stroke", "id": ids[*i] }))
            .collect();
        run(s, "select.set", json!({ "items": items }));
    };
    let original = order(&s);
    pick(&mut s, &[1]);
    run(&mut s, "draw.bring_forward", json!({}));
    assert_eq!(
        order(&s),
        [
            ids[0].clone(),
            ids[2].clone(),
            ids[1].clone(),
            ids[3].clone(),
            ids[4].clone()
        ]
    );
    assert_eq!(undo_label(&mut s).as_deref(), Some("Bring forward"));
    assert_eq!(order(&s), original);

    pick(&mut s, &[1, 2]);
    run(&mut s, "draw.bring_to_front", json!({}));
    assert_eq!(
        order(&s),
        [
            ids[0].clone(),
            ids[3].clone(),
            ids[4].clone(),
            ids[1].clone(),
            ids[2].clone()
        ]
    );
    run(&mut s, "draw.send_backward", json!({}));
    assert_eq!(
        order(&s),
        [
            ids[0].clone(),
            ids[3].clone(),
            ids[1].clone(),
            ids[2].clone(),
            ids[4].clone()
        ]
    );
    run(&mut s, "draw.send_to_back", json!({}));
    assert_eq!(
        order(&s),
        [
            ids[1].clone(),
            ids[2].clone(),
            ids[0].clone(),
            ids[3].clone(),
            ids[4].clone()
        ]
    );
    // The selection stayed through all of it, and each step undoes on its own.
    assert_eq!(s.selected_objects().len(), 2);
    assert_eq!(undo_label(&mut s).as_deref(), Some("Send to back"));
    assert_eq!(
        order(&s),
        [
            ids[0].clone(),
            ids[3].clone(),
            ids[1].clone(),
            ids[2].clone(),
            ids[4].clone()
        ]
    );
    assert_eq!(undo_label(&mut s).as_deref(), Some("Send backward"));
    assert_eq!(undo_label(&mut s).as_deref(), Some("Bring to front"));
    assert_eq!(order(&s), original);
    s.redo();
    assert_eq!(
        order(&s),
        [
            ids[0].clone(),
            ids[3].clone(),
            ids[4].clone(),
            ids[1].clone(),
            ids[2].clone()
        ]
    );

    // At the end of the order nothing changes and no step is added.
    pick(&mut s, &[1, 2]);
    run(&mut s, "draw.bring_to_front", json!({}));
    assert_eq!(
        order(&s),
        [
            ids[0].clone(),
            ids[3].clone(),
            ids[4].clone(),
            ids[1].clone(),
            ids[2].clone()
        ]
    );
    assert_eq!(undo_label(&mut s).as_deref(), Some("Bring to front"));
}

#[test]
fn arrange_reorders_shapes_and_the_selected_shape_counts() {
    let mut s = session("x\n");
    let a = shape(&mut s, 10.0, 10.0);
    let b = shape(&mut s, 60.0, 10.0);
    let c = shape(&mut s, 110.0, 10.0);
    // One shape selected with its handles is what Arrange acts on.
    run(&mut s, "shape.select", json!({ "id": a }));
    run(&mut s, "draw.bring_to_front", json!({}));
    assert_eq!(shape_ids(&s), [b.clone(), c.clone(), a.clone()]);
    run(&mut s, "draw.send_backward", json!({}));
    assert_eq!(shape_ids(&s), [b.clone(), a.clone(), c.clone()]);
    run(&mut s, "edit.undo", Value::Null);
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(shape_ids(&s), [a.clone(), b.clone(), c.clone()]);
    // Nothing selected is refused.
    run(&mut s, "shape.select", json!({}));
    assert!(fails(&mut s, "draw.bring_forward", json!({})));
}

#[test]
fn insert_space_pushes_everything_below_the_line_as_one_step() {
    let mut s = session(TEXT);
    let above = stroke(&mut s, json!([[10, 10], [30, 20]]));
    let below = stroke(&mut s, json!([[10, 200], [30, 230]]));
    let sh = shape(&mut s, 50.0, 300.0);
    let top_shape = shape(&mut s, 50.0, 20.0);
    run(
        &mut s,
        "container.move",
        json!({ "id": "c1", "x": 400, "y": 150 }),
    );
    let before = snapshot(&s);
    let boxes = json!([
        picture_box(200.0, 250.0),
        container_box("c1", 400.0, 150.0),
        container_box("c2", 5.0, 40.0),
    ]);
    let out = run(
        &mut s,
        "space.insert",
        json!({ "at": 100, "amount": 50, "boxes": boxes }),
    );
    assert_eq!(out["amount"], 50.0);
    assert_eq!(out["moved"], 4, "{out}");
    assert_eq!(first_point(&s, &above), (10.0, 10.0));
    assert_eq!(first_point(&s, &below), (10.0, 250.0));
    let g = s.current_shapes().unwrap();
    assert_eq!(g.get(&sh).unwrap().y, 350.0);
    assert_eq!(g.get(&top_shape).unwrap().y, 20.0);
    assert_eq!(s.page_objects(PAGE)[0].pos, Vec2::new(200.0, 300.0));
    assert_eq!(s.container(PAGE, "c1").pos, Some(Vec2::new(400.0, 200.0)));
    // c2 is above the line and stays in the flow.
    assert_eq!(s.container(PAGE, "c2").pos, None);
    assert_eq!(undo_label(&mut s).as_deref(), Some("Insert space"));
    assert_eq!(snapshot(&s), before);
    assert!(s.redo().is_some());
    assert_eq!(first_point(&s, &below), (10.0, 250.0));
}

#[test]
fn insert_space_pulls_content_up_only_through_the_empty_gap() {
    let mut s = session("x\n");
    let near = stroke(&mut s, json!([[10, 300], [30, 320]]));
    let far = stroke(&mut s, json!([[10, 600], [30, 620]]));
    let before = snapshot(&s);
    // The line is at 100; the nearest stroke starts about 200 below it.
    let out = run(&mut s, "space.insert", json!({ "at": 100, "amount": -900 }));
    let amount = out["amount"].as_f64().unwrap();
    assert!((-201.0..=-199.0).contains(&amount), "{amount}");
    let (_, y) = first_point(&s, &near);
    assert!((99.0..=101.0).contains(&y), "{y}");
    let (_, y2) = first_point(&s, &far);
    assert!((399.0..=401.0).contains(&y2), "{y2}");
    assert_eq!(undo_label(&mut s).as_deref(), Some("Remove space"));
    assert_eq!(snapshot(&s), before);
    // Nothing below the line: no step.
    let out = run(&mut s, "space.insert", json!({ "at": 5000, "amount": 40 }));
    assert_eq!(out["moved"], 0);
    assert_eq!(undo_label(&mut s).as_deref(), Some("Ink stroke"));
}

#[test]
fn insert_space_to_the_right_uses_the_x_axis() {
    let mut s = session("x\n");
    let left = stroke(&mut s, json!([[10, 10], [30, 20]]));
    let right = stroke(&mut s, json!([[300, 10], [330, 20]]));
    let out = run(
        &mut s,
        "space.insert",
        json!({ "at": 100, "amount": 25, "axis": "x" }),
    );
    assert_eq!(out["moved"], 1);
    assert_eq!(first_point(&s, &left), (10.0, 10.0));
    assert_eq!(first_point(&s, &right), (325.0, 10.0));
    assert!(fails(
        &mut s,
        "space.insert",
        json!({ "at": 1, "amount": 1, "axis": "z" })
    ));
    assert!(fails(&mut s, "space.insert", json!({ "amount": 1 })));
}

#[test]
fn the_selection_is_hidden_by_other_tools_and_ends_on_text_editing() {
    let mut s = session("some text\n");
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": a }] }),
    );
    run(&mut s, "draw.lasso", json!({}));
    assert_eq!(s.ink().tool().id(), "lasso");
    assert_eq!(s.selected_objects().len(), 1, "lasso keeps the selection");
    run(&mut s, "draw.pen", json!({}));
    assert!(s.selected_objects().is_empty());
    run(&mut s, "draw.type", json!({}));
    assert_eq!(s.selected_objects().len(), 1, "it was only hidden");
    // A stroke that no longer exists drops out.
    run(
        &mut s,
        "ink.erase",
        json!({ "points": [[15, 15]], "radius": 8, "mode": "stroke" }),
    );
    assert!(s.selected_objects().is_empty());
    run(&mut s, "edit.undo", Value::Null);
    assert_eq!(s.selected_objects().len(), 1);
    // Putting the caret in text ends the selection.
    s.set_text_cursor(PAGE, TextCursor::caret(2));
    assert!(s.selected_objects().is_empty());
    run(&mut s, "insert.space", json!({}));
    assert_eq!(s.ink().tool().id(), "insert_space");
}

#[test]
fn selecting_a_shape_with_handles_replaces_the_object_selection() {
    let mut s = session("x\n");
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    let sh = shape(&mut s, 50.0, 50.0);
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": a }] }),
    );
    run(&mut s, "shape.select", json!({ "id": sh }));
    assert!(s.selected_objects().is_empty());
    assert_eq!(s.selected_shape_id(), Some(sh.as_str()));
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": a }] }),
    );
    assert_eq!(s.selected_shape_id(), None);
}

#[test]
fn the_snap_settings_toggle_and_default_as_documented() {
    let mut s = session("x\n");
    assert!(!s.view().snap_to_grid);
    assert!(s.view().alignment_guides);
    assert_eq!(run(&mut s, "view.snap_to_grid", json!({}))["enabled"], true);
    assert!(s.view().snap_to_grid);
    run(&mut s, "view.snap_to_grid", json!({ "enabled": false }));
    assert!(!s.view().snap_to_grid);
    run(&mut s, "view.alignment_guides", json!({}));
    assert!(!s.view().alignment_guides);
    // Settings are not undo steps.
    assert!(!s.can_undo());
}

#[test]
fn a_read_only_page_refuses_changes() {
    let mut s = session("x\n");
    let a = stroke(&mut s, json!([[10, 10], [20, 20]]));
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": a }] }),
    );
    s.set_page_notice(PAGE, "cut short", true);
    assert!(fails(&mut s, "select.delete", json!({})));
    assert!(fails(&mut s, "select.move", json!({ "dx": 1, "dy": 1 })));
    assert_eq!(stroke_ids(&s).len(), 1);
}
