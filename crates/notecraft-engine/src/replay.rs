//! Ink Replay state (PR 3.2, docs/architecture.md section 10.6): the schedule of a page's
//! strokes, how far the replay has got, and whether it is playing.
//!
//! The engine owns what is being replayed and the time; the front end only draws
//! [`Session::replay_strokes`](crate::Session::replay_strokes) and tells the session how much
//! time passed ([`Session::replay_advance`](crate::Session::replay_advance)). Replay changes
//! nothing on the page and is never saved or undone.

use std::sync::Arc;

use notecraft_canvas::ink::replay::{clamp_speed, ReplayPlan};

/// A replay in progress for one page.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub(crate) page: String,
    pub(crate) plan: Arc<ReplayPlan>,
    pub(crate) time: f32,
    pub(crate) playing: bool,
    /// How fast time runs: 1 is the drawing speed of the plan.
    pub(crate) speed: f32,
}

impl Replay {
    pub(crate) fn new(page: &str, plan: ReplayPlan, speed: f32) -> Self {
        Self {
            page: page.to_owned(),
            plan: Arc::new(plan),
            time: 0.0,
            playing: true,
            speed: clamp_speed(speed),
        }
    }

    /// The page being replayed.
    pub fn page(&self) -> &str {
        &self.page
    }

    /// The schedule of the strokes.
    pub fn plan(&self) -> &ReplayPlan {
        &self.plan
    }

    /// Seconds played so far.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Seconds in the whole replay.
    pub fn total(&self) -> f32 {
        self.plan.total()
    }

    /// Whether time is running.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// How fast time runs, times the drawing speed (1 is normal).
    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Whether every stroke is drawn.
    pub fn at_end(&self) -> bool {
        self.time >= self.total()
    }

    /// Set the time, within the replay. A time that is not a number is the start.
    pub(crate) fn seek(&mut self, time: f32) {
        self.time = if time.is_finite() {
            time.clamp(0.0, self.total())
        } else {
            0.0
        };
    }
}
