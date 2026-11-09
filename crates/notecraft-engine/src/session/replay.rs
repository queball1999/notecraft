//! Ink Replay in the session (PR 3.2): the replay state and the strokes to draw at its time.

use notecraft_canvas::ink::replay::ReplayPlan;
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
        let Some(page) = self.selection.page.clone() else {
            return false;
        };
        let Some(layer) = self.ink.layer(&page).filter(|layer| !layer.is_empty()) else {
            return false;
        };
        let replay = Replay::new(&page, ReplayPlan::for_layer(layer));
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
        let before = (replay.time, replay.playing);
        change(replay);
        if (replay.time, replay.playing) != before {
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
                replay.seek(replay.time + step);
                if replay.at_end() {
                    replay.playing = false;
                }
            }
        });
        self.replay().is_some_and(Replay::playing)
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
