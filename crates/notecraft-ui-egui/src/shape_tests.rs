//! Shape and ruler tests with the egui_kittest harness: the Shapes gallery, dragging out a
//! shape (with Shift), selecting one, its handles, moving, resizing, rotating, and deleting,
//! and the ruler (toggle, move, wheel, twist, and the ink that snaps to it). The harness sends
//! synthetic pointer events to the real window; nothing touches a live window.

use egui_kittest::kittest::{NodeT, Queryable};
use notecraft_core::ShapeKind;
use serde_json::json;

use crate::app_shell::AppShell;

type Harness = egui_kittest::Harness<'static, AppShell>;

fn harness() -> Harness {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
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
    harness
}

fn session(harness: &Harness) -> &notecraft_engine::Session {
    harness.state().session()
}

fn run_command(harness: &mut Harness, id: &str, args: serde_json::Value) {
    assert!(harness.state_mut().dispatch(id, args), "{id} failed");
    harness.run();
}

/// The screen point of page point (`x`, `y`) at 100% zoom with the page not scrolled.
fn at(harness: &Harness, x: f32, y: f32) -> egui::Pos2 {
    harness.get_by_label("Canvas").rect().min + egui::vec2(x, y)
}

/// Press at `from`, move through `steps` points to `to`, release. Every event gets a frame.
fn drag(harness: &mut Harness, from: egui::Pos2, to: egui::Pos2, steps: usize) {
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        harness.hover_at(from + (to - from) * t);
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
}

/// [`drag`] between two page points.
fn drag_page(harness: &mut Harness, from: (f32, f32), to: (f32, f32), steps: usize) {
    let (a, b) = (at(harness, from.0, from.1), at(harness, to.0, to.1));
    drag(harness, a, b, steps);
}

fn shapes(harness: &Harness) -> Vec<notecraft_core::Shape> {
    session(harness)
        .current_shapes()
        .map(|l| l.shapes().to_vec())
        .unwrap_or_default()
}

fn add_rectangle(harness: &mut Harness) {
    run_command(
        harness,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 300, "y": 300, "w": 120, "h": 80, "fill": "#FFEE99" }),
    );
}

fn select(harness: &mut Harness, id: &str) {
    run_command(harness, "shape.select", json!({ "id": id }));
}

#[test]
fn the_shapes_gallery_lists_the_sixteen_presets_and_picking_one_picks_up_the_shape_tool() {
    let mut harness = harness();
    harness
        .get_all_by_label("Shapes")
        .next()
        .expect("button")
        .click();
    harness.run();
    for kind in ShapeKind::ALL {
        assert!(
            harness.query_all_by_label(kind.name()).next().is_some(),
            "{} is missing from the gallery",
            kind.name()
        );
    }
    for label in ["Shape Fill", "Shape Outline", "Shape Weight"] {
        assert!(harness.query_by_label_contains(label).is_some(), "{label}");
    }
    harness
        .get_all_by_label("Rounded Rectangle")
        .next()
        .expect("cell")
        .click();
    harness.run();
    let ink = session(&harness).ink();
    assert_eq!(ink.tool().id(), "shape");
    assert_eq!(ink.shape_kind(), ShapeKind::RoundedRectangle);
    // The gallery closed with the pick.
    assert!(harness.query_by_label("Pentagon").is_none());
}

#[test]
fn the_shapes_button_is_raised_while_the_shape_tool_is_in_use() {
    let mut harness = harness();
    run_command(&mut harness, "draw.shape", json!({ "kind": "star" }));
    harness
        .get_all_by_label("Shapes")
        .next()
        .expect("button")
        .click();
    harness.run();
    // The cell of the preset in use is the checked one.
    let star = harness.get_all_by_label("Star").next().expect("star");
    assert_eq!(
        star.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    let ellipse = harness.get_all_by_label("Ellipse").next().expect("ellipse");
    assert_ne!(
        ellipse.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
}

#[test]
fn dragging_with_the_shape_tool_draws_the_shape_selects_it_and_goes_back_to_selecting() {
    let mut harness = harness();
    run_command(
        &mut harness,
        "draw.pen",
        json!({ "color": "#1565C0", "width": 3 }),
    );
    run_command(&mut harness, "draw.shape", json!({ "kind": "ellipse" }));
    drag_page(&mut harness, (300.0, 300.0), (420.0, 380.0), 10);
    let all = shapes(&harness);
    assert_eq!(all.len(), 1);
    let s = &all[0];
    assert_eq!(s.kind, ShapeKind::Ellipse);
    assert!((s.x - 300.0).abs() < 1.0 && (s.y - 300.0).abs() < 1.0);
    assert!((s.w - 120.0).abs() < 1.0 && (s.h - 80.0).abs() < 1.0);
    // The pen gave the color and width.
    assert_eq!(s.stroke.to_hex(), "#1565C0");
    assert_eq!(s.width, 4.0);
    assert_eq!(session(&harness).ink().tool().id(), "type");
    assert_eq!(session(&harness).selected_shape_id(), Some("sh1"));
    // One step undoes the whole drawing.
    run_command(&mut harness, "edit.undo", serde_json::Value::Null);
    assert!(shapes(&harness).is_empty());
}

#[test]
fn a_drag_in_the_other_direction_makes_the_same_box() {
    let mut harness = harness();
    run_command(&mut harness, "draw.shape", json!({ "kind": "rectangle" }));
    drag_page(&mut harness, (420.0, 380.0), (300.0, 300.0), 8);
    let s = shapes(&harness)[0].clone();
    assert!((s.x - 300.0).abs() < 1.0 && (s.w - 120.0).abs() < 1.0);
    assert!(s.w > 0.0 && s.h > 0.0);
}

#[test]
fn a_line_drawn_up_and_left_keeps_its_direction() {
    let mut harness = harness();
    run_command(&mut harness, "draw.shape", json!({ "kind": "arrow" }));
    drag_page(&mut harness, (400.0, 400.0), (300.0, 340.0), 8);
    let s = shapes(&harness)[0].clone();
    assert!(
        (s.w + 100.0).abs() < 1.0 && (s.h + 60.0).abs() < 1.0,
        "{s:?}"
    );
}

fn with_shift(harness: &Harness, down: bool) {
    let modifiers = if down {
        egui::Modifiers::SHIFT
    } else {
        egui::Modifiers::NONE
    };
    harness.event(egui::Event::ModifiersChanged(modifiers));
}

#[test]
fn holding_shift_makes_a_circle_a_square_and_a_45_degree_line() {
    let mut harness = harness();
    with_shift(&harness, true);
    harness.step();
    run_command(&mut harness, "draw.shape", json!({ "kind": "ellipse" }));
    with_shift(&harness, true);
    drag_page(&mut harness, (300.0, 300.0), (450.0, 360.0), 10);
    let circle = shapes(&harness)[0].clone();
    assert!(
        (circle.w - 150.0).abs() < 1.0 && (circle.h - 150.0).abs() < 1.0,
        "{circle:?}"
    );
    // Square from a rectangle, dragged up and left.
    run_command(&mut harness, "draw.shape", json!({ "kind": "rectangle" }));
    with_shift(&harness, true);
    drag_page(&mut harness, (700.0, 500.0), (640.0, 400.0), 10);
    let square = shapes(&harness)[1].clone();
    assert!(
        (square.w - 100.0).abs() < 1.0 && (square.h - 100.0).abs() < 1.0,
        "{square:?}"
    );
    assert!(
        (square.x - 600.0).abs() < 1.0 && (square.y - 400.0).abs() < 1.0,
        "{square:?}"
    );
    // A line at about 40 degrees snaps to 45.
    run_command(&mut harness, "draw.shape", json!({ "kind": "line" }));
    with_shift(&harness, true);
    drag_page(&mut harness, (300.0, 600.0), (400.0, 684.0), 10);
    let line = shapes(&harness)[2].clone();
    assert!((line.w - line.h).abs() < 1.0, "{line:?}");
    with_shift(&harness, false);
    harness.step();
}

#[test]
fn without_shift_a_drag_keeps_the_shape_it_was_given() {
    let mut harness = harness();
    run_command(&mut harness, "draw.shape", json!({ "kind": "ellipse" }));
    drag_page(&mut harness, (300.0, 300.0), (450.0, 360.0), 10);
    let oval = shapes(&harness)[0].clone();
    assert!(
        (oval.w - 150.0).abs() < 1.0 && (oval.h - 60.0).abs() < 1.0,
        "{oval:?}"
    );
}

#[test]
fn a_tiny_drag_with_the_shape_tool_draws_nothing() {
    let mut harness = harness();
    run_command(&mut harness, "draw.shape", json!({ "kind": "star" }));
    drag_page(&mut harness, (300.0, 300.0), (302.0, 301.0), 2);
    assert!(shapes(&harness).is_empty());
    assert_eq!(session(&harness).ink().tool().id(), "shape");
}

#[test]
fn clicking_a_shape_selects_it_and_shows_nine_handles_and_clicking_away_ends_it() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    assert!(harness.query_by_label("Rotate shape").is_none());
    // The shape is filled, so its inside is a hit.
    harness.hover_at(at(&harness, 360.0, 340.0));
    harness.step();
    harness.drag_at(at(&harness, 360.0, 340.0));
    harness.step();
    harness.drop_at(at(&harness, 360.0, 340.0));
    harness.run();
    assert_eq!(session(&harness).selected_shape_id(), Some("sh1"));
    for label in [
        "Resize shape from the top left",
        "Resize shape from the top right",
        "Resize shape from the bottom left",
        "Resize shape from the bottom right",
        "Resize shape from the top",
        "Resize shape from the right",
        "Resize shape from the bottom",
        "Resize shape from the left",
        "Rotate shape",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // Clicking the empty page far from the shape selects nothing.
    harness.hover_at(at(&harness, 900.0, 600.0));
    harness.step();
    harness.drag_at(at(&harness, 900.0, 600.0));
    harness.step();
    harness.drop_at(at(&harness, 900.0, 600.0));
    harness.run();
    assert_eq!(session(&harness).selected_shape_id(), None);
    assert!(harness.query_by_label("Rotate shape").is_none());
}

#[test]
fn an_outline_shape_is_selected_by_its_edge_and_not_by_its_empty_inside() {
    let mut harness = harness();
    run_command(
        &mut harness,
        "shape.insert",
        json!({ "kind": "rectangle", "x": 300, "y": 300, "w": 120, "h": 80 }),
    );
    let tap = |harness: &mut Harness, x: f32, y: f32| {
        harness.hover_at(at(harness, x, y));
        harness.step();
        harness.drag_at(at(harness, x, y));
        harness.step();
        harness.drop_at(at(harness, x, y));
        harness.run();
    };
    tap(&mut harness, 360.0, 340.0);
    assert_eq!(session(&harness).selected_shape_id(), None);
    tap(&mut harness, 300.0, 340.0);
    assert_eq!(session(&harness).selected_shape_id(), Some("sh1"));
}

#[test]
fn dragging_a_shape_moves_it_as_one_undo_step() {
    let mut harness = harness();
    // Exact distances: no alignment guides in the way.
    run_command(
        &mut harness,
        "view.alignment_guides",
        json!({ "enabled": false }),
    );
    add_rectangle(&mut harness);
    drag_page(&mut harness, (360.0, 340.0), (410.0, 365.0), 10);
    let s = shapes(&harness)[0].clone();
    assert!(
        (s.x - 350.0).abs() < 1.0 && (s.y - 325.0).abs() < 1.0,
        "{s:?}"
    );
    assert_eq!(session(&harness).selected_shape_id(), Some("sh1"));
    // Undo takes back the move and only the move.
    run_command(&mut harness, "edit.undo", serde_json::Value::Null);
    let s = shapes(&harness)[0].clone();
    assert_eq!((s.x, s.y), (300.0, 300.0));
    run_command(&mut harness, "edit.redo", serde_json::Value::Null);
    assert!((shapes(&harness)[0].x - 350.0).abs() < 1.0);
}

fn handle_center(harness: &Harness, label: &str) -> egui::Pos2 {
    harness.get_by_label(label).rect().center()
}

#[test]
fn dragging_a_corner_handle_resizes_the_shape_and_keeps_the_opposite_corner() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    select(&mut harness, "sh1");
    let from = handle_center(&harness, "Resize shape from the bottom right");
    drag(&mut harness, from, from + egui::vec2(60.0, 40.0), 10);
    let s = shapes(&harness)[0].clone();
    assert!(
        (s.x - 300.0).abs() < 1.0 && (s.y - 300.0).abs() < 1.0,
        "{s:?}"
    );
    assert!(
        (s.w - 180.0).abs() < 1.5 && (s.h - 120.0).abs() < 1.5,
        "{s:?}"
    );
    run_command(&mut harness, "edit.undo", serde_json::Value::Null);
    let s = shapes(&harness)[0].clone();
    assert_eq!((s.w, s.h), (120.0, 80.0));
}

#[test]
fn dragging_an_edge_handle_changes_one_side() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    select(&mut harness, "sh1");
    let from = handle_center(&harness, "Resize shape from the left");
    drag(&mut harness, from, from - egui::vec2(50.0, 20.0), 10);
    let s = shapes(&harness)[0].clone();
    assert!(
        (s.x - 250.0).abs() < 1.5 && (s.w - 170.0).abs() < 1.5,
        "{s:?}"
    );
    assert!(
        (s.y - 300.0).abs() < 0.1 && (s.h - 80.0).abs() < 0.1,
        "{s:?}"
    );
}

#[test]
fn shift_keeps_the_proportions_of_a_corner_resize() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    select(&mut harness, "sh1");
    let from = handle_center(&harness, "Resize shape from the bottom right");
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    with_shift(&harness, true);
    harness.step();
    for i in 1..=10 {
        harness.hover_at(from + egui::vec2(6.0 * i as f32, 0.0));
        harness.step();
    }
    harness.drop_at(from + egui::vec2(60.0, 0.0));
    harness.step();
    harness.step();
    with_shift(&harness, false);
    harness.step();
    let s = shapes(&harness)[0].clone();
    assert!((s.w / s.h - 1.5).abs() < 0.01, "{} by {}", s.w, s.h);
    assert!((s.w - 180.0).abs() < 1.5, "{s:?}");
}

#[test]
fn dragging_the_rotate_handle_turns_the_shape() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    select(&mut harness, "sh1");
    let knob = handle_center(&harness, "Rotate shape");
    let center = at(&harness, 360.0, 340.0);
    // Straight above the center to straight right of it: a quarter turn.
    assert!((knob.x - center.x).abs() < 1.0 && knob.y < center.y);
    drag(&mut harness, knob, center + egui::vec2(100.0, 0.0), 12);
    let s = shapes(&harness)[0].clone();
    assert!((s.rot - 90.0).abs() < 1.0, "{s:?}");
    assert_eq!((s.x, s.y, s.w, s.h), (300.0, 300.0, 120.0, 80.0));
    run_command(&mut harness, "edit.undo", serde_json::Value::Null);
    assert_eq!(shapes(&harness)[0].rot, 0.0);
}

#[test]
fn shift_turns_in_steps_of_15_degrees() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    select(&mut harness, "sh1");
    let knob = handle_center(&harness, "Rotate shape");
    let center = at(&harness, 360.0, 340.0);
    harness.hover_at(knob);
    harness.step();
    harness.drag_at(knob);
    harness.step();
    with_shift(&harness, true);
    harness.step();
    // 20 degrees clockwise from straight up.
    let radius = 100.0_f32;
    let target = center
        + egui::vec2(
            radius * 20.0_f32.to_radians().sin(),
            -radius * 20.0_f32.to_radians().cos(),
        );
    for i in 1..=8 {
        harness.hover_at(knob + (target - knob) * (i as f32 / 8.0));
        harness.step();
    }
    harness.drop_at(target);
    harness.step();
    harness.step();
    with_shift(&harness, false);
    harness.step();
    let rot = shapes(&harness)[0].rot;
    assert!((rot - 15.0).abs() < 0.01, "{rot}");
}

#[test]
fn a_line_has_end_point_handles_and_dragging_one_moves_that_end() {
    let mut harness = harness();
    run_command(
        &mut harness,
        "shape.insert",
        json!({ "kind": "arrow", "x": 300, "y": 300, "w": 150, "h": 0 }),
    );
    select(&mut harness, "sh1");
    assert!(harness
        .query_by_label("Move the start of the line")
        .is_some());
    assert!(harness
        .query_by_label("Resize shape from the top left")
        .is_none());
    let end = handle_center(&harness, "Move the end of the line");
    drag(&mut harness, end, end + egui::vec2(0.0, 90.0), 10);
    let s = shapes(&harness)[0].clone();
    assert!(
        (s.x - 300.0).abs() < 0.2 && (s.y - 300.0).abs() < 0.2,
        "{s:?}"
    );
    assert!(
        (s.w - 150.0).abs() < 1.0 && (s.h - 90.0).abs() < 1.0,
        "{s:?}"
    );
}

#[test]
fn delete_removes_the_selected_shape_and_undo_brings_it_back() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    select(&mut harness, "sh1");
    harness.key_press(egui::Key::Delete);
    harness.run();
    assert!(shapes(&harness).is_empty());
    assert_eq!(session(&harness).selected_shape_id(), None);
    run_command(&mut harness, "edit.undo", serde_json::Value::Null);
    assert_eq!(shapes(&harness).len(), 1);
}

#[test]
fn delete_with_no_shape_selected_leaves_shapes_alone() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    harness.key_press(egui::Key::Delete);
    harness.run();
    assert_eq!(shapes(&harness).len(), 1);
}

#[test]
fn a_shape_is_painted_with_its_fill_and_outline() {
    let mut harness = harness();
    add_rectangle(&mut harness);
    harness.step();
    let mut filled = false;
    for clipped in &harness.output().shapes {
        if let egui::Shape::Mesh(mesh) = &clipped.shape {
            filled |= mesh
                .vertices
                .iter()
                .any(|v| v.color == egui::Color32::from_rgb(0xFF, 0xEE, 0x99));
        }
    }
    assert!(filled, "no mesh in the fill color");
}

#[test]
fn the_shape_style_menus_set_the_next_shapes_and_the_selected_one() {
    let mut harness = harness();
    // With nothing selected: what the next shapes get.
    harness
        .get_all_by_label("Shapes")
        .next()
        .expect("button")
        .click();
    harness.run();
    harness.get_by_label_contains("Shape Weight").click();
    harness.run();
    harness.get_by_label("6 pt").click();
    harness.run();
    assert_eq!(session(&harness).ink().shape_style().width_pt, Some(6.0));
    run_command(
        &mut harness,
        "shape.insert",
        json!({ "kind": "hexagon", "x": 300, "y": 300, "w": 100, "h": 100 }),
    );
    assert_eq!(shapes(&harness)[0].width, 8.0);
    // With a shape selected: the shape.
    select(&mut harness, "sh1");
    harness
        .get_all_by_label("Shapes")
        .next()
        .expect("button")
        .click();
    harness.run();
    harness.get_by_label_contains("Shape Weight").click();
    harness.run();
    harness.get_by_label("1 pt").click();
    harness.run();
    assert!((shapes(&harness)[0].width - 4.0 / 3.0).abs() < 1.0e-3);
}

// ---- the ruler ----

fn ruler(harness: &Harness) -> (notecraft_canvas::ruler::Ruler, bool) {
    session(harness).ink().ruler()
}

#[test]
fn the_ruler_button_shows_and_hides_the_ruler() {
    let mut harness = harness();
    assert!(!ruler(&harness).1);
    harness.get_by_label("Ruler").click();
    harness.run();
    assert!(ruler(&harness).1);
    harness.get_by_label("Ruler").click();
    harness.run();
    assert!(!ruler(&harness).1);
}

#[test]
fn the_ruler_is_painted_over_the_page() {
    let mut harness = harness();
    run_command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "angle": 30 }),
    );
    harness.step();
    // A body, ticks, and numbers: far more shapes than the bare page.
    let texts = harness
        .output()
        .shapes
        .iter()
        .filter(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "1"))
        .count();
    assert!(texts >= 1, "no centimeter number");
}

#[test]
fn dragging_the_ruler_moves_it() {
    let mut harness = harness();
    run_command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "angle": 0 }),
    );
    drag_page(&mut harness, (600.0, 400.0), (650.0, 460.0), 10);
    let (r, visible) = ruler(&harness);
    assert!(visible);
    assert!(
        (r.center.x - 650.0).abs() < 1.0 && (r.center.y - 460.0).abs() < 1.0,
        "{r:?}"
    );
    // No shape, stroke, or text caret came of the drag.
    assert!(shapes(&harness).is_empty());
    assert!(session(&harness).text_cursor().is_none());
}

#[test]
fn the_mouse_wheel_over_the_ruler_turns_it_and_the_page_does_not_scroll() {
    let mut harness = harness();
    run_command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "angle": 0 }),
    );
    let over = at(&harness, 600.0, 400.0);
    harness.hover_at(over);
    harness.step();
    let before = harness.get_by_label("Canvas").rect();
    for _ in 0..10 {
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -50.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run();
    let (r, _) = ruler(&harness);
    assert!(r.angle > 0.0 && r.angle < 360.0, "{}", r.angle);
    assert!(
        (r.angle - 10.0).abs() < 1.0 || (r.angle - 350.0).abs() < 1.0,
        "{}",
        r.angle
    );
    assert_eq!(harness.get_by_label("Canvas").rect(), before);
    // The page itself did not scroll.
    let origin = harness.state().canvas().viewport().origin();
    assert_eq!((origin.x, origin.y), (0.0, 0.0));
}

#[test]
fn the_wheel_off_the_ruler_leaves_it_alone() {
    let mut harness = harness();
    run_command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "angle": 0 }),
    );
    harness.hover_at(at(&harness, 150.0, 650.0));
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -50.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    assert_eq!(ruler(&harness).0.angle, 0.0);
}

#[test]
fn a_two_finger_twist_over_the_ruler_turns_it() {
    let mut harness = harness();
    run_command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "angle": 0 }),
    );
    harness.hover_at(at(&harness, 600.0, 400.0));
    harness.step();
    harness.event(egui::Event::Rotate(std::f32::consts::FRAC_PI_6));
    harness.step();
    assert!(
        (ruler(&harness).0.angle - 30.0).abs() < 0.1,
        "{}",
        ruler(&harness).0.angle
    );
}

#[test]
fn a_pen_stroke_that_starts_at_the_ruler_edge_is_laid_along_it() {
    let mut harness = harness();
    run_command(&mut harness, "draw.pen", json!({ "width": 2 }));
    run_command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "angle": 0, "length": 400 }),
    );
    // The ruler is 72 tall: its top edge is at y = 364. Start 6 above it and wobble along.
    let from = at(&harness, 450.0, 358.0);
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    for i in 1..=20 {
        let wobble = ((i % 3) as f32 - 1.0) * 3.0;
        harness.hover_at(from + egui::vec2(i as f32 * 8.0, wobble));
        harness.step();
    }
    harness.drop_at(from + egui::vec2(160.0, 0.0));
    harness.step();
    harness.step();
    let layer = session(&harness).current_ink().expect("ink");
    assert_eq!(layer.len(), 1);
    let points = &layer.strokes()[0].points;
    assert_eq!(points.len(), 2);
    assert!(
        points.iter().all(|p| (p.y - 364.0).abs() < 0.2),
        "{points:?}"
    );
    assert!((points[0].x - 450.0).abs() < 1.5 && (points[1].x - 610.0).abs() < 1.5);
}

#[test]
fn a_pen_stroke_far_from_the_ruler_is_not_changed() {
    let mut harness = harness();
    run_command(&mut harness, "draw.pen", json!({ "width": 2 }));
    run_command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "length": 400 }),
    );
    let from = at(&harness, 450.0, 600.0);
    drag(&mut harness, from, from + egui::vec2(160.0, 20.0), 20);
    let layer = session(&harness).current_ink().expect("ink");
    assert!(layer.strokes()[0].points.len() > 10);
}

#[test]
fn a_press_on_the_ruler_body_moves_the_ruler_and_does_not_start_a_stroke() {
    let mut harness = harness();
    run_command(&mut harness, "draw.pen", json!({ "width": 2 }));
    run_command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "length": 400 }),
    );
    drag_page(&mut harness, (600.0, 400.0), (600.0, 460.0), 10);
    assert!(session(&harness).current_ink().is_none_or(|l| l.is_empty()));
    assert!((ruler(&harness).0.center.y - 460.0).abs() < 1.0);
}
