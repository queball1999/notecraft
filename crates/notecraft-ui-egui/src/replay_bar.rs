//! The Ink Replay transport bar (IN-13), under the find bar while a replay runs. It draws
//! Rewind, Skip back, Play or Pause, Skip forward, a position slider, the time, and Close;
//! everything it does is a command (`replay.rewind`, `replay.skip_back`, `replay.play`,
//! `replay.pause`, `replay.skip_forward`, `replay.seek`, `replay.close`). The strokes
//! themselves are drawn by the canvas from `Session::replay_strokes`. Esc closes the replay.
//!
//! The icons are drawn here from triangles and bars; they are original work.

use crate::i18n::tr;
use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, WidgetInfo, WidgetType};
use notecraft_engine::cmd::{ids, CommandId, Map, Value};
use notecraft_engine::Session;

use crate::ribbon::Clicked;
use crate::themes::ThemeTokens;

/// Height of the bar when it shows.
pub const HEIGHT: f32 = 40.0;

/// The accessible names of the controls, which UI tests look up.
pub fn rewind() -> String {
    tr("replay-rewind")
}
pub fn skip_back() -> String {
    tr("replay-skip-back")
}
pub fn play() -> String {
    tr("replay-play")
}
pub fn pause() -> String {
    tr("replay-pause")
}
pub fn skip_forward() -> String {
    tr("replay-skip-forward")
}
pub fn position() -> String {
    tr("replay-position")
}
pub fn close() -> String {
    tr("replay-close")
}
/// The tooltip of the speed buttons.
pub fn speed_title() -> String {
    tr("replay-speed")
}

/// The accessible name of the button for `speed`: `0.5x`, `1x`, `2x`, `4x`.
pub fn speed_label(speed: f32) -> String {
    format!("{speed}x")
}

/// The room the bar takes: its height, or 0 while no replay runs.
pub fn height(session: &Session) -> f32 {
    if session.replay().is_some() {
        HEIGHT
    } else {
        0.0
    }
}

/// `1:05` for 65 seconds.
pub fn clock_text(seconds: f32) -> String {
    let whole = if seconds.is_finite() {
        seconds.max(0.0) as u32
    } else {
        0
    };
    format!("{}:{:02}", whole / 60, whole % 60)
}

fn push(out: &mut Vec<Clicked>, command: CommandId, args: Value) {
    out.push(Clicked { command, args });
}

#[derive(Clone, Copy)]
enum Glyph {
    Rewind,
    SkipBack,
    Play,
    Pause,
    SkipForward,
}

fn point(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}

/// A triangle with its tip at `tip_x`, pointing right (`dir` 1) or left (`dir` -1).
fn triangle(color: Color32, tip_x: f32, y: f32, half: f32, dir: f32) -> Shape {
    let back = tip_x - dir * half * 1.5;
    Shape::convex_polygon(
        vec![
            point(tip_x, y),
            point(back, y - half),
            point(back, y + half),
        ],
        color,
        Stroke::NONE,
    )
}

fn bar(color: Color32, x: f32, y: f32, half: f32) -> Shape {
    Shape::rect_filled(
        Rect::from_min_max(point(x - 1.25, y - half), point(x + 1.25, y + half)),
        0.0,
        color,
    )
}

fn paint_glyph(ui: &Ui, rect: Rect, glyph: Glyph, color: Color32) {
    let c = rect.center();
    let half = 5.5;
    let painter = ui.painter();
    match glyph {
        Glyph::Play => {
            painter.add(triangle(color, c.x + 5.0, c.y, half, 1.0));
        }
        Glyph::Pause => {
            painter.add(bar(color, c.x - 3.5, c.y, half));
            painter.add(bar(color, c.x + 3.5, c.y, half));
        }
        Glyph::Rewind => {
            painter.add(triangle(color, c.x - 2.0, c.y, half * 0.8, -1.0));
            painter.add(triangle(color, c.x + 6.5, c.y, half * 0.8, -1.0));
        }
        Glyph::SkipBack => {
            painter.add(bar(color, c.x - 6.5, c.y, half));
            painter.add(triangle(color, c.x - 5.0, c.y, half, -1.0));
        }
        Glyph::SkipForward => {
            painter.add(triangle(color, c.x + 5.0, c.y, half, 1.0));
            painter.add(bar(color, c.x + 6.5, c.y, half));
        }
    }
}

/// One icon button; true when it was clicked.
fn icon_button(ui: &mut Ui, tokens: &ThemeTokens, label: &str, glyph: Glyph) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(32.0, 28.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let response = response.on_hover_text(label);
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            tokens.pressed
        } else if response.hovered() {
            tokens.hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(rect, f32::from(tokens.radius), fill);
        paint_glyph(ui, rect, glyph, tokens.text);
    }
    response.clicked()
}

/// A speed button with the text `label`; true when it was clicked.
fn speed_button(ui: &mut Ui, tokens: &ThemeTokens, label: &str, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(36.0, 28.0), Sense::click());
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, label.to_owned()));
    let response = response.on_hover_text(speed_title());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            tokens.pressed
        } else if response.hovered() {
            tokens.hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(rect, f32::from(tokens.radius), fill);
        let color = if selected { tokens.accent } else { tokens.text };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.0),
            color,
        );
    }
    response.clicked()
}

/// The position slider: click or drag to go to a time.
fn slider(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    width: f32,
    time: f32,
    total: f32,
    out: &mut Vec<Clicked>,
) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::slider(true, f64::from(time), position()));
    let track = Rect::from_center_size(rect.center(), egui::vec2(rect.width() - 14.0, 4.0));
    let fraction = if total > 0.0 {
        (time / total).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let knob = point(track.min.x + track.width() * fraction, track.center().y);
    let painter = ui.painter();
    painter.rect_filled(track, 2.0, tokens.border);
    painter.rect_filled(
        Rect::from_min_max(track.min, point(knob.x, track.max.y)),
        2.0,
        tokens.accent,
    );
    painter.circle_filled(knob, 6.0, tokens.accent);
    if response.dragged() || response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let to = ((pos.x - track.min.x) / track.width().max(1.0)).clamp(0.0, 1.0) * total;
            let mut args = Map::new();
            args.insert(
                "time".to_owned(),
                Value::from((f64::from(to) * 1000.0).round() / 1000.0),
            );
            push(out, ids::REPLAY_SEEK, Value::Object(args));
        }
    }
}

/// Draw the bar in `rect` (as tall as [`height`]).
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    session: &Session,
    tokens: &ThemeTokens,
    out: &mut Vec<Clicked>,
) {
    let Some(replay) = session.replay() else {
        return;
    };
    ui.painter().rect_filled(rect, 0.0, tokens.ribbon_bg);
    ui.painter().hline(
        rect.x_range(),
        rect.max.y - 0.5,
        egui::Stroke::new(1.0, tokens.border),
    );
    if !session.find().open && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        push(out, ids::REPLAY_CLOSE, Value::Null);
    }
    let (time, total, playing) = (replay.time(), replay.total(), replay.playing());
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            if icon_button(ui, tokens, &rewind(), Glyph::Rewind) {
                push(out, ids::REPLAY_REWIND, Value::Null);
            }
            if icon_button(ui, tokens, &skip_back(), Glyph::SkipBack) {
                push(out, ids::REPLAY_SKIP_BACK, Value::Null);
            }
            let (label, glyph, command) = if playing {
                (pause(), Glyph::Pause, ids::REPLAY_PAUSE)
            } else {
                (play(), Glyph::Play, ids::REPLAY_PLAY)
            };
            if icon_button(ui, tokens, &label, glyph) {
                push(out, command, Value::Null);
            }
            if icon_button(ui, tokens, &skip_forward(), Glyph::SkipForward) {
                push(out, ids::REPLAY_SKIP_FORWARD, Value::Null);
            }
            ui.add_space(8.0);
            let width = (rect.width() - 500.0).clamp(80.0, 560.0);
            slider(ui, tokens, width, time, total, out);
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(format!("{} / {}", clock_text(time), clock_text(total)))
                    .size(13.0)
                    .color(tokens.text_muted),
            );
            ui.add_space(8.0);
            for speed in notecraft_canvas::ink::replay::SPEEDS {
                let selected = (replay.speed() - speed).abs() < 1e-3;
                if speed_button(ui, tokens, &speed_label(speed), selected) {
                    let mut args = Map::new();
                    args.insert("speed".to_owned(), Value::from(f64::from(speed)));
                    push(out, ids::REPLAY_SPEED, Value::Object(args));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(10.0);
                if ui.button(close()).clicked() {
                    push(out, ids::REPLAY_CLOSE, Value::Null);
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_minutes_and_seconds() {
        assert_eq!(clock_text(0.0), "0:00");
        assert_eq!(clock_text(9.9), "0:09");
        assert_eq!(clock_text(65.0), "1:05");
        assert_eq!(clock_text(f32::NAN), "0:00");
        assert_eq!(clock_text(-4.0), "0:00");
        assert!(clock_text(3600.0).is_ascii());
    }

    #[test]
    fn a_bar_with_no_replay_takes_no_room() {
        assert_eq!(height(&Session::new()), 0.0);
    }
}
