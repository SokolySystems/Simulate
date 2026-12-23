//! When each database is current.

#[cfg(test)]
mod tests;

use flightbag_core::{AiracCycle, AirportDatabase};
use flightdeck_map::airac::{airac_code_at_unix, utc_ymd_from_unix};
use sim3x_avionics::navdata::Edition;

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const SECONDS_PER_DAY: i64 = 86_400;
/// The years a date with two figures for its year counts from.
const CENTURY: usize = 2_000;

/// The cycle a code such as `2611` names: the eleventh of 2026.
pub(crate) fn cycle_of(code: &str) -> Option<AiracCycle> {
    let year: i32 = code.get(..2)?.parse().ok()?;
    let ordinal: i32 = code.get(2..)?.parse().ok()?;
    // The index counts from cycle 2001. A year has 13 cycles and, now and then, 14, so the
    // cycle is this one or a few after it.
    let earliest = (year - 20) * 13 + ordinal - 1;
    (earliest..=earliest + 8)
        .map(AiracCycle::from_index)
        .find(|cycle| airac_code_at_unix(cycle.effective_unix_seconds().0) == code)
}

/// The edition of a database that follows the 28-day cycle `code`.
pub(crate) fn of_cycle(coverage: &str, code: &str) -> Edition {
    let window = cycle_of(code).map(AiracCycle::effective_unix_seconds);
    Edition {
        coverage: coverage.to_owned(),
        cycle: code.to_owned(),
        effective: window.map(|(from, _)| date(from)).unwrap_or_default(),
        expires: window.map(|(_, until)| date(until)).unwrap_or_default(),
        expires_utc_s: window.map(|(_, until)| until),
    }
}

/// The edition of a database that is issued by date, `11/26/26`, and follows no cycle.
pub(crate) fn of_day(coverage: &str, month_day_year: &str) -> Edition {
    let mut parts = month_day_year.split('/').map(str::parse::<usize>);
    let day = match [parts.next(), parts.next(), parts.next()] {
        [Some(Ok(month)), Some(Ok(day)), Some(Ok(year))] => day_of(CENTURY + year, month, day),
        _ => String::new(),
    };
    Edition {
        coverage: coverage.to_owned(),
        cycle: String::new(),
        effective: day,
        expires: String::new(),
        expires_utc_s: None,
    }
}

/// The edition of the airport database: the cycle its newest records belong to.
pub(crate) fn of_airports(airports: &AirportDatabase) -> Option<Edition> {
    let start = airports_effective(airports)?;
    let code = airac_code_at_unix(
        AiracCycle::active_at_unix_seconds(start)
            .effective_unix_seconds()
            .0,
    );
    Some(of_cycle("Airports and Runways", &code))
}

/// The first day the newest airport records are effective, noon, in seconds from 1970.
pub(crate) fn airports_effective(airports: &AirportDatabase) -> Option<i64> {
    let newest = airports.records().iter().map(|r| r.effective_ymd).max()?;
    unix_noon(newest)
}

/// `29-OCT-2026`.
fn date(unix_s: i64) -> String {
    let (year, month, day) = utc_ymd_from_unix(unix_s);
    day_of(year.unsigned_abs() as usize, month as usize, day as usize)
}

fn day_of(year: usize, month: usize, day: usize) -> String {
    let month = MONTHS.get(month.wrapping_sub(1)).copied();
    format!("{day:02}-{}-{year:04}", month.unwrap_or("???"))
}

/// Noon of a calendar day. Cycles change at 09:01, so noon is inside the day's own cycle.
fn unix_noon([year, month, day]: [u16; 3]) -> Option<i64> {
    let wanted = (i32::from(year), u32::from(month), u32::from(day));
    let first = (i64::from(year) - 1970) * 365;
    let since = i64::from(month) * 28 + i64::from(day) - 31;
    // The leap days since 1970 and the longer months, found by trying the days that follow.
    (first + since..first + since + 80)
        .map(|days| days * SECONDS_PER_DAY + SECONDS_PER_DAY / 2)
        .find(|noon| utc_ymd_from_unix(*noon) == wanted)
}
