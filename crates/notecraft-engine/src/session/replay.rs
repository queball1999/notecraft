//! Ink Replay in the session (PR 3.2): the replay state and the strokes to draw at its time.

use notecraft_canvas::ink::replay::{clamp_speed, ReplayPlan};
use notecraft_core::Stroke;

use super::Session;
use crate::replay::Replay;

impl Session {
    /// The replay of the page shown now, if one is running. A replay of another page is not
    /// shown (the page changed since it started); [`Session::end_stale_replay`] drops it.
    pub fn replay(&self) -> Option<&Replay> {
        let replay = self.ink.replay.as_ref()?;
        (self.selection.page.as_deref() == Some(replay.page())).then_some(replay)
    }

    /// Start a replay of the page shown now from the first stroke, playing. Returns false,
    /// changing nothing, when there is no page or it has no ink.
    pub fn replay_start(&mut self) -> bool {
        self.replay_start_from(None)
    }

    /// [`Session::replay_start`] from the stroke `from` (its id): the strokes before it are
    /// already drawn, and the replay begins as that stroke starts. An id the page does not
    /// have starts at the first stroke.
    pub fn replay_start_from(&mut self, from: Option<&str>) -> bool {
        let Some(page) = self.selection.page.clone() else {
            return false;
        };
        let Some(layer) = self.ink.layer(&page).filter(|layer| !layer.is_empty()) else {
            return false;
        };
        let mut replay = Replay::new(&page, ReplayPlan::for_layer(layer), self.ink.replay_speed);
        if let Some(start) = from.and_then(|id| replay.plan.start_of(id)) {
            replay.seek(start);
        }
        self.ink.replay = Some(replay);
        self.mark_changed();
        true
    }

    /// End the replay, if one is running.
    pub fn replay_close(&mut self) {
        if self.ink.replay.take().is_some() {
            self.mark_changed();
        }
    }

    /// Drop a replay that belongs to a page no longer shown. The front end calls it once a
    /// frame, so leaving a page ends its replay.
    pub fn end_stale_replay(&mut self) {
        let stale = self
            .ink
            .replay
            .as_ref()
            .is_some_and(|replay| self.selection.page.as_deref() != Some(replay.page()));
        if stale {
            self.replay_close();
        }
    }

    /// Change the running replay; true when there is one and `change` altered it.
    pub(crate) fn replay_edit(&mut self, change: impl FnOnce(&mut Replay)) -> bool {
        if self.replay().is_none() {
            return false;
        }
        let Some(replay) = self.ink.replay.as_mut() else {
            return false;
        };
        let before = (replay.time, replay.playing, replay.speed);
        change(replay);
        if (replay.time, replay.playing, replay.speed) != before {
            self.mark_changed();
        }
        true
    }

    /// Let `seconds` of time pass (the front end passes the time of a frame, kept short so a
    /// stalled frame does not skip a stroke). A playing replay moves forward and pauses at the
    /// end; a paused one stays. Returns whether the replay is still playing (the front end
    /// keeps asking for frames while it is).
    pub fn replay_advance(&mut self, seconds: f32) -> bool {
        let step = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        self.replay_edit(|replay| {
            if replay.playing {
                replay.seek(replay.time + step * replay.speed);
                if replay.at_end() {
                    replay.playing = false;
                }
            }
        });
        self.replay().is_some_and(Replay::playing)
    }

    /// Set how fast the replay runs (and how fast the next one starts): 1 is the drawing
    /// speed, 2 twice as fast. Kept between 0.25 and 8. Returns the speed in force.
    pub fn replay_set_speed(&mut self, speed: f32) -> f32 {
        let speed = clamp_speed(speed);
        self.ink.replay_speed = speed;
        self.replay_edit(|replay| replay.speed = speed);
        speed
    }

    /// The strokes to draw now for the running replay: those begun, each cut to the part
    /// drawn so far, in paint order. `None` when no replay is running (draw the page's own
    /// ink then).
    pub fn replay_strokes(&self) -> Option<Vec<Stroke>> {
        let replay = self.replay()?;
        match self.ink.layer(replay.page()) {
            Some(layer) => Some(replay.plan().visible(layer, replay.time())),
            None => Some(Vec::new()),
        }
    }
}
