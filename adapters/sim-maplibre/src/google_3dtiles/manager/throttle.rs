//! Client-side HTTP rate limiter and AIMD HTTP 429/503 backoff for Google Map Tiles API.
//!
//! Google Maps Platform enforces a 12,000 QPM (`200 req/s`) renderer tile ceiling. Keeping the
//! client token bucket at `90 req/s` (`5,400 QPM`) with burst `14` prevents 429 bursts, while
//! AIMD halving + cooldown cleanly backs off without dropping resident tiles or subtrees.

use web_time::{Duration, Instant};

use super::super::GoogleTilesProgress;
use super::Google3dTilesManager;

/// Sustained dispatch ceiling (`90 req/s` = `5,400 QPM`, well within 12,000 QPM).
const DEFAULT_RATE_PER_S: f64 = 90.0;
/// Lower bound on AIMD rate recovery floor (`req/s`).
const MIN_RATE_PER_S: f64 = 12.0;
/// Token bucket burst capacity.
const BURST_CAPACITY: f64 = 14.0;
/// Smooth per-completion AIMD additive rate recovery (`req/s`).
const RECOVERY_STEP_PER_S: f64 = 0.5;

/// Token-bucket rate limiter and HTTP 429/503 cooldown tracker.
#[derive(Debug, Clone)]
pub(crate) struct FetchThrottle {
    tokens: f64,
    rate_per_s: f64,
    last_refill: Instant,
    cooldown_until: Option<Instant>,
    consecutive_429s: u32,
    logged_cooldown: bool,
}

impl FetchThrottle {
    pub(crate) fn new() -> Self {
        Self {
            tokens: BURST_CAPACITY,
            rate_per_s: DEFAULT_RATE_PER_S,
            last_refill: Instant::now(),
            cooldown_until: None,
            consecutive_429s: 0,
            logged_cooldown: false,
        }
    }

    pub(super) fn reset(&mut self) {
        self.tokens = BURST_CAPACITY;
        self.rate_per_s = DEFAULT_RATE_PER_S;
        self.last_refill = Instant::now();
        self.cooldown_until = None;
        self.consecutive_429s = 0;
        self.logged_cooldown = false;
    }

    pub(super) fn is_cooling_down(&self) -> bool {
        self.is_cooling_down_at(Instant::now())
    }

    pub(super) fn can_dispatch(&mut self) -> bool {
        self.can_dispatch_at(Instant::now())
    }

    pub(crate) fn consume(&mut self) {
        self.tokens = (self.tokens - 1.0).max(0.0);
    }

    pub(crate) fn on_success(&mut self) {
        self.consecutive_429s = 0;
        self.logged_cooldown = false;
        self.rate_per_s = (self.rate_per_s + RECOVERY_STEP_PER_S).min(DEFAULT_RATE_PER_S);
    }

    /// Halves the sustained dispatch rate, arms cooldown backoff, and returns `true` only on the
    /// first 429 of the current cooldown window so callers log at most once per burst.
    pub(super) fn on_rate_limited(&mut self, retry_after_s: Option<u64>) -> bool {
        self.on_rate_limited_at(retry_after_s, Instant::now())
    }

    pub(crate) fn is_cooling_down_at(&self, now: Instant) -> bool {
        self.cooldown_until.is_some_and(|until| now < until)
    }

    pub(crate) fn can_dispatch_at(&mut self, now: Instant) -> bool {
        if self.is_cooling_down_at(now) {
            return false;
        }
        let elapsed_s = now
            .saturating_duration_since(self.last_refill)
            .as_secs_f64();
        if elapsed_s > 0.0 {
            self.tokens = (self.tokens + elapsed_s * self.rate_per_s).min(BURST_CAPACITY);
            self.last_refill = now;
        }
        self.tokens >= 1.0
    }

    pub(crate) fn on_rate_limited_at(&mut self, retry_after_s: Option<u64>, now: Instant) -> bool {
        let should_log = !self.logged_cooldown;
        self.logged_cooldown = true;
        self.consecutive_429s = self.consecutive_429s.saturating_add(1);
        self.rate_per_s = (self.rate_per_s * 0.5).max(MIN_RATE_PER_S);
        self.tokens = 0.0;
        self.last_refill = now;
        let exp_s = (1_u64 << self.consecutive_429s.min(4)).clamp(2, 30);
        let backoff_s = retry_after_s.unwrap_or(exp_s).clamp(1, 60);
        let candidate = now + Duration::from_secs(backoff_s);
        let next_until = self
            .cooldown_until
            .map_or(candidate, |prev| prev.max(candidate));
        self.cooldown_until = Some(next_until);
        should_log
    }

    #[cfg(test)]
    pub(crate) const fn rate_per_s(&self) -> f64 {
        self.rate_per_s
    }
}

impl Google3dTilesManager {
    pub(crate) fn progress(&self) -> Option<GoogleTilesProgress> {
        let _cfg = self.config.as_ref()?;
        let loaded_tiles = self.resident_count();
        let drawn_tiles = self.drawn.len();
        if self.last_error.is_some() {
            return Some(GoogleTilesProgress {
                progress: 1.0,
                loaded_tiles,
                drawn_tiles,
                primary_pending: 0,
                foreground_pending: 0,
                ready: true,
            });
        }
        if self.root_idx.is_none() || !self.has_traversed {
            let pending = self.in_flight.max(1);
            return Some(GoogleTilesProgress {
                progress: 0.05,
                loaded_tiles,
                drawn_tiles: 0,
                primary_pending: pending,
                foreground_pending: pending,
                ready: false,
            });
        }
        let fg = self.foreground_pending;
        let prim = self.primary_pending;
        if drawn_tiles == 0 {
            let ready = fg == 0 && prim == 0 && self.in_flight == 0;
            let progress = if ready {
                1.0
            } else {
                let index_fill = (self.nodes.len() as f32 / 800.0).min(1.0);
                (0.08 + 0.12 * index_fill).clamp(0.08, 0.20)
            };
            return Some(GoogleTilesProgress {
                progress,
                loaded_tiles,
                drawn_tiles: 0,
                primary_pending: prim,
                foreground_pending: fg,
                ready,
            });
        }
        let ready = fg == 0 && self.pending_gpu_uploads.is_empty();
        let progress = if ready {
            1.0
        } else {
            let denom = drawn_tiles.saturating_add(fg).max(1) as f32;
            (0.20 + 0.79 * (drawn_tiles as f32 / denom)).clamp(0.20, 0.99)
        };
        Some(GoogleTilesProgress {
            progress,
            loaded_tiles,
            drawn_tiles,
            primary_pending: prim,
            foreground_pending: fg,
            ready,
        })
    }
}
