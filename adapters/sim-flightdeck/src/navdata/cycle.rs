//! Strict UTC cycle validity interval for Earth aeronautical navigation packs (`28`-day AIRAC).

/// Effective UTC window `[effective_from_utc_s, effective_until_utc_s)` for an installed
/// `SIMWPT01` (`nasr_waypoints.bin`) dataset.
#[derive(Clone, Debug, PartialEq)]
pub struct NavdataCycleWindow {
    /// Four-digit AIRAC cycle code (for example `"2612"`).
    pub airac_code: String,
    /// Calendar effective date (`YYYY-MM-DD`).
    pub effective_date: String,
    /// Inclusive cycle activation timestamp (`09:01Z` UTC Unix seconds).
    pub effective_from_utc_s: f64,
    /// Exclusive cycle expiration timestamp (`09:01Z` UTC Unix seconds).
    pub effective_until_utc_s: f64,
}

impl NavdataCycleWindow {
    /// Returns `true` only when `now_utc_s` falls strictly within
    /// `[effective_from_utc_s, effective_until_utc_s)`.
    #[must_use]
    pub fn is_valid_at(&self, now_utc_s: f64) -> bool {
        now_utc_s.is_finite()
            && self.effective_from_utc_s.is_finite()
            && self.effective_until_utc_s.is_finite()
            && self.effective_until_utc_s > self.effective_from_utc_s
            && self.effective_from_utc_s <= now_utc_s
            && now_utc_s < self.effective_until_utc_s
    }
}
