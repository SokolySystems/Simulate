//! Days and times of day.

use serde::{Deserialize, Serialize};

/// Seconds in a day.
pub const DAY_S: f64 = 86_400.0;
/// Days from 1 March of the year zero to 1 January 1970.
const EPOCH_DAYS: i64 = 719_468;
/// Days in the four hundred years the calendar repeats after.
const ERA_DAYS: i64 = 146_097;

/// A day of the Gregorian calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Date {
    /// The year.
    pub year: i32,
    /// The month, from one.
    pub month: u8,
    /// The day of the month, from one.
    pub day: u8,
}

impl Date {
    /// The day `unix_s` seconds after the beginning of 1970.
    #[must_use]
    pub fn of(unix_s: f64) -> Self {
        // Years are counted from March, so that the day of a leap year comes last.
        let days = libm::floor(unix_s / DAY_S) as i64 + EPOCH_DAYS;
        let era = days.div_euclid(ERA_DAYS);
        let of_era = days.rem_euclid(ERA_DAYS);
        let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month = (5 * of_year + 2) / 153;
        let day = of_year - (153 * month + 2) / 5 + 1;
        let january = month >= 10;
        Self {
            year: (year_of_era + era * 400 + i64::from(january)) as i32,
            month: (if january { month - 9 } else { month + 3 }) as u8,
            day: day as u8,
        }
    }

    /// Its beginning, seconds since 1970; none when there is no such day.
    #[must_use]
    pub fn begins_s(self) -> Option<f64> {
        if !(1..=12).contains(&self.month) || !(1..=31).contains(&self.day) {
            return None;
        }
        let early = self.month <= 2;
        let year = i64::from(self.year) - i64::from(early);
        let month = i64::from(self.month) + if early { 9 } else { -3 };
        let of_year = (153 * month + 2) / 5 + i64::from(self.day) - 1;
        let year_of_era = year.rem_euclid(400);
        let of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + of_year;
        let days = year.div_euclid(400) * ERA_DAYS + of_era - EPOCH_DAYS;
        let begins_s = days as f64 * DAY_S;
        // The thirtieth of February would come out as a day in March.
        (Self::of(begins_s) == self).then_some(begins_s)
    }
}

/// Hours, minutes and seconds of the day at `unix_s` seconds since 1970.
#[must_use]
pub fn time_of_day(unix_s: f64) -> [u32; 3] {
    let days = libm::floor(unix_s / DAY_S);
    let of_day = libm::floor(unix_s - days * DAY_S) as u32;
    [of_day / 3_600, of_day / 60 % 60, of_day % 60]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_and_its_seconds_belong_together() {
        let date = |year, month, day| Date { year, month, day };
        assert_eq!(Date::of(0.0), date(1970, 1, 1));
        assert_eq!(Date::of(951_782_400.0), date(2000, 2, 29));
        assert_eq!(Date::of(1_795_651_199.0), date(2026, 11, 25));
        assert_eq!(date(2026, 11, 26).begins_s(), Some(1_795_651_200.0));
        for day in 0..60_000 {
            let begins_s = f64::from(day) * DAY_S;
            assert_eq!(Date::of(begins_s).begins_s(), Some(begins_s));
        }
        assert_eq!(date(2026, 2, 29).begins_s(), None);
        assert_eq!(date(2026, 13, 1).begins_s(), None);
        assert_eq!(time_of_day(1_795_651_200.0 + 3_723.9), [1, 2, 3]);
    }
}
