//! Touch on the canvas (PR 3.10): turns egui's `Event::Touch` into the core gesture
//! recognizer's input, applies the gestures it finds (pan, pinch zoom, ruler twist), and tells
//! the ink capture which touches count.
//!
//! What each OS gives us, through winit 0.30 and egui 0.36 (this is what the events carry, not
//! a guess from the OS name):
//! - Windows: pen and touch arrive as touch events. The pen carries a force; a finger often
//!   carries none. A hovering pen arrives as a plain mouse move, so "pen in range" is not
//!   seen; pen down plus the grace period of `notecraft_core::touch::PALM_GRACE_SECS` is all
//!   palm rejection has.
//! - macOS: there is no touch screen; a trackpad pinch arrives as `Event::Zoom`, which the
//!   canvas already handles, and a pen tablet arrives as a mouse with no pressure.
//! - Linux (X11 and Wayland): touch events without a force. A stylus is a mouse or a touch
//!   depending on the driver, with no pressure and no hover range.
//! - No platform reports a contact size through winit 0.30, so the palm size check in core is
//!   ready but not fed.
//!
//! The pre-pass runs once per frame before the page is laid out, so the pan and zoom it asks
//! for take effect in the same frame.

use egui::{Pos2, Rect};
use notecraft_core::{Gesture, PointerPhase, TouchEvent, TouchInput, TouchRole, Vec2 as CoreVec2};

/// Touch events read from one frame, at most.
const MAX_TOUCH_EVENTS: usize = 4096;
/// Touches remembered at once.
const MAX_TRACKED: usize = 64;

/// What one touch event turned out to be, in the order the frame's touch events arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EventRole {
    pub role: TouchRole,
    /// Fingers that count and were down after this event.
    pub fingers: usize,
}

impl EventRole {
    /// An event nothing was decided about (outside the canvas, or a test): it counts.
    pub(crate) const PASS: Self = Self {
        role: TouchRole::Finger,
        fingers: 0,
    };
}

/// What the ink capture needs to know about this frame's touches.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TouchGate<'a> {
    /// Draw with Touch is on: a finger draws.
    pub draw_with_touch: bool,
    /// One entry per `Event::Touch` of the frame, in order.
    pub roles: &'a [EventRole],
}

impl TouchGate<'_> {
    /// A gate that lets every touch through (the behavior before touch handling).
    #[cfg(test)]
    pub(crate) const fn open() -> TouchGate<'static> {
        TouchGate {
            draw_with_touch: true,
            roles: &[],
        }
    }

    pub(crate) fn role(&self, ordinal: usize) -> EventRole {
        self.roles.get(ordinal).copied().unwrap_or(EventRole::PASS)
    }
}

/// The result of this frame's pre-pass.
#[derive(Debug, Default)]
pub(crate) struct TouchFrame {
    pub roles: Vec<EventRole>,
    /// Pan, zoom, and twist gestures to apply.
    pub gestures: Vec<Gesture>,
}

impl TouchFrame {
    /// The twist of this frame: its center and the radians turned.
    pub(crate) fn twist(&self) -> Option<(Pos2, f32)> {
        let mut total = 0.0;
        let mut at = None;
        for gesture in &self.gestures {
            if let Gesture::Twist { radians, center } = gesture {
                total += radians;
                at = Some(Pos2::new(center.x, center.y));
            }
        }
        at.map(|at| (at, total))
    }
}

/// Touch state kept between frames.
#[derive(Debug, Default)]
pub(crate) struct TouchUi {
    input: TouchInput,
    /// Ids of touches that landed inside the canvas and are still down.
    inside: Vec<u64>,
    /// Ids of fingers that are down and ignored (a palm).
    rejected: Vec<u64>,
    one_finger_pans: bool,
    lone_claimed: bool,
}

fn phase(phase: egui::TouchPhase) -> PointerPhase {
    match phase {
        egui::TouchPhase::Start => PointerPhase::Down,
        egui::TouchPhase::Move => PointerPhase::Move,
        egui::TouchPhase::End => PointerPhase::Up,
        egui::TouchPhase::Cancel => PointerPhase::Cancel,
    }
}

fn core(pos: Pos2) -> CoreVec2 {
    CoreVec2::new(pos.x, pos.y)
}

impl TouchUi {
    /// Read this frame's touch events. `claim` says whether a finger landing at a screen
    /// point is handled as a pointer (on the ruler); `twist_at` whether a two-finger twist
    /// there turns the ruler.
    pub(crate) fn begin_frame(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        draw_with_touch: bool,
        claim: impl Fn(Pos2) -> bool,
        twist_at: impl Fn(Pos2) -> bool,
    ) -> TouchFrame {
        let (events, now) = ui.input(|input| {
            let touches: Vec<egui::Event> = input
                .events
                .iter()
                .filter(|e| matches!(e, egui::Event::Touch { .. }))
                .take(MAX_TOUCH_EVENTS)
                .cloned()
                .collect();
            (touches, input.time)
        });
        self.one_finger_pans = !draw_with_touch;
        self.input
            .recognizer_mut()
            .set_one_finger_pans(!draw_with_touch);
        let mut frame = TouchFrame::default();
        for event in &events {
            let egui::Event::Touch {
                id,
                phase: p,
                pos,
                force,
                ..
            } = *event
            else {
                continue;
            };
            let id = id.0;
            let tracked = self.inside.contains(&id);
            if p == egui::TouchPhase::Start && rect.contains(pos) && !tracked {
                if self.inside.len() >= MAX_TRACKED {
                    self.inside.clear();
                }
                self.inside.push(id);
            } else if !tracked {
                frame.roles.push(EventRole::PASS);
                continue;
            }
            let ended = matches!(p, egui::TouchPhase::End | egui::TouchPhase::Cancel);
            if ended {
                self.inside.retain(|other| *other != id);
            }
            let mut touch = TouchEvent::finger(id, phase(p), core(pos), now);
            touch.force = force;
            touch.claimed = p == egui::TouchPhase::Start && force.is_none() && claim(pos);
            if p == egui::TouchPhase::Start && force.is_none() {
                let recognizer = self.input.recognizer();
                if let (Some(center), 1) = (recognizer.center(), recognizer.finger_count()) {
                    let both = Pos2::new((center.x + pos.x) / 2.0, (center.y + pos.y) / 2.0);
                    self.input.recognizer_mut().set_twist_wanted(twist_at(both));
                }
            }
            let fed = self.input.feed(&touch);
            if fed.role == TouchRole::Rejected {
                if ended {
                    self.rejected.retain(|other| *other != id);
                } else if !self.rejected.contains(&id) && self.rejected.len() < MAX_TRACKED {
                    self.rejected.push(id);
                }
            }
            if fed.role == TouchRole::Finger && p == egui::TouchPhase::Start {
                self.lone_claimed = touch.claimed;
            }
            frame.roles.push(EventRole {
                role: fed.role,
                fingers: fed.fingers,
            });
            frame.gestures.extend(fed.gestures);
        }
        frame
    }

    /// Whether the touches down now keep the canvas's other pointer handlers (text selection,
    /// shapes, the rubber band) quiet: two or more fingers, a palm, or one finger that pans
    /// (Draw with Touch off) and is not on the ruler. A tap still works: the finger has
    /// lifted by the time its click is read.
    pub(crate) fn busy(&self) -> bool {
        let fingers = self.input.recognizer().finger_count();
        fingers >= 2
            || !self.rejected.is_empty()
            || (fingers == 1 && self.one_finger_pans && !self.lone_claimed)
    }
}
