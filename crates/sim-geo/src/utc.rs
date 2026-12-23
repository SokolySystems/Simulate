use world_core::DecimalYear;

#[cfg(test)]
mod tests;

/// A UTC instant as seconds since the Unix epoch.
///
/// Weather fields, ephemerides, and NOTAM validity are all keyed by wall-clock
/// UTC, independent of how fast or how deterministically the simulation steps.
/// `f64` seconds resolve better than a microsecond for centuries around now.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct UtcTime {
    unix_seconds: f64,
}

/// Unix time of the J2000 epoch, 2000-01-01T12:00:00.
pub(crate) const J2000_UNIX_SECONDS: f64 = 946_728_000.0;
pub(crate) const SECONDS_PER_DAY: f64 = 86_400.0;

impl UtcTime {
    /// An instant `unix_seconds` after 1970-01-01T00:00:00Z.
    pub fn from_unix_seconds(unix_seconds: f64) -> Self {
        Self { unix_seconds }
    }

    /// Seconds since the Unix epoch.
    pub fn unix_seconds(&self) -> f64 {
        self.unix_seconds
    }

    /// Days since the J2000 epoch, 2000-01-01T12:00:00, that almanac series are counted in.
    pub fn days_since_j2000(&self) -> f64 {
        (self.unix_seconds() - J2000_UNIX_SECONDS) / SECONDS_PER_DAY
    }

    /// This instant advanced by `seconds` (negative moves backwards).
    pub fn advanced_by(&self, seconds: f64) -> Self {
        Self {
            unix_seconds: self.unix_seconds + seconds,
        }
    }

    /// Converts this UTC instant into a `world-core` [`DecimalYear`] using exact
    /// enclosing-second calendar bounds and linear sub-second interpolation.
    #[must_use]
    pub fn to_decimal_year(&self) -> DecimalYear {
        let secs = self.unix_seconds;
        if !secs.is_finite() {
            return DecimalYear(f64::NAN);
        }
        let whole = secs.floor();
        let frac = secs - whole;
        let base_i64 = whole as i64;
        let y0 = DecimalYear::from_unix_seconds(base_i64).value();
        let y1 = DecimalYear::from_unix_seconds(base_i64.saturating_add(1)).value();
        DecimalYear(y0 + (y1 - y0) * frac)
    }
}
