//! Timed comparison of installed and geometric heights.
use super::{Inputs, limits::*};

#[derive(Default)]
pub(super) struct Check {
    active: bool,
    since: Option<u64>,
    previous: Option<(u64, u64)>,
}

impl Check {
    /// Only uninterrupted fresh pairs can start, sustain or clear a check.
    pub(super) fn update(
        &mut self,
        baro: Option<(u64, f64)>,
        gps: Option<(u64, f64)>,
        i: &Inputs,
    ) -> bool {
        let Some(((t, b), (u, g))) = baro
            .zip(gps)
            .filter(|((t, _), (u, _))| t.abs_diff(*u) <= MAX_SKEW_MS)
        else {
            *self = Self::default();
            return false;
        };
        // Detect a lapse even when no frame was drawn during the gap.
        let interrupted = |now: u64, old: u64| now.checked_sub(old).is_none_or(|dt| dt > FRESH_MS);
        if self
            .previous
            .is_some_and(|(p, q)| interrupted(t, p) || interrupted(u, q))
        {
            *self = Self::default();
        }
        self.previous = Some((t, u));
        let diff = (b - g).abs();
        let limit = allowance(g, i);
        let (qualifies, dwell) = if self.active {
            (diff < CLEAR_RATIO * limit, CLEAR_MS)
        } else {
            (diff > limit, RAISE_MS)
        };
        if !qualifies {
            self.since = None;
        } else if i.now.saturating_sub(*self.since.get_or_insert(i.now)) >= dwell {
            self.active = !self.active;
            self.since = None;
        }
        self.active
    }
}

pub(super) fn allowance(gps: f64, i: &Inputs) -> f64 {
    let station = i
        .station
        .as_ref()
        .and_then(|s| s.elevation_ft)
        .or_else(|| i.airport.as_ref().map(|s| s.1));
    // Without an elevation, allow for even the lowest land (about −1,500 ft).
    let height = (gps - station.unwrap_or(LOWEST_FT)).max(0.);
    CHECK_FT + TEMPERATURE * height
}
