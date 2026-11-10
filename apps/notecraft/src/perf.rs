//! `--perf-log`: start-up and frame timing for the SCRD section 11 targets (cold start under
//! 2 s, 60 FPS). Off unless asked for; when on, every line goes to the normal log (stderr and
//! `logs/notecraft.log` in the settings folder) at info level with the `perf` prefix.
//!
//! - `perf: window and renderer ready`: time from the start of `main` to the app being created.
//! - `perf: first frame`: time from the start of `main` to the end of the first frame's UI work.
//!   The first picture reaches the screen a little after this (the GPU draws it next).
//! - `perf: frames`: once a second while frames are drawn, the frame count and, for the UI work
//!   of a frame (`logic` and `ui`, which is layout and painting into egui shapes, not the GPU
//!   draw), the mean, 95th percentile, and worst time, and the same three for the gap between
//!   frame starts. egui draws a frame only on input, so a window that shows no frames was idle;
//!   the frame rate is meaningful only while something keeps repainting (scrolling, inking).

use std::time::{Duration, Instant};

/// A window of frame samples, in milliseconds.
#[derive(Debug, Default)]
struct Window {
    work: Vec<f32>,
    gap: Vec<f32>,
}

/// Mean, 95th percentile, and maximum of `samples` (sorted by this call).
fn summarize(samples: &mut [f32]) -> (f32, f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    samples.sort_by(f32::total_cmp);
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    let last = samples.len() - 1;
    let p95 = samples
        .get(
            ((samples.len() as f32 * 0.95).ceil() as usize)
                .saturating_sub(1)
                .min(last),
        )
        .copied()
        .unwrap_or(0.0);
    let max = samples.get(last).copied().unwrap_or(0.0);
    (mean, p95, max)
}

/// Frame timing, fed by the app: [`Self::frame_started`] before the UI work of a frame and
/// [`Self::frame_finished`] after it.
#[derive(Debug)]
pub struct PerfLog {
    started: Instant,
    frame_start: Option<Instant>,
    /// The start of the frame before this one, and of the latest one.
    previous_start: Option<Instant>,
    last_start: Option<Instant>,
    window_start: Instant,
    window: Window,
    first_frame_logged: bool,
}

/// How often the frame statistics are written.
const WINDOW: Duration = Duration::from_secs(1);
/// Most samples kept per window (a window is a second, so this is a very high frame rate).
const MAX_SAMPLES: usize = 4096;

impl PerfLog {
    /// `started` is the start of `main`.
    pub fn new(started: Instant) -> Self {
        Self {
            started,
            frame_start: None,
            previous_start: None,
            last_start: None,
            window_start: started,
            window: Window::default(),
            first_frame_logged: false,
        }
    }

    /// The window and the renderer exist and the app is built.
    pub fn app_ready(&self) {
        tracing::info!(
            "perf: window and renderer ready {:.0} ms after start",
            ms(self.started.elapsed())
        );
    }

    pub fn frame_started(&mut self, now: Instant) {
        self.previous_start = self.last_start;
        self.last_start = Some(now);
        self.frame_start = Some(now);
    }

    pub fn frame_finished(&mut self, now: Instant) {
        let Some(start) = self.frame_start.take() else {
            return;
        };
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            tracing::info!(
                "perf: first frame {:.0} ms after start (UI work {:.1} ms)",
                ms(now.duration_since(self.started)),
                ms(now.duration_since(start))
            );
        }
        if self.window.work.len() < MAX_SAMPLES {
            self.window.work.push(ms(now.duration_since(start)));
            if let Some(previous) = self.previous_start {
                self.window.gap.push(ms(start.duration_since(previous)));
            }
        }
        if now.duration_since(self.window_start) >= WINDOW {
            self.write(now);
        }
    }

    /// Write the window so far (also called when the app exits).
    pub fn flush(&mut self, now: Instant) {
        if !self.window.work.is_empty() {
            self.write(now);
        }
    }

    fn write(&mut self, now: Instant) {
        let seconds = now
            .duration_since(self.window_start)
            .as_secs_f32()
            .max(0.001);
        let frames = self.window.work.len();
        let (work_mean, work_p95, work_max) = summarize(&mut self.window.work);
        let (gap_mean, gap_p95, gap_max) = summarize(&mut self.window.gap);
        tracing::info!(
            "perf: frames {frames} in {seconds:.1} s ({:.0} per s); UI work ms mean {work_mean:.1} \
             p95 {work_p95:.1} max {work_max:.1}; gap between frames ms mean {gap_mean:.1} \
             p95 {gap_p95:.1} max {gap_max:.1}",
            frames as f32 / seconds
        );
        self.window = Window::default();
        self.window_start = now;
    }
}

fn ms(duration: Duration) -> f32 {
    duration.as_secs_f32() * 1000.0
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn summary_of_samples() {
        assert_eq!(summarize(&mut []), (0.0, 0.0, 0.0));
        assert_eq!(summarize(&mut [4.0]), (4.0, 4.0, 4.0));
        let mut samples: Vec<f32> = (1..=100).map(|n| n as f32).collect();
        samples.reverse();
        let (mean, p95, max) = summarize(&mut samples);
        assert!((mean - 50.5).abs() < 1e-3);
        assert_eq!(p95, 95.0);
        assert_eq!(max, 100.0);
    }

    #[test]
    fn a_window_is_written_after_a_second_and_cleared() {
        let t0 = Instant::now();
        let mut log = PerfLog::new(t0);
        for n in 0..10u64 {
            let start = t0 + Duration::from_millis(n * 20);
            log.frame_started(start);
            log.frame_finished(start + Duration::from_millis(5));
        }
        assert_eq!(log.window.work.len(), 10);
        assert_eq!(log.window.gap.len(), 9);
        let start = t0 + Duration::from_millis(1200);
        log.frame_started(start);
        log.frame_finished(start + Duration::from_millis(5));
        assert!(log.window.work.is_empty());
        // A finish with no start (or a second finish) adds nothing.
        log.frame_finished(start + Duration::from_millis(9));
        assert!(log.window.work.is_empty());
    }

    #[test]
    fn samples_are_bounded() {
        let t0 = Instant::now();
        let mut log = PerfLog::new(t0);
        for n in 0..(MAX_SAMPLES as u64 + 50) {
            let start = t0 + Duration::from_micros(n * 10);
            log.frame_started(start);
            log.frame_finished(start + Duration::from_micros(5));
        }
        assert!(log.window.work.len() <= MAX_SAMPLES);
    }
}
