//! Wall time between interactive display refreshes with submitted scenery.

use std::collections::VecDeque;

use super::display::FrameTarget;

/// Window width shared by rolling reports and consecutive budget decisions.
pub(super) const WINDOW_S: f64 = 2.0;
// Display-link jitter allowed around the target.
const JITTER_S: f64 = 0.001;

/// Summary of the last two seconds of presented outside views.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Rates {
    /// Successful display refreshes per wall-clock second.
    pub(crate) display_hz: f64,
    /// Nearest-rank 95th percentile display interval, milliseconds.
    pub(crate) p95_ms: f64,
    /// New world images per wall-clock second.
    pub(crate) scenery_hz: f64,
    /// Percentage of refreshes that reused an existing world image.
    pub(crate) retained_pct: f64,
    /// Percentage of refresh intervals beyond the panel deadline.
    pub(crate) missed_pct: f64,
}

/// Recent display intervals and actual OTW submissions with reusable sort storage.
#[derive(Default)]
pub(super) struct Measurements {
    frames: VecDeque<(f64, bool)>,
    elapsed: f64,
    intervals: Vec<f64>,
}

impl Measurements {
    /// Start a new window without discarding allocated buffers.
    pub(super) fn clear(&mut self) {
        self.frames.clear();
        self.elapsed = 0.0;
    }

    /// Record one accepted refresh and evict complete expired intervals.
    pub(super) fn push(&mut self, seconds: f64, fresh: bool) {
        self.frames.push_back((seconds, fresh));
        self.elapsed += seconds;
        while self.frames.front().is_some_and(|(oldest, _)| {
            self.elapsed - oldest >= WINDOW_S - 1e-9 || self.frames.len() > 4096
        }) {
            if let Some((oldest, _)) = self.frames.pop_front() {
                self.elapsed -= oldest;
            }
        }
    }

    /// Compute a single snapshot for the low-rate UI and controller, counting frames that
    /// took longer than `target` as missed.
    pub(super) fn rates(&mut self, target: FrameTarget) -> Rates {
        if self.frames.is_empty() {
            return Rates::default();
        }
        self.intervals.clear();
        self.intervals.extend(self.frames.iter().map(|&(dt, _)| dt));
        self.intervals.sort_unstable_by(f64::total_cmp);
        let count = self.frames.len();
        let rank = (count * 95).div_ceil(100);
        let p95 = self.intervals.get(rank - 1).copied().unwrap_or_default();
        let fresh = self.frames.iter().filter(|(_, fresh)| *fresh).count();
        let deadline = target.seconds() + JITTER_S;
        let misses = self.intervals.iter().filter(|&&dt| dt > deadline).count();
        Rates {
            display_hz: count as f64 / self.elapsed,
            p95_ms: 1000.0 * p95,
            scenery_hz: fresh as f64 / self.elapsed,
            retained_pct: 100.0 * (count - fresh) as f64 / count as f64,
            missed_pct: 100.0 * misses as f64 / count as f64,
        }
    }
}
