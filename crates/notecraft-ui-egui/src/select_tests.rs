//! Selection tool tests with the egui_kittest harness (PR 3.3): Lasso Select, the rubber band of
//! Select Objects or Type, moving and deleting a selection, the Arrange menu, snapping with
//! Alt, the View toggles, and Insert Space. The harness sends synthetic pointer events to the
//! real window; nothing touches a live window.

use egui_kittest::kittest::Queryable;
use notecraft_engine::selection::ObjectRef;
use serde_json::{json, Value};

use crate::app_shell::AppShell;

type Harness = egui_kittest::Harness<'static, AppShell>;

fn harness() -> Harness {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(2000.0, 1000.0))
        .build_ui_state(
            |ui, shell: &mut AppShell| {
                shell.logic(ui.ctx());
                shell.ui(ui);
            },
            AppShell::new(),
        );
    harness.run();
    harness.get_by_label("Draw").click();
    harness.run();
    // Exact distances unless a test asks for snapping.
    run_command(
        &mut harness,
        "view.alignment_guides",
        json!({ "enabled": false }),
    );
    harness
}

fn session(harness: &Harness) -> &notecraft_engine::Session {
    harness.state().session()
}

fn run_command(harness: &mut Harness, id: &str, args: Value) {
    assert!(harness.state_mut().dispatch(id, args), "{id} failed");
    harness.run();
}

fn at(harness: &Harness, x: f32, y: f32) -> egui::Pos2 {
    harness.get_by_label("Canvas").rect().min + egui::vec2(x, y)
}

/// Press at the first point, move through the rest, release at the last.
fn drag_path(harness: &mut Harness, path: &[(f32, f32)]) {
    let points: Vec<egui::Pos2> = path.iter().map(|(x, y)| at(harness, *x, *y)).collect();
    let (first, last) = (points[0], points[points.len() - 1]);
    harness.hover_at(first);
    harness.step();
    harness.drag_at(first);
    harness.step();
    for p in &points[1..] {
        harness.hover_at(*p);
        harness.step();
    }
    harness.drop_at(last);
    harness.step();
    harness.step();
}

/// A straight drag in `steps` moves.
fn drag(harness: &mut Harness, from: (f32, f32), to: (f32, f32), steps: usize) {
    let path: Vec<(f32, f32)> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
        })
        .collect();
    drag_path(harness, &path);
}

fn stroke(harness: &mut Harness, points: Value) -> String {
    run_command(harness, "ink.add_stroke", json!({ "points": points }));
    session(harness)
        .current_ink()
        .and_then(|l| l.strokes().last())
        .map(|s| s.id.clone())
        .expect("the stroke")
}

fn rect_shape(harness: &mut Harness, x: f32, y: f32) -> String {
    run_command(
        harness,
        "shape.insert",
        json!({ "kind": "rectangle", "x": x, "y": y, "w": 100, "h": 60 }),
    );
    session(harness)
        .current_shapes()
        .and_then(|l| l.shapes().last())
        .map(|s| s.id.clone())
        .expect("the shape")
}

fn picked(harness: &Harness) -> Vec<ObjectRef> {
    session(harness).selected_objects()
}

fn first_point(harness: &Harness, id: &str) -> (f32, f32) {
    let p = session(harness)
        .current_ink()
        .and_then(|l| l.get(id))
        .expect("stroke")
        .points[0];
    (p.x, p.y)
}

fn undo_label(harness: &Harness) -> Option<String> {
    let page = session(harness).selection().page.clone();
    session(harness)
        .history()
        .undo_label(page.as_deref())
        .map(str::to_owned)
}

fn with_modifiers(harness: &Harness, modifiers: egui::Modifiers) {
    harness.event(egui::Event::ModifiersChanged(modifiers));
}

#[test]
fn the_lasso_picks_the_strokes_drawn_around_and_leaves_the_rest() {
    let mut h = harness();
    let inside = stroke(&mut h, json!([[950, 400], [990, 410], [1020, 430]]));
    let outside = stroke(&mut h, json!([[1250, 700], [1290, 720]]));
    h.get_by_label("Lasso Select").click();
    h.run();
    assert_eq!(session(&h).ink().tool().id(), "lasso");
    drag_path(
        &mut h,
        &[
            (900.0, 350.0),
            (1080.0, 350.0),
            (1080.0, 480.0),
            (900.0, 480.0),
            (900.0, 352.0),
        ],
    );
    assert_eq!(picked(&h), [ObjectRef::Stroke(inside.clone())]);
    assert_ne!(picked(&h), [ObjectRef::Stroke(outside)]);
    // The lasso stays the tool, and Select goes back to typing.
    assert_eq!(session(&h).ink().tool().id(), "lasso");
    // Escape ends the selection, and then the lasso.
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(picked(&h).is_empty());
    assert_eq!(session(&h).ink().tool().id(), "lasso");
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(session(&h).ink().tool().id(), "type");
}

#[test]
fn a_rectangle_dragged_on_empty_canvas_selects_across_kinds_and_a_click_ends_it() {
    let mut h = harness();
    let line = stroke(&mut h, json!([[950, 400], [990, 410], [1020, 430]]));
    let shape = rect_shape(&mut h, 900.0, 500.0);
    let far = rect_shape(&mut h, 1200.0, 700.0);
    drag(&mut h, (880.0, 340.0), (1080.0, 600.0), 6);
    let items = picked(&h);
    assert!(items.contains(&ObjectRef::Stroke(line)), "{items:?}");
    assert!(items.contains(&ObjectRef::Shape(shape)), "{items:?}");
    assert!(!items.contains(&ObjectRef::Shape(far)), "{items:?}");
    // A click on empty canvas ends the selection.
    h.hover_at(at(&h, 1300.0, 300.0));
    h.step();
    h.drag_at(at(&h, 1300.0, 300.0));
    h.step();
    h.drop_at(at(&h, 1300.0, 300.0));
    h.run();
    assert!(picked(&h).is_empty());
}

#[test]
fn a_click_on_ink_selects_that_stroke() {
    let mut h = harness();
    let line = stroke(&mut h, json!([[950, 400], [1050, 400]]));
    h.hover_at(at(&h, 1000.0, 401.0));
    h.step();
    h.drag_at(at(&h, 1000.0, 401.0));
    h.step();
    h.drop_at(at(&h, 1000.0, 401.0));
    h.run();
    assert_eq!(picked(&h), [ObjectRef::Stroke(line)]);
}

#[test]
fn dragging_the_selection_moves_every_object_in_one_undo_step() {
    let mut h = harness();
    let line = stroke(&mut h, json!([[950, 400], [990, 410], [1020, 430]]));
    let shape = rect_shape(&mut h, 900.0, 500.0);
    run_command(
        &mut h,
        "select.set",
        json!({ "items": [
            { "kind": "stroke", "id": line },
            { "kind": "shape", "id": shape },
        ] }),
    );
    // Press on the outline of the selected shape: the whole selection moves, not the shape.
    drag(&mut h, (900.0, 530.0), (940.0, 555.0), 8);
    let (x, y) = first_point(&h, &line);
    assert!(
        (x - 990.0).abs() < 1.0 && (y - 425.0).abs() < 1.0,
        "{x} {y}"
    );
    let moved = session(&h)
        .current_shapes()
        .unwrap()
        .get(&shape)
        .unwrap()
        .clone();
    assert!(
        (moved.x - 940.0).abs() < 1.0 && (moved.y - 525.0).abs() < 1.0,
        "{moved:?}"
    );
    assert_eq!(picked(&h).len(), 2, "the selection stays");
    assert_eq!(undo_label(&h).as_deref(), Some("Move selection"));
    run_command(&mut h, "edit.undo", Value::Null);
    assert_eq!(first_point(&h, &line), (950.0, 400.0));
    let back = session(&h)
        .current_shapes()
        .unwrap()
        .get(&shape)
        .unwrap()
        .clone();
    assert_eq!((back.x, back.y), (900.0, 500.0));
    run_command(&mut h, "edit.redo", Value::Null);
    assert!((first_point(&h, &line).0 - 990.0).abs() < 1.0);
}

#[test]
fn delete_removes_the_selection_and_undo_brings_it_back() {
    let mut h = harness();
    let line = stroke(&mut h, json!([[950, 400], [990, 410]]));
    let shape = rect_shape(&mut h, 900.0, 500.0);
    run_command(
        &mut h,
        "select.set",
        json!({ "items": [
            { "kind": "stroke", "id": line },
            { "kind": "shape", "id": shape },
        ] }),
    );
    h.key_press(egui::Key::Delete);
    h.run();
    assert!(session(&h).current_ink().is_none_or(|l| l.is_empty()));
    assert!(session(&h).current_shapes().is_none_or(|l| l.is_empty()));
    assert!(picked(&h).is_empty());
    run_command(&mut h, "edit.undo", Value::Null);
    assert_eq!(session(&h).current_ink().map(|l| l.len()), Some(1));
    assert_eq!(session(&h).current_shapes().map(|l| l.len()), Some(1));
}

#[test]
fn the_arrange_menu_reorders_the_selection() {
    let mut h = harness();
    let a = stroke(&mut h, json!([[950, 400], [990, 410]]));
    let b = stroke(&mut h, json!([[950, 450], [990, 460]]));
    let c = stroke(&mut h, json!([[950, 500], [990, 510]]));
    run_command(
        &mut h,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": a }] }),
    );
    let order = |h: &Harness| -> Vec<String> {
        session(h)
            .current_ink()
            .map(|l| l.strokes().iter().map(|s| s.id.clone()).collect())
            .unwrap_or_default()
    };
    assert_eq!(order(&h), [a.clone(), b.clone(), c.clone()]);
    h.get_by_label_contains("Arrange").click();
    h.run();
    for label in [
        "Bring to Front",
        "Bring Forward",
        "Send Backward",
        "Send to Back",
    ] {
        assert!(h.query_by_label(label).is_some(), "{label}");
    }
    h.get_by_label("Bring to Front").click();
    h.run();
    assert_eq!(order(&h), [b.clone(), c.clone(), a.clone()]);
    assert_eq!(undo_label(&h).as_deref(), Some("Bring to front"));
    h.get_by_label_contains("Arrange").click();
    h.run();
    h.get_by_label("Send to Back").click();
    h.run();
    assert_eq!(order(&h), [a, b, c]);
}

#[test]
fn a_dragged_shape_lines_up_with_a_nearby_shape_and_alt_turns_that_off() {
    let mut h = harness();
    run_command(&mut h, "view.alignment_guides", json!({ "enabled": true }));
    let _target = rect_shape(&mut h, 1000.0, 300.0);
    let moving = rect_shape(&mut h, 900.0, 500.0);
    let shape_x = |h: &Harness| session(h).current_shapes().unwrap().get(&moving).unwrap().x;
    // Press on the left edge and drag right so the left edge ends 3 short of the target's.
    drag(&mut h, (900.0, 530.0), (997.0, 530.0), 8);
    assert!((shape_x(&h) - 1000.0).abs() < 0.5, "{}", shape_x(&h));
    run_command(&mut h, "edit.undo", Value::Null);
    assert_eq!(shape_x(&h), 900.0);
    // With Alt held the shape goes exactly where the pointer took it.
    with_modifiers(&h, egui::Modifiers::ALT);
    drag(&mut h, (925.0, 500.0), (1022.0, 500.0), 8);
    with_modifiers(&h, egui::Modifiers::NONE);
    h.run();
    assert!((shape_x(&h) - 997.0).abs() < 0.5, "{}", shape_x(&h));
    assert_eq!(
        session(&h)
            .current_shapes()
            .unwrap()
            .get(&moving)
            .unwrap()
            .w,
        100.0,
        "it moved, it was not resized"
    );
}

#[test]
fn snap_to_grid_puts_a_dragged_shape_on_the_grid_lines() {
    let mut h = harness();
    run_command(&mut h, "view.rule_lines", json!({ "style": "grid_large" }));
    run_command(&mut h, "view.snap_to_grid", json!({ "enabled": true }));
    let id = rect_shape(&mut h, 900.0, 500.0);
    drag(&mut h, (900.0, 530.0), (910.0, 557.0), 6);
    let shape = session(&h)
        .current_shapes()
        .unwrap()
        .get(&id)
        .unwrap()
        .clone();
    let b = notecraft_canvas::shape::bounds(&shape);
    for edge in [b.min.x, b.min.y] {
        let off = (edge / 48.0).round() * 48.0 - edge;
        assert!(off.abs() < 0.2, "{edge} is {off} from a line, {shape:?}");
    }
    // Without the setting the shape goes where the pointer took it. (Press on the top edge,
    // away from the handles of the shape that is still selected.)
    run_command(&mut h, "edit.undo", Value::Null);
    run_command(&mut h, "view.snap_to_grid", json!({ "enabled": false }));
    drag(&mut h, (925.0, 500.0), (935.0, 527.0), 6);
    let free = session(&h)
        .current_shapes()
        .unwrap()
        .get(&id)
        .unwrap()
        .clone();
    assert!(
        (free.x - 910.0).abs() < 0.5 && (free.y - 527.0).abs() < 0.5,
        "{free:?}"
    );
}

#[test]
fn the_view_tab_toggles_the_snapping_settings() {
    let mut h = harness();
    h.get_by_label("View").click();
    h.run();
    assert!(!session(&h).view().snap_to_grid);
    assert!(
        !session(&h).view().alignment_guides,
        "the harness turned it off"
    );
    h.get_by_label("Snap to Grid").click();
    h.run();
    assert!(session(&h).view().snap_to_grid);
    h.get_by_label("Alignment Guides").click();
    h.run();
    assert!(session(&h).view().alignment_guides);
    h.get_by_label("Snap to Grid").click();
    h.run();
    assert!(!session(&h).view().snap_to_grid);
}

#[test]
fn insert_space_pushes_the_content_below_the_drag_down_in_one_undo_step() {
    let mut h = harness();
    let above = stroke(&mut h, json!([[950, 400], [990, 410]]));
    let below = stroke(&mut h, json!([[950, 600], [990, 610]]));
    let shape = rect_shape(&mut h, 1100.0, 650.0);
    h.get_by_label("Insert Space").click();
    h.run();
    assert_eq!(session(&h).ink().tool().id(), "insert_space");
    drag(&mut h, (880.0, 500.0), (880.0, 570.0), 7);
    assert_eq!(first_point(&h, &above), (950.0, 400.0));
    let (x, y) = first_point(&h, &below);
    assert!(
        (x - 950.0).abs() < 0.5 && (y - 670.0).abs() < 1.0,
        "{x} {y}"
    );
    let pushed = session(&h).current_shapes().unwrap().get(&shape).unwrap().y;
    assert!((pushed - 720.0).abs() < 1.0, "{pushed}");
    assert_eq!(
        session(&h).ink().tool().id(),
        "type",
        "one use, then typing"
    );
    assert_eq!(undo_label(&h).as_deref(), Some("Insert space"));
    run_command(&mut h, "edit.undo", Value::Null);
    assert_eq!(first_point(&h, &below), (950.0, 600.0));
    let back = session(&h).current_shapes().unwrap().get(&shape).unwrap().y;
    assert_eq!(back, 650.0);
}

#[test]
fn pulling_up_with_insert_space_removes_the_gap_and_no_more() {
    let mut h = harness();
    let below = stroke(&mut h, json!([[950, 700], [990, 710]]));
    h.get_by_label("Insert Space").click();
    h.run();
    // Pull up 400 units from y 500; the content is 200 below the line, so only 200 go.
    drag(&mut h, (880.0, 500.0), (880.0, 100.0), 8);
    let (_, y) = first_point(&h, &below);
    assert!((y - 500.0).abs() < 2.0, "{y}");
}

#[test]
fn the_draw_tab_color_recolors_a_selected_stroke() {
    let mut h = harness();
    let line = stroke(&mut h, json!([[950, 400], [990, 410]]));
    run_command(
        &mut h,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": line }] }),
    );
    run_command(&mut h, "draw.color", json!({ "color": "#E81123" }));
    let color = session(&h).current_ink().unwrap().get(&line).unwrap().color;
    assert_eq!(color.to_hex(), "#E81123");
    assert_eq!(undo_label(&h).as_deref(), Some("Recolor selection"));
}

#[test]
fn a_selection_drag_shows_its_ink_moving_and_the_default_order_has_no_plan() {
    let mut h = harness();
    let line = stroke(&mut h, json!([[950, 400], [990, 410]]));
    run_command(
        &mut h,
        "select.set",
        json!({ "items": [{ "kind": "stroke", "id": line }] }),
    );
    assert_eq!(h.state().canvas().seen().passes, None);
    let start = at(&h, 970.0, 405.0);
    h.hover_at(start);
    h.step();
    h.drag_at(start);
    h.step();
    for i in 1..=6 {
        h.hover_at(start + egui::vec2(5.0 * i as f32, 0.0));
        h.step();
    }
    let live = h.state().canvas().seen().live_ink;
    assert!(matches!(live, Some((1, 0, d)) if d.x > 1.0), "{live:?}");
    h.drop_at(start + egui::vec2(30.0, 0.0));
    h.step();
    h.step();
    assert_eq!(h.state().canvas().seen().live_ink, None);
}
