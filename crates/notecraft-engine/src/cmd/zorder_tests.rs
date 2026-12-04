#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Tests for the paint order across kinds (docs/markdown.md section 3.4, the `z` list): the
//! Arrange commands reorder strokes, shapes, pictures, files, and containers together, each in
//! one undo step, and a page with no `z` keeps the order it always had.

use serde_json::{json, Value};

use super::*;
use crate::selection::ObjectRef;
use crate::undo::tests::session_with_pages;

const PAGE: &str = "p1";

const TEXT: &str = "intro\n\n<!-- notecraft:container id=c1 -->\nHello ![p](attachments/a.png)\n\n[Doc](attachments/d.pdf)\n\n<!-- notecraft:container id=c2 -->\nKeep me\n";

fn run(session: &mut Session, id: &str, args: Value) -> Value {
    match Registry::builtin().run(session, id, args) {
        Ok(out) => out.value,
        Err(err) => panic!("{id} failed: {err}"),
    }
}

fn stroke(s: &mut Session, x: i32) -> String {
    run(
        s,
        "ink.add_stroke",
        json!({ "points": [[x, 10], [x + 5, 20]] }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn shape(s: &mut Session, x: f32) -> String {
    run(
        s,
        "shape.insert",
        json!({ "kind": "rectangle", "x": x, "y": 20, "w": 40, "h": 30 }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

struct Names {
    sh1: String,
    sh2: String,
    s1: String,
    s2: String,
}

/// A page with two placed containers, a placed picture, two shapes, and two strokes.
fn page() -> (Session, Names) {
    let mut s = session_with_pages();
    s.set_page_source(PAGE, TEXT);
    run(
        &mut s,
        "container.move",
        json!({ "id": "c1", "x": 50, "y": 60 }),
    );
    run(
        &mut s,
        "container.move",
        json!({ "id": "c2", "x": 300, "y": 60 }),
    );
    // The picture flows until it is moved; selecting it and moving it with its box gives it
    // a place of its own.
    run(
        &mut s,
        "select.set",
        json!({ "items": [{ "kind": "picture", "src": "attachments/a.png" }] }),
    );
    run(
        &mut s,
        "select.move",
        json!({ "dx": 1, "dy": 1, "boxes": [{ "kind": "picture", "src": "attachments/a.png", "nth": 0, "x": 100, "y": 100, "w": 80, "h": 50 }] }),
    );
    let sh1 = shape(&mut s, 10.0);
    let sh2 = shape(&mut s, 90.0);
    let s1 = stroke(&mut s, 10);
    let s2 = stroke(&mut s, 60);
    run(&mut s, "select.clear", json!({}));
    (s, Names { sh1, sh2, s1, s2 })
}

fn pick(s: &mut Session, items: &[ObjectRef]) {
    let list: Vec<Value> = items
        .iter()
        .map(|o| match o {
            ObjectRef::Stroke(id) => json!({ "kind": "stroke", "id": id }),
            ObjectRef::Shape(id) => json!({ "kind": "shape", "id": id }),
            ObjectRef::Container(id) => json!({ "kind": "container", "id": id }),
            ObjectRef::Picture { src, nth } => json!({ "kind": "picture", "src": src, "nth": nth }),
            ObjectRef::File { src, nth } => json!({ "kind": "file", "src": src, "nth": nth }),
        })
        .collect();
    run(s, "select.set", json!({ "items": list }));
}

fn picture() -> ObjectRef {
    ObjectRef::Picture {
        src: "attachments/a.png".to_owned(),
        nth: 0,
    }
}

fn container(id: &str) -> ObjectRef {
    ObjectRef::Container(id.to_owned())
}

fn default_order(n: &Names) -> Vec<ObjectRef> {
    vec![
        container("c1"),
        container("c2"),
        picture(),
        ObjectRef::Shape(n.sh1.clone()),
        ObjectRef::Shape(n.sh2.clone()),
        ObjectRef::Stroke(n.s1.clone()),
        ObjectRef::Stroke(n.s2.clone()),
    ]
}

#[test]
fn a_page_with_no_z_paints_text_and_pictures_then_shapes_then_ink() {
    let (s, n) = page();
    assert!(s.page_z(PAGE).is_empty());
    assert_eq!(s.paint_order(), default_order(&n));
}

#[test]
fn send_to_back_puts_ink_under_a_container_and_one_undo_restores_everything() {
    let (mut s, n) = page();
    pick(&mut s, &[ObjectRef::Stroke(n.s2.clone())]);
    let out = run(&mut s, "draw.send_to_back", json!({}));
    assert_eq!(out["moved"], 1);
    let order = s.paint_order();
    assert_eq!(order[0], ObjectRef::Stroke(n.s2.clone()));
    assert_eq!(order[1], container("c1"));
    assert_eq!(order.len(), 7);
    assert!(!s.page_z(PAGE).is_empty());
    // The ink list follows, so painting by list order stays right.
    let ids: Vec<String> = s
        .current_ink()
        .unwrap()
        .strokes()
        .iter()
        .map(|x| x.id.clone())
        .collect();
    assert_eq!(ids, [n.s2.clone(), n.s1.clone()]);
    // One undo step puts the order, the list, and z back.
    assert_eq!(s.undo().as_deref(), Some("Send to back"));
    assert_eq!(s.paint_order(), default_order(&n));
    assert!(s.page_z(PAGE).is_empty());
    assert!(s.redo().is_some());
    assert_eq!(s.paint_order()[0], ObjectRef::Stroke(n.s2.clone()));
}

#[test]
fn bring_to_front_puts_a_picture_and_a_container_over_the_ink() {
    let (mut s, n) = page();
    pick(&mut s, &[picture(), container("c1")]);
    run(&mut s, "draw.bring_to_front", json!({}));
    let order = s.paint_order();
    let tail: Vec<ObjectRef> = order[order.len() - 2..].to_vec();
    // The selected objects keep their order among themselves.
    assert_eq!(tail, [container("c1"), picture()]);
    assert_eq!(order[order.len() - 3], ObjectRef::Stroke(n.s2.clone()));
    assert_eq!(s.undo().as_deref(), Some("Bring to front"));
    assert_eq!(s.paint_order(), default_order(&n));
}

#[test]
fn bring_forward_and_send_backward_pass_one_neighbor_of_any_kind() {
    let (mut s, n) = page();
    // The top shape is under the first stroke; one step forward passes it.
    pick(&mut s, &[ObjectRef::Shape(n.sh2.clone())]);
    run(&mut s, "draw.bring_forward", json!({}));
    let mut want = default_order(&n);
    want.swap(4, 5);
    assert_eq!(s.paint_order(), want);
    // Backward puts it back, and then the page has no z again.
    run(&mut s, "draw.send_backward", json!({}));
    assert_eq!(s.paint_order(), default_order(&n));
    assert!(s.page_z(PAGE).is_empty());
    // The first stroke goes backward past a shape.
    pick(&mut s, &[ObjectRef::Stroke(n.s1.clone())]);
    run(&mut s, "draw.send_backward", json!({}));
    assert_eq!(s.paint_order()[4], ObjectRef::Stroke(n.s1.clone()));
    assert_eq!(s.paint_order()[5], ObjectRef::Shape(n.sh2.clone()));
}

#[test]
fn ink_only_arranges_leave_no_z_and_a_shape_to_front_goes_over_the_ink() {
    let (mut s, n) = page();
    pick(&mut s, &[ObjectRef::Stroke(n.s1.clone())]);
    run(&mut s, "draw.bring_to_front", json!({}));
    assert!(s.page_z(PAGE).is_empty());
    let mut want = default_order(&n);
    want.swap(5, 6);
    assert_eq!(s.paint_order(), want);
    pick(&mut s, &[ObjectRef::Shape(n.sh1.clone())]);
    run(&mut s, "draw.bring_to_front", json!({}));
    // To front goes over the ink too, which is not the default order, so z is written.
    let order = s.paint_order();
    assert_eq!(order.last(), Some(&ObjectRef::Shape(n.sh1.clone())));
    assert!(!s.page_z(PAGE).is_empty());
}

#[test]
fn objects_that_flow_in_the_text_are_not_in_the_order() {
    let mut s = session_with_pages();
    s.set_page_source(PAGE, TEXT);
    let a = stroke(&mut s, 10);
    // c1 and c2 flow, and so does the picture: only the stroke is in the order.
    assert_eq!(s.paint_order(), [ObjectRef::Stroke(a.clone())]);
    pick(&mut s, &[container("c1")]);
    let out = run(&mut s, "draw.bring_to_front", json!({}));
    assert_eq!(out["moved"], 0);
    assert!(s.page_z(PAGE).is_empty());
}

#[test]
fn a_stroke_drawn_after_arranging_lands_on_top() {
    let (mut s, n) = page();
    pick(&mut s, &[ObjectRef::Stroke(n.s2.clone())]);
    run(&mut s, "draw.send_to_back", json!({}));
    let fresh = stroke(&mut s, 200);
    let order = s.paint_order();
    assert_eq!(order.last(), Some(&ObjectRef::Stroke(fresh)));
    assert_eq!(order[0], ObjectRef::Stroke(n.s2.clone()));
}

#[test]
fn deleting_a_listed_object_keeps_the_rest_in_order() {
    let (mut s, n) = page();
    pick(&mut s, &[container("c2")]);
    run(&mut s, "draw.bring_to_front", json!({}));
    pick(&mut s, &[ObjectRef::Shape(n.sh1.clone())]);
    run(&mut s, "select.delete", json!({}));
    let order = s.paint_order();
    assert_eq!(order.last(), Some(&container("c2")));
    assert!(!order.contains(&ObjectRef::Shape(n.sh1.clone())));
    assert_eq!(order.len(), 6);
}
