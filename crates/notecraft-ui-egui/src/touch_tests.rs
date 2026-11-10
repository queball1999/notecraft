//! Touch and palm rejection with the egui_kittest harness (PR 3.10). Synthetic `Event::Touch`
//! events stand in for a touch screen and a pen: a finger has no force, a pen has one. Each
//! event gets its own frame, and a frame is 1/20 s, so the palm grace period (half a second)
//! is 10 frames. There is no live window or OS input; hand checks on real hardware are
//! listed in build_plan/05 PR 3.10.

use egui_kittest::kittest::Queryable;
use serde_json::{json, Value};

use crate::app_shell::AppShell;

type Harness = egui_kittest::Harness<'static, AppShell>;

fn harness() -> Harness {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .with_step_dt(1.0 / 20.0)
        .with_max_steps(40)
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

fn command(harness: &mut Harness, id: &str, args: Value) {
    assert!(harness.state_mut().dispatch(id, args), "{id} failed");
    harness.run();
}

/// The screen point of page point (`x`, `y`) at 100% zoom with the page not scrolled.
fn at(harness: &Harness, x: f32, y: f32) -> egui::Pos2 {
    harness.get_by_label("Canvas").rect().min + egui::vec2(x, y)
}

fn touch(
    harness: &mut Harness,
    id: u64,
    phase: egui::TouchPhase,
    pos: egui::Pos2,
    force: Option<f32>,
) {
    harness.event(egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(id),
        phase,
        pos,
        force,
    });
    harness.step();
}

fn finger(harness: &mut Harness, id: u64, phase: egui::TouchPhase, pos: egui::Pos2) {
    touch(harness, id, phase, pos, None);
}

fn pen(harness: &mut Harness, phase: egui::TouchPhase, pos: egui::Pos2) {
    touch(harness, 99, phase, pos, Some(0.5));
}

/// One finger down at `from`, dragged to `to` in `steps` moves, and lifted.
fn finger_drag(harness: &mut Harness, id: u64, from: egui::Pos2, to: egui::Pos2, steps: usize) {
    finger(harness, id, egui::TouchPhase::Start, from);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        finger(harness, id, egui::TouchPhase::Move, from + (to - from) * t);
    }
    finger(harness, id, egui::TouchPhase::End, to);
    harness.step();
}

fn pen_drag(harness: &mut Harness, from: egui::Pos2, to: egui::Pos2, steps: usize) {
    pen(harness, egui::TouchPhase::Start, from);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        pen(harness, egui::TouchPhase::Move, from + (to - from) * t);
    }
    pen(harness, egui::TouchPhase::End, to);
    harness.step();
}

fn strokes(harness: &Harness) -> usize {
    harness
        .state()
        .session()
        .current_ink()
        .map_or(0, |layer| layer.len())
}

fn origin(harness: &Harness) -> (f32, f32) {
    let o = harness.state().canvas().viewport().origin();
    (o.x, o.y)
}

fn wait(harness: &mut Harness, frames: usize) {
    for _ in 0..frames {
        harness.step();
    }
}

#[test]
fn the_draw_tab_has_a_draw_with_touch_button_that_toggles_the_setting() {
    let mut harness = harness();
    assert!(!harness.state().session().ink().draw_with_touch());
    harness.get_by_label("Draw with Touch").click();
    harness.run();
    assert!(harness.state().session().ink().draw_with_touch());
    harness.get_by_label("Draw with Touch").click();
    harness.run();
    assert!(!harness.state().session().ink().draw_with_touch());
}

#[test]
fn one_finger_pans_the_page_while_draw_with_touch_is_off() {
    let mut harness = harness();
    command(&mut harness, "draw.pen", Value::Null);
    let from = at(&harness, 400.0, 600.0);
    finger_drag(&mut harness, 1, from, from + egui::vec2(0.0, -300.0), 10);
    harness.run();
    let (x, y) = origin(&harness);
    assert!(y > 200.0, "origin y {y}");
    assert!(x.abs() < 1.0, "origin x {x}");
    // The pen tool is active, and still the finger drew nothing.
    assert_eq!(strokes(&harness), 0);
}

#[test]
fn a_touch_that_starts_on_the_ribbon_does_not_pan_the_page() {
    let mut harness = harness();
    let from = egui::pos2(700.0, 60.0);
    finger_drag(&mut harness, 1, from, from + egui::vec2(0.0, 200.0), 10);
    harness.run();
    assert_eq!(origin(&harness), (0.0, 0.0));
}

#[test]
fn one_finger_draws_when_draw_with_touch_is_on() {
    let mut harness = harness();
    command(&mut harness, "draw.pen", json!({ "width": 3 }));
    command(&mut harness, "draw.touch", json!({ "enabled": true }));
    let from = at(&harness, 300.0, 400.0);
    finger_drag(&mut harness, 1, from, from + egui::vec2(200.0, 40.0), 12);
    harness.run();
    assert_eq!(strokes(&harness), 1);
    assert_eq!(origin(&harness), (0.0, 0.0));
}

#[test]
fn a_second_finger_cancels_the_stroke_and_the_pair_pans() {
    let mut harness = harness();
    command(&mut harness, "draw.pen", Value::Null);
    command(&mut harness, "draw.touch", json!({ "enabled": true }));
    let a = at(&harness, 300.0, 600.0);
    let b = at(&harness, 400.0, 600.0);
    finger(&mut harness, 1, egui::TouchPhase::Start, a);
    finger(
        &mut harness,
        1,
        egui::TouchPhase::Move,
        a + egui::vec2(10.0, 0.0),
    );
    finger(&mut harness, 2, egui::TouchPhase::Start, b);
    for i in 1..=10 {
        let up = egui::vec2(0.0, -20.0 * i as f32);
        finger(&mut harness, 1, egui::TouchPhase::Move, a + up);
        finger(&mut harness, 2, egui::TouchPhase::Move, b + up);
    }
    finger(&mut harness, 1, egui::TouchPhase::End, a);
    finger(&mut harness, 2, egui::TouchPhase::End, b);
    harness.run();
    assert_eq!(strokes(&harness), 0);
    assert!(origin(&harness).1 > 100.0, "{:?}", origin(&harness));
}

#[test]
fn a_pinch_zooms_the_page() {
    let mut harness = harness();
    let a = at(&harness, 400.0, 400.0);
    let b = at(&harness, 500.0, 400.0);
    finger(&mut harness, 1, egui::TouchPhase::Start, a);
    finger(&mut harness, 2, egui::TouchPhase::Start, b);
    for i in 1..=10 {
        let spread = egui::vec2(10.0 * i as f32, 0.0);
        finger(&mut harness, 1, egui::TouchPhase::Move, a - spread);
        finger(&mut harness, 2, egui::TouchPhase::Move, b + spread);
    }
    finger(&mut harness, 1, egui::TouchPhase::End, a);
    finger(&mut harness, 2, egui::TouchPhase::End, b);
    harness.run();
    let percent = harness.state().session().view().zoom_percent;
    assert!(percent > 150, "zoom {percent}");
}

#[test]
fn a_two_finger_twist_over_the_ruler_turns_it_and_does_not_zoom() {
    let mut harness = harness();
    command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "angle": 0 }),
    );
    // Let the ruler's first frame place it, then twist a quarter turn about (600, 400).
    harness.run();
    let center = at(&harness, 600.0, 400.0);
    let spot = |a: f32, sign: f32| center + egui::vec2(a.cos(), a.sin()) * 40.0 * sign;
    finger(&mut harness, 1, egui::TouchPhase::Start, spot(0.0, -1.0));
    finger(&mut harness, 2, egui::TouchPhase::Start, spot(0.0, 1.0));
    let steps = 15;
    for i in 1..=steps {
        let a = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
        finger(&mut harness, 1, egui::TouchPhase::Move, spot(a, -1.0));
        finger(&mut harness, 2, egui::TouchPhase::Move, spot(a, 1.0));
    }
    finger(&mut harness, 1, egui::TouchPhase::End, spot(1.5, -1.0));
    finger(&mut harness, 2, egui::TouchPhase::End, spot(1.5, 1.0));
    harness.run();
    let angle = harness.state().session().ink().ruler().0.angle;
    assert!((angle - 90.0).abs() < 3.0, "angle {angle}");
    assert_eq!(harness.state().session().view().zoom_percent, 100);
    assert_eq!(origin(&harness), (0.0, 0.0));
}

#[test]
fn a_two_finger_twist_off_the_ruler_does_not_turn_it() {
    let mut harness = harness();
    command(
        &mut harness,
        "draw.ruler",
        json!({ "x": 600, "y": 400, "angle": 0 }),
    );
    harness.run();
    let center = at(&harness, 600.0, 700.0);
    let spot = |a: f32, sign: f32| center + egui::vec2(a.cos(), a.sin()) * 40.0 * sign;
    finger(&mut harness, 1, egui::TouchPhase::Start, spot(0.0, -1.0));
    finger(&mut harness, 2, egui::TouchPhase::Start, spot(0.0, 1.0));
    for i in 1..=10 {
        let a = std::f32::consts::FRAC_PI_2 * i as f32 / 10.0;
        finger(&mut harness, 1, egui::TouchPhase::Move, spot(a, -1.0));
        finger(&mut harness, 2, egui::TouchPhase::Move, spot(a, 1.0));
    }
    harness.run();
    assert_eq!(harness.state().session().ink().ruler().0.angle, 0.0);
}

#[test]
fn a_palm_beside_the_pen_draws_nothing_and_pans_nothing() {
    let mut harness = harness();
    command(&mut harness, "draw.pen", json!({ "width": 3 }));
    command(&mut harness, "draw.touch", json!({ "enabled": true }));
    let tip = at(&harness, 300.0, 300.0);
    let palm = at(&harness, 380.0, 460.0);
    pen(&mut harness, egui::TouchPhase::Start, tip);
    // The palm lands while the pen is down and drags around.
    finger(&mut harness, 1, egui::TouchPhase::Start, palm);
    for i in 1..=10 {
        finger(
            &mut harness,
            1,
            egui::TouchPhase::Move,
            palm + egui::vec2(0.0, -30.0 * i as f32),
        );
        pen(
            &mut harness,
            egui::TouchPhase::Move,
            tip + egui::vec2(15.0 * i as f32, 0.0),
        );
    }
    finger(&mut harness, 1, egui::TouchPhase::End, palm);
    pen(
        &mut harness,
        egui::TouchPhase::End,
        tip + egui::vec2(150.0, 0.0),
    );
    harness.run();
    assert_eq!(strokes(&harness), 1, "only the pen draws");
    assert_eq!(origin(&harness), (0.0, 0.0));
}

#[test]
fn a_palm_that_lands_a_moment_before_the_pen_is_dropped_when_the_pen_comes_down() {
    let mut harness = harness();
    command(&mut harness, "draw.pen", json!({ "width": 3 }));
    command(&mut harness, "draw.touch", json!({ "enabled": true }));
    let palm = at(&harness, 380.0, 460.0);
    finger(&mut harness, 1, egui::TouchPhase::Start, palm);
    finger(
        &mut harness,
        1,
        egui::TouchPhase::Move,
        palm + egui::vec2(5.0, 0.0),
    );
    // The pen comes down: the stroke the palm began is dropped, not kept.
    let tip = at(&harness, 300.0, 300.0);
    pen_drag(&mut harness, tip, tip + egui::vec2(120.0, 0.0), 8);
    finger(&mut harness, 1, egui::TouchPhase::End, palm);
    harness.run();
    assert_eq!(strokes(&harness), 1);
}

#[test]
fn touch_stays_ignored_for_a_moment_after_the_pen_lifts_and_then_counts() {
    let mut harness = harness();
    command(&mut harness, "draw.pen", json!({ "width": 3 }));
    command(&mut harness, "draw.touch", json!({ "enabled": true }));
    let tip = at(&harness, 300.0, 300.0);
    pen_drag(&mut harness, tip, tip + egui::vec2(100.0, 0.0), 6);
    assert_eq!(strokes(&harness), 1);

    // A finger right after the pen lifted is the resting hand.
    let from = at(&harness, 300.0, 500.0);
    finger_drag(&mut harness, 1, from, from + egui::vec2(100.0, 0.0), 6);
    assert_eq!(strokes(&harness), 1, "inside the grace period");

    // Half a second on, a finger draws again.
    wait(&mut harness, 45);
    finger_drag(&mut harness, 2, from, from + egui::vec2(100.0, 0.0), 6);
    assert_eq!(strokes(&harness), 2, "after the grace period");
}

#[test]
fn a_tap_with_draw_with_touch_off_still_reaches_the_page() {
    // A tap must not be swallowed by the pan: it leaves no stroke and no pan, and the
    // recognizer is back to idle for the next touch.
    let mut harness = harness();
    let at = at(&harness, 400.0, 300.0);
    finger(&mut harness, 1, egui::TouchPhase::Start, at);
    finger(&mut harness, 1, egui::TouchPhase::End, at);
    harness.run();
    assert_eq!(origin(&harness), (0.0, 0.0));
    assert_eq!(strokes(&harness), 0);
    finger_drag(&mut harness, 2, at, at + egui::vec2(0.0, -200.0), 8);
    harness.run();
    assert!(origin(&harness).1 > 100.0);
}
