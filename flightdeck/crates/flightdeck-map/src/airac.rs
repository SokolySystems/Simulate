//! Pure ICAO AIRAC (28-day, Annex 15 §6.2 / FAA AIM 1-1-17) and FAA Aeronautical Chart (56-day)
//! UTC cycle grid anchored at `AIRAC 2601` (`2026-01-22T09:01:00Z`).

use serde::{Deserialize, Serialize};

/// `2026-01-22T09:01:00Z` — exact UTC activation instant of `AIRAC 2601`.
pub const ANCHOR_2601_UNIX_S: i64 = 1_769_072_460;
/// Seconds in one 28-day ICAO AIRAC cycle (`2,419,200 s`).
pub const AIRAC_28_DAY_SECONDS: i64 = 28 * 86_400;
/// `2026-10-29T09:01:00Z` — 56-day FAA Visual / Enroute chart edition anchor.
pub const CHART_56_DAY_ANCHOR_UNIX_S: i64 = 1_793_264_460;
/// Seconds in one 56-day FAA chart cycle (`4,838,400 s`).
pub const CHART_56_DAY_SECONDS: i64 = 56 * 86_400;

/// Active 56-day FAA chart cycle window returned for a UTC timestamp.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chart56DayCycle {
    /// 4-digit AIRAC cycle code at window start (e.g. `"2611"`).
    pub airac_code: String,
    /// ISO calendar date `YYYY-MM-DD` when this edition becomes effective.
    pub effective_date: String,
    /// ISO calendar date `YYYY-MM-DD` when this edition expires.
    pub expires_date: String,
    /// Inclusive start instant in Unix seconds.
    pub effective_from_unix: i64,
    /// Exclusive end instant in Unix seconds.
    pub effective_until_unix: i64,
}

/// Converts a Unix timestamp in seconds to UTC `(year, month, day)` using Howard Hinnant's civil-from-days algorithm.
#[must_use]
pub fn utc_ymd_from_unix(unix_secs: i64) -> (i32, u32, u32) {
    let z = unix_secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u32, d as u32)
}

/// Derives the 4-digit AIRAC cycle code (`"2611"`) containing `unix_secs` UTC.
#[must_use]
pub fn airac_code_at_unix(unix_secs: i64) -> String {
    let delta = unix_secs - ANCHOR_2601_UNIX_S;
    let steps = delta.div_euclid(AIRAC_28_DAY_SECONDS);
    let cycle_start = ANCHOR_2601_UNIX_S + steps * AIRAC_28_DAY_SECONDS;
    let (target_year, _, _) = utc_ymd_from_unix(cycle_start);

    let mut ordinal: u32 = 1;
    let mut cursor = cycle_start;
    while utc_ymd_from_unix(cursor - AIRAC_28_DAY_SECONDS).0 == target_year {
        ordinal = ordinal.wrapping_add(1);
        cursor -= AIRAC_28_DAY_SECONDS;
    }
    let yy = target_year.rem_euclid(100);
    format!("{yy:02}{ordinal:02}")
}

/// Computes the 56-day FAA Visual / Enroute chart edition containing `unix_secs` UTC.
#[must_use]
pub fn chart_56day_cycle_at_unix(unix_secs: i64) -> Chart56DayCycle {
    let delta = unix_secs - CHART_56_DAY_ANCHOR_UNIX_S;
    let step = delta.div_euclid(CHART_56_DAY_SECONDS);
    let start = CHART_56_DAY_ANCHOR_UNIX_S + step * CHART_56_DAY_SECONDS;
    let end = start + CHART_56_DAY_SECONDS;
    let (sy, sm, sd) = utc_ymd_from_unix(start);
    let (ey, em, ed) = utc_ymd_from_unix(end);
    Chart56DayCycle {
        airac_code: airac_code_at_unix(start),
        effective_date: format!("{sy:04}-{sm:02}-{sd:02}"),
        expires_date: format!("{ey:04}-{em:02}-{ed:02}"),
        effective_from_unix: start,
        effective_until_unix: end,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_ymd_and_airac_match_known_28_and_56_day_dates() {
        assert_eq!(utc_ymd_from_unix(0), (1970, 1, 1));
        assert_eq!(utc_ymd_from_unix(ANCHOR_2601_UNIX_S), (2026, 1, 22));
        assert_eq!(
            utc_ymd_from_unix(CHART_56_DAY_ANCHOR_UNIX_S),
            (2026, 10, 29)
        );

        assert_eq!(airac_code_at_unix(ANCHOR_2601_UNIX_S), "2601");
        assert_eq!(airac_code_at_unix(ANCHOR_2601_UNIX_S - 1), "2513");
        assert_eq!(airac_code_at_unix(1_577_955_660), "2001");
        assert_eq!(airac_code_at_unix(CHART_56_DAY_ANCHOR_UNIX_S), "2611");

        let chart = chart_56day_cycle_at_unix(CHART_56_DAY_ANCHOR_UNIX_S + 86_400);
        assert_eq!(chart.airac_code, "2611");
        assert_eq!(chart.effective_date, "2026-10-29");
        assert_eq!(chart.expires_date, "2026-12-24");
        assert_eq!(chart.effective_from_unix, CHART_56_DAY_ANCHOR_UNIX_S);
        assert_eq!(
            chart.effective_until_unix,
            CHART_56_DAY_ANCHOR_UNIX_S + CHART_56_DAY_SECONDS
        );
    }
}
