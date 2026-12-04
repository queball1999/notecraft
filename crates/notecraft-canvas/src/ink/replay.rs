//! Ink Replay (PR 3.2, docs/architecture.md section 10.6): when each stroke of a page is
//! drawn again, so a view can play the page's ink back in the order it was drawn.
//!
//! Strokes already sit in drawing order (paint order is the order they were added), so the
//! file needs nothing new. A [`ReplayPlan`] gives each stroke a start time and a duration,
//! which is its length at [`SPEED`] units per second, with [`GAP`] seconds between strokes.
//! Everything is a function of the time, so a test can ask for any moment and get the same
//! answer; nothing here reads a clock or touches a UI type.

use notecraft_core::{InkPoint, Stroke};

use super::layer::InkLayer;

/// How fast a stroke is drawn, in page units per second.
pub const SPEED: f32 = 400.0;
/// The pause between one stroke and the next, in seconds.
pub const GAP: f32 = 0.25;
/// The least time a stroke takes (a dot still shows for a moment), in seconds.
pub const MIN_DURATION: f32 = 0.1;
/// The most time one stroke takes, in seconds, so one long scribble does not stall a replay.
pub const MAX_DURATION: f32 = 6.0;

/// The speeds the transport bar offers (times the drawing speed).
pub const SPEEDS: [f32; 4] = [0.5, 1.0, 2.0, 4.0];
/// The slowest speed a command may ask for.
pub const MIN_SPEED: f32 = 0.25;
/// The fastest speed a command may ask for.
pub const MAX_SPEED: f32 = 8.0;

/// `speed` kept in range; a value that is not a number is normal speed (1).
pub fn clamp_speed(speed: f32) -> f32 {
    if speed.is_finite() {
        speed.clamp(MIN_SPEED, MAX_SPEED)
    } else {
        1.0
    }
}

/// When one stroke is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplayStep {
    /// The stroke's id.
    pub id: String,
    /// Seconds from the start of the replay to the first point.
    pub start: f32,
    /// Seconds from the first point to the last.
    pub duration: f32,
}

impl ReplayStep {
    /// When the stroke is done.
    pub fn end(&self) -> f32 {
        self.start + self.duration
    }
}

/// The schedule of a page's strokes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReplayPlan {
    steps: Vec<ReplayStep>,
}

/// The length of a stroke's path, in page units.
pub fn stroke_length(stroke: &Stroke) -> f32 {
    stroke
        .points
        .windows(2)
        .map(|pair| match pair {
            [a, b] => a.pos().distance(b.pos()),
            _ => 0.0,
        })
        .sum()
}

impl ReplayPlan {
    /// The schedule for `strokes`, in the order given.
    pub fn new(strokes: &[Stroke]) -> Self {
        let mut steps = Vec::with_capacity(strokes.len());
        let mut start = 0.0_f32;
        for stroke in strokes {
            let duration = (stroke_length(stroke) / SPEED).clamp(MIN_DURATION, MAX_DURATION);
            steps.push(ReplayStep {
                id: stroke.id.clone(),
                start,
                duration,
            });
            start += duration + GAP;
        }
        Self { steps }
    }

    /// The plan for the strokes of `layer`.
    pub fn for_layer(layer: &InkLayer) -> Self {
        Self::new(layer.strokes())
    }

    pub fn steps(&self) -> &[ReplayStep] {
        &self.steps
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Seconds until the last stroke is done (0 for no strokes).
    pub fn total(&self) -> f32 {
        self.steps.last().map_or(0.0, ReplayStep::end)
    }

    /// When the stroke `id` begins, if the plan has it.
    pub fn start_of(&self, id: &str) -> Option<f32> {
        self.steps
            .iter()
            .find(|step| step.id == id)
            .map(|s| s.start)
    }

    /// How much of step `index` is drawn at `time`, from 0 (not begun) to 1 (done).
    pub fn fraction(&self, index: usize, time: f32) -> f32 {
        match self.steps.get(index) {
            Some(step) if time >= step.start => {
                ((time - step.start) / step.duration).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// The start time of the step a skip back goes to: the start of the stroke being drawn,
    /// or of the one before it when this one has just begun (under half a second).
    pub fn previous_start(&self, time: f32) -> f32 {
        self.steps
            .iter()
            .map(|step| step.start)
            .filter(|start| *start < time - 0.5)
            .fold(0.0, f32::max)
    }

    /// The start time of the next stroke after `time`, or the end when there is none.
    pub fn next_start(&self, time: f32) -> f32 {
        self.steps
            .iter()
            .map(|step| step.start)
            .find(|start| *start > time + 1e-4)
            .unwrap_or_else(|| self.total())
    }

    /// The strokes to draw at `time`, in paint order: those begun, each cut to the part
    /// drawn so far. A stroke the layer no longer has (it was erased or undone while the
    /// replay ran) is skipped.
    pub fn visible(&self, layer: &InkLayer, time: f32) -> Vec<Stroke> {
        let mut out = Vec::new();
        for (index, step) in self.steps.iter().enumerate() {
            if step.start > time {
                break;
            }
            let Some(stroke) = layer.get(&step.id) else {
                continue;
            };
            let fraction = self.fraction(index, time);
            out.push(if fraction >= 1.0 {
                stroke.clone()
            } else {
                partial(stroke, fraction)
            });
        }
        out
    }
}

/// The first `fraction` (0 to 1) of `stroke`'s length, ending in a point interpolated on the
/// segment where the length runs out. A stroke with a single point stays as it is.
pub fn partial(stroke: &Stroke, fraction: f32) -> Stroke {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if fraction >= 1.0 || stroke.points.len() < 2 {
        return stroke.clone();
    }
    let wanted = stroke_length(stroke) * fraction;
    let mut points: Vec<InkPoint> = Vec::new();
    let mut run = 0.0_f32;
    for pair in stroke.points.windows(2) {
        let [a, b] = pair else { continue };
        if points.is_empty() {
            points.push(*a);
        }
        let seg = a.pos().distance(b.pos());
        if run + seg >= wanted {
            let t = if seg > f32::EPSILON {
                (wanted - run) / seg
            } else {
                0.0
            };
            points.push(InkPoint::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.pressure + (b.pressure - a.pressure) * t,
            ));
            break;
        }
        points.push(*b);
        run += seg;
    }
    Stroke {
        points,
        ..stroke.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(id: &str, length: f32) -> Stroke {
        Stroke {
            id: id.to_owned(),
            tool: Default::default(),
            color: Default::default(),
            width: 2.0,
            texture: Default::default(),
            points: vec![
                InkPoint::new(0.0, 0.0, 1.0),
                InkPoint::new(length / 2.0, 0.0, 0.5),
                InkPoint::new(length, 0.0, 1.0),
            ],
        }
    }

    #[test]
    fn strokes_take_their_length_at_400_units_a_second_with_a_gap_between() {
        let plan = ReplayPlan::new(&[stroke("a", 400.0), stroke("b", 800.0)]);
        let [a, b] = plan.steps() else {
            panic!("two steps")
        };
        assert_eq!((a.start, a.duration), (0.0, 1.0));
        assert_eq!((b.start, b.duration), (1.0 + GAP, 2.0));
        assert_eq!(plan.total(), 1.0 + GAP + 2.0);
        // A dot lasts a moment; a very long stroke is capped.
        let plan = ReplayPlan::new(&[stroke("dot", 0.0), stroke("long", 100_000.0)]);
        assert_eq!(plan.steps()[0].duration, MIN_DURATION);
        assert_eq!(plan.steps()[1].duration, MAX_DURATION);
        assert_eq!(ReplayPlan::new(&[]).total(), 0.0);
    }

    #[test]
    fn a_stroke_is_drawn_up_to_a_fraction_of_its_length() {
        let s = stroke("a", 400.0);
        let half = partial(&s, 0.25);
        assert_eq!(half.points.len(), 2);
        let last = half.points.last().copied().unwrap();
        assert_eq!((last.x, last.y), (100.0, 0.0));
        // Pressure is interpolated along the cut segment.
        assert!((last.pressure - 0.75).abs() < 1e-5);
        assert_eq!(partial(&s, 1.0), s);
        assert_eq!(partial(&s, f32::NAN), s);
        assert_eq!(partial(&s, 0.0).points.len(), 2);
        assert_eq!(partial(&s, 0.0).points[1], s.points[0]);
        let three = partial(&s, 0.75);
        assert_eq!(three.points.len(), 3);
    }

    #[test]
    fn the_visible_strokes_follow_the_time() {
        let layer = InkLayer::from_strokes([stroke("a", 400.0), stroke("b", 400.0)]);
        let plan = ReplayPlan::for_layer(&layer);
        assert!(
            plan.visible(&layer, 0.0).len() == 1,
            "the first begins at 0"
        );
        // Halfway through the first stroke.
        let at = plan.visible(&layer, 0.5);
        assert_eq!(at.len(), 1);
        assert!(at[0].points.last().unwrap().x < 400.0);
        // In the gap: the first is done and the second has not begun.
        let at = plan.visible(&layer, 1.1);
        assert_eq!(at.len(), 1);
        assert_eq!(at[0], layer.strokes()[0]);
        // Into the second.
        assert_eq!(plan.visible(&layer, 1.0 + GAP + 0.5).len(), 2);
        // Past the end: everything, whole.
        let end = plan.visible(&layer, 100.0);
        assert_eq!(end, layer.strokes());
    }

    #[test]
    fn a_stroke_gone_from_the_layer_is_skipped() {
        let layer = InkLayer::from_strokes([stroke("a", 400.0), stroke("b", 400.0)]);
        let plan = ReplayPlan::for_layer(&layer);
        let smaller = InkLayer::from_strokes([stroke("b", 400.0)]);
        let at = plan.visible(&smaller, 100.0);
        assert_eq!(at.len(), 1);
        assert_eq!(at[0].id, "b");
    }

    #[test]
    fn skips_land_on_stroke_starts() {
        let plan = ReplayPlan::new(&[stroke("a", 400.0), stroke("b", 400.0), stroke("c", 400.0)]);
        let starts: Vec<f32> = plan.steps().iter().map(|s| s.start).collect();
        assert_eq!(plan.next_start(0.0), starts[1]);
        assert_eq!(plan.next_start(starts[1]), starts[2]);
        assert_eq!(plan.next_start(starts[2]), plan.total());
        assert_eq!(plan.previous_start(starts[2] + 0.6), starts[2]);
        // Just after a stroke began, a skip back goes to the one before it.
        assert_eq!(plan.previous_start(starts[2] + 0.2), starts[1]);
        assert_eq!(plan.previous_start(0.3), 0.0);
    }

    #[test]
    fn speeds_are_kept_in_range_and_a_stroke_has_a_start() {
        assert_eq!(clamp_speed(2.0), 2.0);
        assert_eq!(clamp_speed(0.0), MIN_SPEED);
        assert_eq!(clamp_speed(1e9), MAX_SPEED);
        assert_eq!(clamp_speed(f32::NAN), 1.0);
        assert!(SPEEDS.iter().all(|s| (MIN_SPEED..=MAX_SPEED).contains(s)));
        let plan = ReplayPlan::new(&[stroke("a", 400.0), stroke("b", 400.0)]);
        assert_eq!(plan.start_of("a"), Some(0.0));
        assert_eq!(plan.start_of("b"), Some(plan.steps()[1].start));
        assert_eq!(plan.start_of("zzz"), None);
    }
}
