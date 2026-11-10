//! Touch gestures and palm rejection (PR 3.10), pure and deterministic: the front end feeds
//! timestamped touch events and reads back gestures. Nothing here reads a clock or a UI type.
//!
//! Positions are screen points, the unit the front end uses. Times are seconds from any
//! fixed origin; only differences matter.
//!
//! What it recognizes: a tap, a one-finger drag (a pan, only when the front end turns that on,
//! which it does while Draw with Touch is off), and for two fingers a pan of the midpoint, a
//! pinch zoom about the midpoint, and a twist. A twist only counts when the front end says one
//! is wanted (the ruler is under the fingers); the gesture then locks to the twist or to
//! pan and zoom after a small amount of movement so the two do not fight.
//!
//! Palm rejection is in [`PalmGuard`] and [`TouchInput`]: while a pen is down, touch is
//! ignored, and for [`PALM_GRACE_SECS`] after it lifts; a contact larger than
//! [`PALM_RADIUS`] is a palm.

use crate::geometry::Vec2;
use crate::input::PointerPhase;

/// How long touch stays ignored after the pen lifts or leaves range, in seconds. A resting
/// palm usually lands a moment before the pen tip and lifts a moment after; half a second
/// covers that without making touch feel dead between strokes.
pub const PALM_GRACE_SECS: f64 = 0.5;
/// A touch contact whose radius is more than this many points is a palm (about 8 mm, so a
/// contact wider than about 16 mm). Only used where the platform reports a contact size.
pub const PALM_RADIUS: f32 = 30.0;
/// A finger must move more than this many points before a tap becomes a drag.
pub const TOUCH_SLOP: f32 = 8.0;
/// A touch that lasts longer than this many seconds is not a tap.
pub const TAP_MAX_SECS: f64 = 0.3;
/// A two-finger gesture that turns more than this many radians (about 6 degrees) locks to a
/// twist, when a twist is wanted.
pub const TWIST_LOCK_RADIANS: f32 = 0.1;
/// A two-finger gesture that changes the finger distance by more than this factor (8 percent)
/// before it twists locks to pan and zoom.
pub const ZOOM_LOCK_RATIO: f32 = 1.08;
/// A two-finger gesture whose midpoint travels more than this many points before it twists
/// locks to pan and zoom.
pub const PAN_LOCK_DISTANCE: f32 = 16.0;
/// Fingers tracked at once; more are ignored.
const MAX_FINGERS: usize = 10;
/// Ignored touch ids remembered at once.
const MAX_IGNORED: usize = 32;
/// Changes smaller than this are not reported.
const EPSILON: f32 = 1e-4;

/// One touch event from the front end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchEvent {
    /// Stable from the finger landing to its lifting.
    pub id: u64,
    /// `Down` (landed), `Move`, `Up` (lifted), or `Cancel`.
    pub phase: PointerPhase,
    pub pos: Vec2,
    pub time: f64,
    /// The pressure the device reports. A touch with a pressure is a pen (see
    /// [`TouchEvent::is_pen`]).
    pub force: Option<f32>,
    /// The radius of the contact area in points, if the platform reports one.
    pub contact_radius: Option<f32>,
    /// The front end handles this finger itself, as a pointer (it landed on the ruler, say).
    /// It never starts a one-finger pan or a tap, but it still counts for two-finger
    /// gestures.
    pub claimed: bool,
}

impl TouchEvent {
    /// A finger event with no pressure, no contact size, and not claimed.
    pub fn finger(id: u64, phase: PointerPhase, pos: Vec2, time: f64) -> Self {
        Self {
            id,
            phase,
            pos,
            time,
            force: None,
            contact_radius: None,
            claimed: false,
        }
    }

    /// A pen event: a touch that reports pressure. (egui and winit give a pen through the
    /// touch events with a force, and nothing separates a pen from a finger that reports a
    /// force; see build_plan/05 PR 3.10.)
    pub fn pen(id: u64, phase: PointerPhase, pos: Vec2, time: f64, force: f32) -> Self {
        Self {
            force: Some(force),
            ..Self::finger(id, phase, pos, time)
        }
    }

    /// Whether this event comes from a pen.
    pub fn is_pen(&self) -> bool {
        self.force.is_some()
    }
}

/// What a recognized gesture asks for. Positions and deltas are screen points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    /// A short touch that did not move. Reported for a finger the front end did not claim.
    Tap { pos: Vec2 },
    /// Move the view by `delta` (content follows the fingers).
    Pan { delta: Vec2 },
    /// Zoom by `factor` (1 is no change) about `center`.
    Zoom { factor: f32, center: Vec2 },
    /// Turn by `radians` (positive is clockwise on screen, y down) about `center`.
    Twist { radians: f32, center: Vec2 },
    /// The touch in progress was dropped (a pen came down): undo nothing, stop following.
    Cancel,
}

/// How a two-finger gesture treats twist and zoom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lock {
    /// Waiting to see whether it is a twist or a pan and zoom. Nothing is reported yet.
    Undecided,
    /// A twist: only the twist is reported.
    Twist,
    /// Pan and zoom; a twist is not reported.
    Free,
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: u64,
    start: Vec2,
    pos: Vec2,
    start_time: f64,
    claimed: bool,
}

/// The gesture recognizer. Feed it with [`GestureRecognizer::feed`].
#[derive(Clone, Debug)]
pub struct GestureRecognizer {
    fingers: Vec<Finger>,
    one_finger_pans: bool,
    twist_wanted: bool,
    /// More than one finger was down in this touch sequence: no tap and no one-finger pan
    /// until every finger has lifted.
    multi: bool,
    /// The lone finger has moved past the slop.
    dragging: bool,
    lock: Lock,
    /// Movement held back while the lock is undecided.
    pending_pan: Vec2,
    pending_twist: f32,
    pending_zoom: f32,
    pending_center: Vec2,
    twist_total: f32,
    zoom_total: f32,
    travel: f32,
}

impl Default for GestureRecognizer {
    fn default() -> Self {
        Self {
            fingers: Vec::new(),
            one_finger_pans: false,
            twist_wanted: false,
            multi: false,
            dragging: false,
            lock: Lock::Free,
            pending_pan: Vec2::ZERO,
            pending_twist: 0.0,
            pending_zoom: 1.0,
            pending_center: Vec2::ZERO,
            twist_total: 0.0,
            zoom_total: 1.0,
            travel: 0.0,
        }
    }
}

fn mid(a: Vec2, b: Vec2) -> Vec2 {
    (a + b) / 2.0
}

fn angle(a: Vec2, b: Vec2) -> f32 {
    (b.y - a.y).atan2(b.x - a.x)
}

/// An angle difference folded into -pi to pi.
fn wrap(radians: f32) -> f32 {
    let pi = std::f32::consts::PI;
    let tau = std::f32::consts::TAU;
    let r = (radians + pi).rem_euclid(tau) - pi;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

impl GestureRecognizer {
    /// Whether a single finger that moves pans (the front end turns this on while Draw with
    /// Touch is off). Read at each move, so a change takes effect at once.
    pub fn set_one_finger_pans(&mut self, on: bool) {
        self.one_finger_pans = on;
    }

    /// Whether a two-finger twist is wanted (the ruler is under the fingers). Read while a
    /// two-finger gesture is still undecided.
    pub fn set_twist_wanted(&mut self, wanted: bool) {
        self.twist_wanted = wanted;
    }

    /// Fingers down now.
    pub fn finger_count(&self) -> usize {
        self.fingers.len()
    }

    /// The midpoint of the first two fingers, or the lone finger, if any are down.
    pub fn center(&self) -> Option<Vec2> {
        match self.fingers.as_slice() {
            [] => None,
            [one] => Some(one.pos),
            [a, b, ..] => Some(mid(a.pos, b.pos)),
        }
    }

    /// Whether the touches down now are a gesture that moves the view: two or more fingers,
    /// or one finger dragging as a pan. The front end keeps other drag handlers (text
    /// selection, rubber band) quiet while this is true.
    pub fn is_gesturing(&self) -> bool {
        self.fingers.len() >= 2 || (self.dragging && self.one_finger_pans)
    }

    /// Drop every finger without reporting a tap. Returns whether any was down.
    pub fn cancel_all(&mut self) -> bool {
        let any = !self.fingers.is_empty();
        self.fingers.clear();
        self.reset_sequence();
        any
    }

    fn reset_sequence(&mut self) {
        self.multi = false;
        self.dragging = false;
        self.lock = Lock::Free;
        self.clear_pending();
    }

    fn clear_pending(&mut self) {
        self.pending_pan = Vec2::ZERO;
        self.pending_twist = 0.0;
        self.pending_zoom = 1.0;
        self.pending_center = Vec2::ZERO;
        self.twist_total = 0.0;
        self.zoom_total = 1.0;
        self.travel = 0.0;
    }

    /// Feed one finger event; returns the gestures it completes, in order.
    pub fn feed(&mut self, event: &TouchEvent) -> Vec<Gesture> {
        let mut out = Vec::new();
        if !event.pos.is_finite() || !event.time.is_finite() {
            return out;
        }
        match event.phase {
            PointerPhase::Down => self.down(event),
            PointerPhase::Move => self.moved(event, &mut out),
            PointerPhase::Up => self.lifted(event, true, &mut out),
            PointerPhase::Cancel => self.lifted(event, false, &mut out),
        }
        out
    }

    fn down(&mut self, event: &TouchEvent) {
        if self.fingers.iter().any(|f| f.id == event.id) || self.fingers.len() >= MAX_FINGERS {
            return;
        }
        self.fingers.push(Finger {
            id: event.id,
            start: event.pos,
            pos: event.pos,
            start_time: event.time,
            claimed: event.claimed,
        });
        if self.fingers.len() == 2 {
            // A second finger ends any one-finger drag and starts a two-finger gesture.
            self.multi = true;
            self.dragging = false;
            self.clear_pending();
            self.lock = if self.twist_wanted {
                Lock::Undecided
            } else {
                Lock::Free
            };
        } else if self.fingers.len() > 2 {
            self.multi = true;
        }
    }

    fn moved(&mut self, event: &TouchEvent, out: &mut Vec<Gesture>) {
        let Some(index) = self.fingers.iter().position(|f| f.id == event.id) else {
            return;
        };
        if self.fingers.len() == 1 {
            self.move_alone(event.pos, out);
            return;
        }
        if index >= 2 {
            if let Some(f) = self.fingers.get_mut(index) {
                f.pos = event.pos;
            }
            return;
        }
        let (a0, b0) = match (self.fingers.first(), self.fingers.get(1)) {
            (Some(a), Some(b)) => (a.pos, b.pos),
            _ => return,
        };
        if let Some(f) = self.fingers.get_mut(index) {
            f.pos = event.pos;
        }
        let (a1, b1) = match (self.fingers.first(), self.fingers.get(1)) {
            (Some(a), Some(b)) => (a.pos, b.pos),
            _ => return,
        };
        self.move_pair((a0, b0), (a1, b1), out);
    }

    fn move_alone(&mut self, pos: Vec2, out: &mut Vec<Gesture>) {
        let Some(finger) = self.fingers.first_mut() else {
            return;
        };
        let before = finger.pos;
        finger.pos = pos;
        let (start, claimed) = (finger.start, finger.claimed);
        if self.multi || claimed {
            return;
        }
        if !self.dragging {
            if pos.distance(start) <= TOUCH_SLOP {
                return;
            }
            self.dragging = true;
            // The pan starts at the finger's first position, so the content does not jump.
            if self.one_finger_pans {
                out.push(Gesture::Pan { delta: pos - start });
            }
            return;
        }
        let delta = pos - before;
        if self.one_finger_pans && delta.length() > EPSILON {
            out.push(Gesture::Pan { delta });
        }
    }

    fn move_pair(&mut self, old: (Vec2, Vec2), new: (Vec2, Vec2), out: &mut Vec<Gesture>) {
        let center = mid(new.0, new.1);
        let pan = center - mid(old.0, old.1);
        let (d0, d1) = (old.0.distance(old.1), new.0.distance(new.1));
        let ratio = if d0 > EPSILON && d1.is_finite() {
            d1 / d0
        } else {
            1.0
        };
        let twist = wrap(angle(new.0, new.1) - angle(old.0, old.1));
        if self.lock == Lock::Undecided {
            self.pending_pan = self.pending_pan + pan;
            self.pending_twist += twist;
            self.pending_zoom *= ratio;
            self.pending_center = center;
            self.twist_total += twist;
            self.zoom_total *= ratio;
            self.travel += pan.length();
            if self.twist_total.abs() > TWIST_LOCK_RADIANS {
                self.lock = Lock::Twist;
                let radians = std::mem::take(&mut self.pending_twist);
                self.clear_pending();
                push_twist(out, radians, center);
            } else if self.zoom_total > ZOOM_LOCK_RATIO
                || self.zoom_total < 1.0 / ZOOM_LOCK_RATIO
                || self.travel > PAN_LOCK_DISTANCE
            {
                self.lock = Lock::Free;
                let (pan, zoom) = (self.pending_pan, self.pending_zoom);
                self.clear_pending();
                push_pan(out, pan);
                push_zoom(out, zoom, center);
            }
            return;
        }
        if self.lock == Lock::Twist {
            push_twist(out, twist, center);
        } else {
            push_pan(out, pan);
            push_zoom(out, ratio, center);
        }
    }

    fn lifted(&mut self, event: &TouchEvent, ended: bool, out: &mut Vec<Gesture>) {
        let Some(index) = self.fingers.iter().position(|f| f.id == event.id) else {
            return;
        };
        let finger = self.fingers.remove(index);
        if self.fingers.is_empty() {
            let still = event.pos.distance(finger.start) <= TOUCH_SLOP;
            let quick = event.time - finger.start_time <= TAP_MAX_SECS;
            if ended && !self.multi && !self.dragging && !finger.claimed && still && quick {
                out.push(Gesture::Tap { pos: event.pos });
            }
            self.reset_sequence();
        } else if self.fingers.len() == 1 {
            // Back to one finger after a two-finger gesture: it neither pans nor taps.
            self.dragging = false;
            self.clear_pending();
        }
    }
}

fn push_pan(out: &mut Vec<Gesture>, delta: Vec2) {
    if delta.is_finite() && delta.length() > EPSILON {
        out.push(Gesture::Pan { delta });
    }
}

fn push_zoom(out: &mut Vec<Gesture>, factor: f32, center: Vec2) {
    if factor.is_finite() && factor > 0.0 && (factor - 1.0).abs() > EPSILON {
        out.push(Gesture::Zoom { factor, center });
    }
}

fn push_twist(out: &mut Vec<Gesture>, radians: f32, center: Vec2) {
    if radians.is_finite() && radians.abs() > EPSILON {
        out.push(Gesture::Twist { radians, center });
    }
}

/// Tracks the pen so touch can be ignored while it is down or just lifted.
#[derive(Clone, Copy, Debug, Default)]
pub struct PalmGuard {
    down: bool,
    in_range: bool,
    left_at: Option<f64>,
}

impl PalmGuard {
    /// A pen event: the pen tip touched, moved while down, lifted, or was canceled.
    pub fn pen_event(&mut self, phase: PointerPhase, time: f64) {
        match phase {
            PointerPhase::Down | PointerPhase::Move => self.down = true,
            PointerPhase::Up | PointerPhase::Cancel => {
                if self.down {
                    self.left_at = Some(time);
                }
                self.down = false;
            }
        }
    }

    /// The platform says the pen came into or left hover range. No OS reaches egui with
    /// this today (see build_plan/05 PR 3.10), so the front end does not call it yet; the
    /// guard is ready for it.
    pub fn set_in_range(&mut self, in_range: bool, time: f64) {
        if self.in_range && !in_range {
            self.left_at = Some(time);
        }
        self.in_range = in_range;
    }

    /// Whether the pen is down or in range now.
    pub fn pen_active(&self) -> bool {
        self.down || self.in_range
    }

    /// Whether a touch that lands at `time` is ignored: the pen is down or in range, or it
    /// lifted less than [`PALM_GRACE_SECS`] ago.
    pub fn blocks(&self, time: f64) -> bool {
        self.pen_active() || self.left_at.is_some_and(|at| time - at < PALM_GRACE_SECS)
    }
}

/// What kind of event an input was, after palm rejection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchRole {
    /// A pen event.
    Pen,
    /// A finger that counts.
    Finger,
    /// A finger that is ignored: a palm, or a touch while the pen is down or just lifted.
    /// The front end must not draw with it or pan with it.
    Rejected,
}

/// The result of feeding one event to [`TouchInput`].
#[derive(Clone, Debug, PartialEq)]
pub struct Fed {
    pub role: TouchRole,
    /// Fingers that count and are down after this event.
    pub fingers: usize,
    pub gestures: Vec<Gesture>,
}

/// Palm rejection and the gesture recognizer together: the one object the front end feeds.
#[derive(Clone, Debug, Default)]
pub struct TouchInput {
    guard: PalmGuard,
    recognizer: GestureRecognizer,
    /// Ids of touches ignored for as long as they are down.
    ignored: Vec<u64>,
}

impl TouchInput {
    pub fn recognizer_mut(&mut self) -> &mut GestureRecognizer {
        &mut self.recognizer
    }

    pub fn recognizer(&self) -> &GestureRecognizer {
        &self.recognizer
    }

    pub fn guard_mut(&mut self) -> &mut PalmGuard {
        &mut self.guard
    }

    /// Whether touch that lands at `time` would be ignored.
    pub fn blocks(&self, time: f64) -> bool {
        self.guard.blocks(time)
    }

    /// Feed one touch event (finger or pen).
    pub fn feed(&mut self, event: &TouchEvent) -> Fed {
        if event.is_pen() {
            let was_active = self.guard.pen_active();
            self.guard.pen_event(event.phase, event.time);
            let mut gestures = Vec::new();
            if !was_active && self.guard.pen_active() {
                // The pen came down: fingers that are down are a palm. Stop following them.
                let ids: Vec<u64> = self.recognizer.fingers.iter().map(|f| f.id).collect();
                if self.recognizer.cancel_all() {
                    gestures.push(Gesture::Cancel);
                }
                for id in ids {
                    self.ignore(id);
                }
            }
            return Fed {
                role: TouchRole::Pen,
                fingers: self.recognizer.finger_count(),
                gestures,
            };
        }
        let ended = matches!(event.phase, PointerPhase::Up | PointerPhase::Cancel);
        if let Some(at) = self.ignored.iter().position(|id| *id == event.id) {
            if ended {
                self.ignored.remove(at);
            }
            return self.rejected();
        }
        if event.phase == PointerPhase::Down {
            let palm = event.contact_radius.is_some_and(|r| r > PALM_RADIUS);
            if palm || self.guard.blocks(event.time) {
                self.ignore(event.id);
                return self.rejected();
            }
        }
        let gestures = self.recognizer.feed(event);
        Fed {
            role: TouchRole::Finger,
            fingers: self.recognizer.finger_count(),
            gestures,
        }
    }

    fn ignore(&mut self, id: u64) {
        if self.ignored.len() >= MAX_IGNORED {
            self.ignored.remove(0);
        }
        self.ignored.push(id);
    }

    fn rejected(&self) -> Fed {
        Fed {
            role: TouchRole::Rejected,
            fingers: self.recognizer.finger_count(),
            gestures: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PointerPhase::{Cancel, Down, Move, Up};

    fn v(x: f32, y: f32) -> Vec2 {
        Vec2::new(x, y)
    }

    fn f(id: u64, phase: PointerPhase, x: f32, y: f32, t: f64) -> TouchEvent {
        TouchEvent::finger(id, phase, v(x, y), t)
    }

    fn run(rec: &mut GestureRecognizer, events: &[TouchEvent]) -> Vec<Gesture> {
        events.iter().flat_map(|e| rec.feed(e)).collect()
    }

    fn pan_sum(gestures: &[Gesture]) -> Vec2 {
        gestures.iter().fold(Vec2::ZERO, |acc, g| match g {
            Gesture::Pan { delta } => acc + *delta,
            _ => acc,
        })
    }

    fn zoom_product(gestures: &[Gesture]) -> f32 {
        gestures.iter().fold(1.0, |acc, g| match g {
            Gesture::Zoom { factor, .. } => acc * factor,
            _ => acc,
        })
    }

    fn twist_sum(gestures: &[Gesture]) -> f32 {
        gestures.iter().fold(0.0, |acc, g| match g {
            Gesture::Twist { radians, .. } => acc + radians,
            _ => acc,
        })
    }

    #[test]
    fn a_quick_still_touch_is_a_tap() {
        let mut rec = GestureRecognizer::default();
        let out = run(
            &mut rec,
            &[f(1, Down, 50.0, 60.0, 1.0), f(1, Up, 51.0, 60.0, 1.1)],
        );
        assert_eq!(out, vec![Gesture::Tap { pos: v(51.0, 60.0) }]);
        assert_eq!(rec.finger_count(), 0);
    }

    #[test]
    fn a_slow_touch_or_a_cancel_is_not_a_tap() {
        let mut rec = GestureRecognizer::default();
        let slow = run(
            &mut rec,
            &[
                f(1, Down, 0.0, 0.0, 1.0),
                f(1, Up, 0.0, 0.0, 1.0 + TAP_MAX_SECS + 0.1),
            ],
        );
        assert!(slow.is_empty());
        let canceled = run(
            &mut rec,
            &[f(2, Down, 0.0, 0.0, 5.0), f(2, Cancel, 0.0, 0.0, 5.05)],
        );
        assert!(canceled.is_empty());
    }

    #[test]
    fn a_claimed_finger_never_taps_or_pans() {
        let mut rec = GestureRecognizer::default();
        rec.set_one_finger_pans(true);
        let mut down = f(1, Down, 0.0, 0.0, 1.0);
        down.claimed = true;
        let out = run(
            &mut rec,
            &[down, f(1, Move, 40.0, 0.0, 1.1), f(1, Up, 40.0, 0.0, 1.2)],
        );
        assert!(out.is_empty());
        let mut tap = f(2, Down, 0.0, 0.0, 2.0);
        tap.claimed = true;
        assert!(run(&mut rec, &[tap, f(2, Up, 0.0, 0.0, 2.1)]).is_empty());
    }

    #[test]
    fn one_finger_pans_only_when_asked_and_without_a_jump() {
        let drag = [
            f(1, Down, 100.0, 100.0, 0.0),
            f(1, Move, 103.0, 100.0, 0.01),
            f(1, Move, 120.0, 105.0, 0.02),
            f(1, Move, 130.0, 110.0, 0.03),
            f(1, Up, 130.0, 110.0, 0.04),
        ];
        let mut rec = GestureRecognizer::default();
        rec.set_one_finger_pans(true);
        let out = run(&mut rec, &drag);
        let total = pan_sum(&out);
        assert!((total.x - 30.0).abs() < 1e-3 && (total.y - 10.0).abs() < 1e-3);
        // Nothing before the slop is crossed, and no tap after a drag.
        assert!(out.iter().all(|g| matches!(g, Gesture::Pan { .. })));

        let mut off = GestureRecognizer::default();
        assert!(run(&mut off, &drag).is_empty());
    }

    #[test]
    fn two_fingers_pan_by_the_midpoint() {
        let mut rec = GestureRecognizer::default();
        let out = run(
            &mut rec,
            &[
                f(1, Down, 100.0, 100.0, 0.0),
                f(2, Down, 200.0, 100.0, 0.0),
                f(1, Move, 100.0, 120.0, 0.01),
                f(2, Move, 200.0, 120.0, 0.01),
                f(1, Move, 100.0, 150.0, 0.02),
                f(2, Move, 200.0, 150.0, 0.02),
            ],
        );
        let pan = pan_sum(&out);
        assert!(pan.x.abs() < 1e-3 && (pan.y - 50.0).abs() < 1e-3);
        assert!((zoom_product(&out) - 1.0).abs() < 1e-3);
        assert_eq!(twist_sum(&out), 0.0);
    }

    #[test]
    fn a_pinch_zooms_about_the_midpoint() {
        let mut rec = GestureRecognizer::default();
        let out = run(
            &mut rec,
            &[
                f(1, Down, 100.0, 100.0, 0.0),
                f(2, Down, 200.0, 100.0, 0.0),
                f(1, Move, 50.0, 100.0, 0.01),
                f(2, Move, 250.0, 100.0, 0.01),
            ],
        );
        let zooms: Vec<&Gesture> = out
            .iter()
            .filter(|g| matches!(g, Gesture::Zoom { .. }))
            .collect();
        assert!(!zooms.is_empty());
        assert!((zoom_product(&out) - 2.0).abs() < 1e-3);
        for g in zooms {
            if let Gesture::Zoom { center, .. } = g {
                assert!((center.y - 100.0).abs() < 1e-3);
            }
        }
        // Spreading is zooming in; pinching in is a factor below 1.
        let mut rec = GestureRecognizer::default();
        let out = run(
            &mut rec,
            &[
                f(1, Down, 50.0, 100.0, 0.0),
                f(2, Down, 250.0, 100.0, 0.0),
                f(1, Move, 100.0, 100.0, 0.01),
                f(2, Move, 200.0, 100.0, 0.01),
            ],
        );
        assert!(zoom_product(&out) < 1.0);
    }

    #[test]
    fn a_twist_is_ignored_unless_wanted() {
        let events = [
            f(1, Down, 100.0, 100.0, 0.0),
            f(2, Down, 200.0, 100.0, 0.0),
            f(1, Move, 110.0, 80.0, 0.01),
            f(2, Move, 190.0, 120.0, 0.01),
        ];
        let mut rec = GestureRecognizer::default();
        let out = run(&mut rec, &events);
        assert_eq!(twist_sum(&out), 0.0);
    }

    #[test]
    fn a_twist_over_the_ruler_turns_it_and_does_not_zoom_or_pan() {
        let mut rec = GestureRecognizer::default();
        rec.set_twist_wanted(true);
        // Rotate the finger pair a quarter turn about (150, 100) in small steps while the
        // distance wobbles a little.
        let mut events = vec![f(1, Down, 100.0, 100.0, 0.0), f(2, Down, 200.0, 100.0, 0.0)];
        let steps = 10;
        for i in 1..=steps {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            let t = f64::from(i) * 0.01;
            let (s, c) = a.sin_cos();
            events.push(f(1, Move, 150.0 - 50.0 * c, 100.0 - 50.0 * s, t));
            events.push(f(2, Move, 150.0 + 50.0 * c, 100.0 + 50.0 * s, t));
        }
        let out = run(&mut rec, &events);
        assert!((twist_sum(&out) - std::f32::consts::FRAC_PI_2).abs() < 0.02);
        assert_eq!(zoom_product(&out), 1.0);
        assert_eq!(pan_sum(&out), Vec2::ZERO);
    }

    #[test]
    fn a_wanted_twist_still_lets_a_plain_pinch_zoom() {
        let mut rec = GestureRecognizer::default();
        rec.set_twist_wanted(true);
        let out = run(
            &mut rec,
            &[
                f(1, Down, 100.0, 100.0, 0.0),
                f(2, Down, 200.0, 100.0, 0.0),
                f(1, Move, 90.0, 100.0, 0.01),
                f(2, Move, 210.0, 100.0, 0.01),
                f(1, Move, 60.0, 100.0, 0.02),
                f(2, Move, 240.0, 100.0, 0.02),
            ],
        );
        assert!((zoom_product(&out) - 1.8).abs() < 1e-3);
        assert_eq!(twist_sum(&out), 0.0);
    }

    #[test]
    fn a_wanted_twist_lets_a_two_finger_drag_pan() {
        let mut rec = GestureRecognizer::default();
        rec.set_twist_wanted(true);
        let mut events = vec![f(1, Down, 100.0, 100.0, 0.0), f(2, Down, 200.0, 100.0, 0.0)];
        for i in 1..=10 {
            let y = 100.0 + 10.0 * i as f32;
            let t = f64::from(i) * 0.01;
            events.push(f(1, Move, 100.0, y, t));
            events.push(f(2, Move, 200.0, y, t));
        }
        let out = run(&mut rec, &events);
        let pan = pan_sum(&out);
        assert!((pan.y - 100.0).abs() < 1e-2);
    }

    #[test]
    fn lifting_one_of_two_fingers_does_not_pan_or_tap() {
        let mut rec = GestureRecognizer::default();
        rec.set_one_finger_pans(true);
        let out = run(
            &mut rec,
            &[
                f(1, Down, 100.0, 100.0, 0.0),
                f(2, Down, 200.0, 100.0, 0.0),
                f(2, Up, 200.0, 100.0, 0.05),
                f(1, Move, 160.0, 100.0, 0.1),
                f(1, Up, 160.0, 100.0, 0.15),
            ],
        );
        assert!(out.is_empty());
        assert_eq!(rec.finger_count(), 0);
        assert!(!rec.is_gesturing());
    }

    #[test]
    fn a_third_finger_and_hostile_input_are_harmless() {
        let mut rec = GestureRecognizer::default();
        let mut events = vec![f(1, Down, 0.0, 0.0, 0.0), f(2, Down, 10.0, 0.0, 0.0)];
        for id in 3..40 {
            events.push(f(id, Down, 5.0, 5.0, 0.0));
        }
        events.push(f(1, Move, f32::NAN, 0.0, 0.1));
        events.push(f(1, Move, 0.0, 0.0, f64::INFINITY));
        events.push(f(9999, Move, 0.0, 0.0, 0.2));
        events.push(f(9999, Up, 0.0, 0.0, 0.2));
        let _ = run(&mut rec, &events);
        assert!(rec.finger_count() <= MAX_FINGERS);
        assert!(rec.cancel_all());
        assert_eq!(rec.finger_count(), 0);
    }

    #[test]
    fn the_same_events_give_the_same_gestures() {
        let events = [
            f(1, Down, 100.0, 100.0, 0.0),
            f(2, Down, 200.0, 120.0, 0.0),
            f(1, Move, 90.0, 95.0, 0.01),
            f(2, Move, 230.0, 140.0, 0.01),
            f(1, Up, 90.0, 95.0, 0.02),
        ];
        let mut a = GestureRecognizer::default();
        let mut b = GestureRecognizer::default();
        assert_eq!(run(&mut a, &events), run(&mut b, &events));
    }

    fn pen(phase: PointerPhase, t: f64) -> TouchEvent {
        TouchEvent::pen(100, phase, v(10.0, 10.0), t, 0.5)
    }

    #[test]
    fn touch_is_ignored_while_the_pen_is_down() {
        let mut input = TouchInput::default();
        input.recognizer_mut().set_one_finger_pans(true);
        assert_eq!(input.feed(&pen(Down, 1.0)).role, TouchRole::Pen);
        let palm = input.feed(&f(1, Down, 50.0, 50.0, 1.1));
        assert_eq!(palm.role, TouchRole::Rejected);
        assert_eq!(palm.fingers, 0);
        // It stays rejected for its whole life, even after the pen lifts.
        input.feed(&pen(Up, 1.2));
        let moved = input.feed(&f(1, Move, 150.0, 50.0, 3.0));
        assert_eq!(moved.role, TouchRole::Rejected);
        assert!(moved.gestures.is_empty());
        input.feed(&f(1, Up, 150.0, 50.0, 3.1));
        // A new finger long after the grace period counts.
        let later = input.feed(&f(2, Down, 50.0, 50.0, 4.0));
        assert_eq!(later.role, TouchRole::Finger);
        assert_eq!(later.fingers, 1);
    }

    #[test]
    fn touch_stays_ignored_for_the_grace_period_after_the_pen_lifts() {
        let mut input = TouchInput::default();
        input.feed(&pen(Down, 1.0));
        input.feed(&pen(Up, 2.0));
        let early = input.feed(&f(1, Down, 0.0, 0.0, 2.0 + PALM_GRACE_SECS - 0.01));
        assert_eq!(early.role, TouchRole::Rejected);
        input.feed(&f(1, Up, 0.0, 0.0, 2.4));
        let on_time = input.feed(&f(2, Down, 0.0, 0.0, 2.0 + PALM_GRACE_SECS));
        assert_eq!(on_time.role, TouchRole::Finger);
    }

    #[test]
    fn a_pen_coming_down_drops_the_fingers_already_down() {
        let mut input = TouchInput::default();
        input.recognizer_mut().set_one_finger_pans(true);
        input.feed(&f(1, Down, 0.0, 0.0, 0.0));
        input.feed(&f(2, Down, 100.0, 0.0, 0.0));
        let fed = input.feed(&pen(Down, 0.5));
        assert_eq!(fed.gestures, vec![Gesture::Cancel]);
        assert_eq!(fed.fingers, 0);
        let later = input.feed(&f(1, Move, 30.0, 0.0, 0.6));
        assert_eq!(later.role, TouchRole::Rejected);
        assert!(later.gestures.is_empty());
    }

    #[test]
    fn a_large_contact_is_a_palm() {
        let mut input = TouchInput::default();
        let mut big = f(1, Down, 0.0, 0.0, 0.0);
        big.contact_radius = Some(PALM_RADIUS + 1.0);
        assert_eq!(input.feed(&big).role, TouchRole::Rejected);
        let mut small = f(2, Down, 0.0, 0.0, 0.0);
        small.contact_radius = Some(PALM_RADIUS);
        assert_eq!(input.feed(&small).role, TouchRole::Finger);
        // A platform that reports no size is never rejected for size.
        assert_eq!(
            input.feed(&f(3, Down, 0.0, 0.0, 0.0)).role,
            TouchRole::Finger
        );
    }

    #[test]
    fn hover_range_blocks_touch_like_a_pen_down() {
        let mut guard = PalmGuard::default();
        guard.set_in_range(true, 1.0);
        assert!(guard.blocks(50.0));
        guard.set_in_range(false, 60.0);
        assert!(guard.blocks(60.0 + PALM_GRACE_SECS - 0.01));
        assert!(!guard.blocks(60.0 + PALM_GRACE_SECS));
    }

    #[test]
    fn a_pen_that_never_touched_does_not_start_a_grace_period() {
        let mut guard = PalmGuard::default();
        guard.pen_event(Up, 1.0);
        assert!(!guard.blocks(1.0));
    }
}
