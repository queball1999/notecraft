//! Ink to Shape and Ink Replay with the egui_kittest harness: the Draw tab toggle, a pen
//! stroke drawn with the pointer that becomes a shape (and comes back with undo), and the
//! replay transport bar (play, pause, rewind, skip back, skip forward, the position slider,
//! and close) with the canvas drawing only what has been replayed. The harness sends
//! synthetic pointer events to the real window; nothing touches a live window.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::kittest::Queryable;
use notecraft_core::ShapeKind;
use serde_json::json;

use crate::app_shell::AppShell;
use crate::replay_bar::{
    close, pause, play, position, rewind, skip_back, skip_forward, speed_label,
};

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

fn command(harness: &mut Harness, id: &str, args: serde_json::Value) {
    assert!(harness.state_mut().dispatch(id, args), "{id} failed");
}

/// Run a command and give the window a few frames (a playing replay keeps repainting, so the
/// frames are counted, not awaited).
fn command_and_frames(harness: &mut Harness, id: &str, args: serde_json::Value) {
    command(harness, id, args);
    harness.run_steps(2);
}

fn at(harness: &Harness, x: f32, y: f32) -> egui::Pos2 {
    harness.get_by_label("Canvas").rect().min + egui::vec2(x, y)
}

/// Press at the first page point, move through the rest, release at the last. Every event
/// gets a frame.
fn pen_path(harness: &mut Harness, path: &[(f32, f32)]) {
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

/// The outline of a rectangle as pointer positions, a little under every 14 points.
fn rectangle(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<(f32, f32)> {
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
    let mut path = Vec::new();
    for pair in corners.windows(2) {
        let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
        let steps = (((bx - ax).abs() + (by - ay).abs()) / 14.0).ceil().max(1.0) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            path.push((ax + (bx - ax) * t, ay + (by - ay) * t));
        }
    }
    path.push((x0, y0));
    path
}

fn strokes(harness: &Harness) -> usize {
    session(harness).current_ink().map_or(0, |l| l.len())
}

fn shapes(harness: &Harness) -> Vec<notecraft_core::Shape> {
    session(harness)
        .current_shapes()
        .map(|l| l.shapes().to_vec())
        .unwrap_or_default()
}

/// Three strokes of 1, 0.5, and 2 seconds put there with the command, so the page has a
/// replay of 4 seconds (starts at 0, 1.25, and 2.0).
fn three_strokes(harness: &mut Harness) {
    for (y, length) in [(150.0, 400.0), (200.0, 200.0), (250.0, 800.0)] {
        command(
            harness,
            "ink.add_stroke",
            json!({ "points": [[100, y, 1], [100.0 + length / 2.0, y, 1], [100.0 + length, y, 1]] }),
        );
    }
    harness.run();
}

fn replay_state(harness: &Harness) -> (bool, f32) {
    let replay = session(harness).replay().expect("a replay is running");
    (replay.playing(), replay.time())
}

/// How many triangle vertices the page's ink puts in this frame's output: more strokes and
/// longer strokes give more.
fn ink_vertices(harness: &Harness) -> usize {
    harness
        .output()
        .shapes
        .iter()
        .map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) => mesh.vertices.len(),
            _ => 0,
        })
        .sum()
}

// --- Ink to Shape --------------------------------------------------------------------------

#[test]
fn the_ink_to_shape_button_toggles_the_mode() {
    let mut harness = harness();
    assert!(!session(&harness).ink().ink_to_shape());
    harness.get_by_label("Ink to Shape").click();
    harness.run();
    assert!(session(&harness).ink().ink_to_shape());
    harness.get_by_label("Ink to Shape").click();
    harness.run();
    assert!(!session(&harness).ink().ink_to_shape());
}

#[test]
fn a_rectangle_drawn_with_the_pen_becomes_a_shape_and_undo_brings_back_the_ink() {
    let mut harness = harness();
    command(
        &mut harness,
        "draw.pen",
        json!({ "color": "#E81123", "width": 2 }),
    );
    harness.get_by_label("Ink to Shape").click();
    harness.run();
    pen_path(&mut harness, &rectangle(250.0, 300.0, 520.0, 460.0));
    assert_eq!(strokes(&harness), 0, "the stroke was replaced");
    let all = shapes(&harness);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].kind, ShapeKind::Rectangle);
    assert_eq!(all[0].stroke.to_hex(), "#E81123");
    assert!((all[0].w - 270.0).abs() < 12.0 && (all[0].h - 160.0).abs() < 12.0);
    // Ctrl+Z (the command Undo runs) brings the ink back in one step.
    command(&mut harness, "edit.undo", serde_json::Value::Null);
    harness.run();
    assert_eq!((strokes(&harness), shapes(&harness).len()), (1, 0));
}

#[test]
fn with_the_mode_off_the_same_stroke_stays_ink() {
    let mut harness = harness();
    command(&mut harness, "draw.pen", json!({ "width": 2 }));
    pen_path(&mut harness, &rectangle(250.0, 300.0, 520.0, 460.0));
    assert_eq!((strokes(&harness), shapes(&harness).len()), (1, 0));
}

#[test]
fn a_small_mark_and_a_scribble_stay_ink_with_the_mode_on() {
    let mut harness = harness();
    command(&mut harness, "draw.pen", json!({ "width": 2 }));
    harness.get_by_label("Ink to Shape").click();
    harness.run();
    // A small box, as handwriting would make.
    pen_path(&mut harness, &rectangle(250.0, 300.0, 280.0, 318.0));
    // A zigzag.
    let zigzag: Vec<(f32, f32)> = (0..30)
        .map(|i| {
            (
                250.0 + i as f32 * 12.0,
                if i % 2 == 0 { 520.0 } else { 600.0 },
            )
        })
        .collect();
    pen_path(&mut harness, &zigzag);
    assert_eq!((strokes(&harness), shapes(&harness).len()), (2, 0));
}

// --- Ink Replay ----------------------------------------------------------------------------

#[test]
fn replay_on_a_page_with_no_ink_says_so() {
    let mut harness = harness();
    harness.get_by_label("Ink Replay").click();
    harness.run();
    assert!(session(&harness).replay().is_none());
    assert!(harness.query_by_label(&play()).is_none());
    assert!(
        harness
            .query_by_label_contains("no ink to replay")
            .is_some(),
        "the toast tells why"
    );
}

#[test]
fn the_ink_replay_button_opens_the_transport_bar_and_starts_playing() {
    let mut harness = harness();
    three_strokes(&mut harness);
    assert!(harness.query_by_label(&pause()).is_none());
    harness.get_by_label("Ink Replay").click();
    harness.run_steps(2);
    assert!(session(&harness).replay().is_some());
    for label in [
        &rewind(),
        &skip_back(),
        &pause(),
        &skip_forward(),
        &position(),
        &close(),
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // The Play button is the Pause button while time runs.
    assert!(harness.query_by_label(&play()).is_none());
    assert!(
        harness.query_by_label_contains("0:04").is_some(),
        "the total time"
    );
}

#[test]
fn the_clock_advances_a_frame_at_a_time_while_playing_and_pause_stops_it() {
    let mut harness = harness();
    three_strokes(&mut harness);
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    let (playing, after_start) = replay_state(&harness);
    assert!(playing && after_start > 0.0, "{after_start}");
    harness.run_steps(3);
    let (_, later) = replay_state(&harness);
    assert!(later > after_start, "{later} {after_start}");
    harness.get_by_label(&pause()).click();
    harness.run_steps(2);
    let (playing, paused_at) = replay_state(&harness);
    assert!(!playing);
    harness.run_steps(3);
    assert_eq!(replay_state(&harness).1, paused_at);
    // The button reads Play now, and pressing it plays again.
    assert!(harness.query_by_label(&pause()).is_none());
    harness.get_by_label(&play()).click();
    harness.run_steps(3);
    assert!(replay_state(&harness).0);
}

#[test]
fn rewind_and_the_skip_buttons_move_between_strokes() {
    let mut harness = harness();
    three_strokes(&mut harness);
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    command_and_frames(&mut harness, "replay.pause", serde_json::Value::Null);
    harness.get_by_label(&skip_forward()).click();
    harness.run_steps(2);
    assert_eq!(replay_state(&harness).1, 1.25);
    harness.get_by_label(&skip_forward()).click();
    harness.run_steps(2);
    assert_eq!(replay_state(&harness).1, 2.0);
    harness.get_by_label(&skip_back()).click();
    harness.run_steps(2);
    assert_eq!(replay_state(&harness).1, 1.25);
    harness.get_by_label(&rewind()).click();
    harness.run_steps(2);
    assert_eq!(replay_state(&harness), (false, 0.0));
}

#[test]
fn clicking_the_position_slider_goes_to_that_time() {
    let mut harness = harness();
    three_strokes(&mut harness);
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    command_and_frames(&mut harness, "replay.pause", serde_json::Value::Null);
    let rect = harness.get_by_label(&position()).rect();
    // Halfway along the track (the track is inset by 7 points at each end).
    harness.hover_at(rect.center());
    harness.step();
    harness.drag_at(rect.center());
    harness.step();
    harness.drop_at(rect.center());
    harness.run_steps(2);
    let (_, time) = replay_state(&harness);
    assert!((time - 2.0).abs() < 0.3, "{time}");
}

#[test]
fn the_canvas_draws_only_what_has_been_replayed() {
    let mut harness = harness();
    three_strokes(&mut harness);
    harness.run();
    let whole = ink_vertices(&harness);
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    command_and_frames(&mut harness, "replay.pause", serde_json::Value::Null);
    command_and_frames(&mut harness, "replay.rewind", serde_json::Value::Null);
    let at_start = ink_vertices(&harness);
    assert!(at_start < whole, "{at_start} {whole}");
    command_and_frames(&mut harness, "replay.seek", json!({ "time": 1.6 }));
    let middle = ink_vertices(&harness);
    assert!(
        at_start < middle && middle < whole,
        "{at_start} {middle} {whole}"
    );
    command_and_frames(&mut harness, "replay.seek", json!({ "time": 4.0 }));
    // At the end every stroke is there, and the page's ink was never touched.
    assert_eq!(strokes(&harness), 3);
    assert!(ink_vertices(&harness) >= whole.saturating_sub(whole / 10));
}

#[test]
fn a_replay_is_view_only() {
    let mut harness = harness();
    three_strokes(&mut harness);
    command(&mut harness, "draw.pen", json!({ "width": 2 }));
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    command_and_frames(&mut harness, "replay.pause", serde_json::Value::Null);
    // Drawing with the pen while the replay is open adds nothing.
    let from = at(&harness, 300.0, 500.0);
    harness.hover_at(from);
    harness.step();
    harness.drag_at(from);
    harness.step();
    for i in 1..=10 {
        harness.hover_at(from + egui::vec2(i as f32 * 12.0, 0.0));
        harness.step();
    }
    harness.drop_at(from + egui::vec2(120.0, 0.0));
    harness.run_steps(3);
    assert_eq!(strokes(&harness), 3);
}

#[test]
fn close_and_escape_end_the_replay_and_the_bar_goes_away() {
    let mut harness = harness();
    three_strokes(&mut harness);
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    harness.get_by_label(&close()).click();
    harness.run();
    assert!(session(&harness).replay().is_none());
    assert!(harness.query_by_label(&position()).is_none());
    // Escape does the same.
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    assert!(session(&harness).replay().is_some());
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(session(&harness).replay().is_none());
    // The button toggles it too.
    harness.get_by_label("Ink Replay").click();
    harness.run_steps(2);
    assert!(session(&harness).replay().is_some());
    harness.get_by_label("Ink Replay").click();
    harness.run_steps(2);
    assert!(session(&harness).replay().is_none());
}

#[test]
fn playing_to_the_end_pauses_and_leaves_the_whole_page() {
    let mut harness = harness();
    three_strokes(&mut harness);
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    command_and_frames(&mut harness, "replay.advance", json!({ "seconds": 100 }));
    assert_eq!(replay_state(&harness), (false, 4.0));
    // Now idle: the window can settle (no more repaint requests).
    harness.run();
    assert!(harness.query_by_label(&play()).is_some());
    assert_eq!(strokes(&harness), 3);
}

// --- Replay speed --------------------------------------------------------------------------

fn replay_speed(harness: &Harness) -> f32 {
    session(harness)
        .replay()
        .expect("a replay is running")
        .speed()
}

#[test]
fn the_speed_buttons_set_the_speed_and_the_clock_follows() {
    let mut harness = harness();
    three_strokes(&mut harness);
    command_and_frames(&mut harness, "draw.ink_replay", serde_json::Value::Null);
    for speed in [0.5_f32, 1.0, 2.0, 4.0] {
        assert!(
            harness.query_by_label(&speed_label(speed)).is_some(),
            "{speed}"
        );
    }
    assert_eq!(replay_speed(&harness), 1.0);
    harness.get_by_label(&speed_label(4.0)).click();
    harness.run_steps(2);
    assert_eq!(replay_speed(&harness), 4.0);
    harness.get_by_label(&speed_label(0.5)).click();
    harness.run_steps(2);
    assert_eq!(replay_speed(&harness), 0.5);
    // Rewind and compare how far a few frames get at each speed.
    let frames = |harness: &mut Harness, speed: f32| {
        command(harness, "replay.rewind", serde_json::Value::Null);
        command(harness, "replay.speed", json!({ "speed": speed }));
        command(harness, "replay.play", serde_json::Value::Null);
        harness.run_steps(6);
        replay_state(harness).1
    };
    let slow = frames(&mut harness, 0.5);
    let fast = frames(&mut harness, 4.0);
    assert!(fast > slow * 2.0, "slow {slow} fast {fast}");
}

// --- Replay from Here (the stroke menu) ------------------------------------------------------

/// A right click at `pos`.
fn right_click(harness: &mut Harness, pos: egui::Pos2) {
    harness.hover_at(pos);
    harness.run_steps(2);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run_steps(3);
}

/// The screen point of page point (`x`, `y`), found from where the canvas puts a stroke the pen
/// draws at a known screen point (the stroke is undone again).
fn page_to_screen(harness: &mut Harness, x: f32, y: f32) -> egui::Pos2 {
    command(harness, "draw.pen", json!({ "width": 2 }));
    let before = strokes(harness);
    let (sx, sy) = (900.0, 600.0);
    pen_path(harness, &[(sx, sy), (sx + 20.0, sy), (sx + 40.0, sy)]);
    assert_eq!(strokes(harness), before + 1);
    let layer = session(harness).current_ink().expect("ink");
    let first = layer.strokes().last().expect("the new stroke").points[0];
    let origin = at(harness, sx, sy) - egui::vec2(first.x, first.y);
    harness
        .state_mut()
        .dispatch("edit.undo", serde_json::Value::Null);
    harness.run_steps(2);
    assert_eq!(strokes(harness), before);
    origin + egui::vec2(x, y)
}

#[test]
fn a_right_click_on_a_stroke_offers_replay_from_here() {
    let mut harness = harness();
    three_strokes(&mut harness);
    let ids: Vec<String> = session(&harness)
        .current_ink()
        .unwrap()
        .strokes()
        .iter()
        .map(|s| s.id.clone())
        .collect();
    assert_eq!(ids.len(), 3);
    // The second stroke runs from x=100 to 300 at y=200.
    let on_second = page_to_screen(&mut harness, 200.0, 200.0);
    right_click(&mut harness, on_second);
    assert_eq!(strokes(&harness), 3, "a right click draws nothing");
    harness.get_by_label("Replay from Here").click();
    harness.run_steps(3);
    // The replay is open and starts as the second stroke begins (1.25 s): the first is whole.
    let (playing, time) = replay_state(&harness);
    assert!(playing);
    assert!((1.25..1.6).contains(&time), "{time}");
    let drawn = session(&harness).replay_strokes().unwrap();
    assert_eq!(drawn.len(), 2);
    assert_eq!(drawn[0].id, ids[0]);
    assert!(harness.query_by_label("Replay from Here").is_none());
}

#[test]
fn a_right_click_away_from_the_ink_opens_no_menu() {
    let mut harness = harness();
    three_strokes(&mut harness);
    let empty = page_to_screen(&mut harness, 200.0, 400.0);
    right_click(&mut harness, empty);
    assert!(harness.query_by_label("Replay from Here").is_none());
    assert!(session(&harness).replay().is_none());
}

#[test]
fn the_stroke_menu_closes_on_escape_and_starts_at_the_stroke_it_was_opened_on() {
    let mut harness = harness();
    three_strokes(&mut harness);
    let on_third = page_to_screen(&mut harness, 400.0, 250.0);
    right_click(&mut harness, on_third);
    harness.get_by_label("Replay from Here");
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(harness.query_by_label("Replay from Here").is_none());
    right_click(&mut harness, on_third);
    harness.get_by_label("Replay from Here").click();
    harness.run_steps(3);
    let (_, time) = replay_state(&harness);
    assert!((2.0..2.4).contains(&time), "{time}");
}
