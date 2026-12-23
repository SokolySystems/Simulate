//! When the sun rises and sets.

use libm::{acos, cos, round, sin};

use crate::calendar::DAY_S;
use crate::earth::LatLon;

/// Noon of the first day of 2000, seconds since 1970.
const NOON_2000_S: f64 = 946_728_000.0;
/// Tilt of the Earth's axis, degrees.
const TILT_DEG: f64 = 23.4397;
/// Direction from the sun of the Earth's nearest approach to it, degrees.
const PERIHELION_DEG: f64 = 102.9372;
/// Height of the sun's centre as its rim touches the horizon, with the bending of the
/// light by the air, degrees.
const RIM_DEG: f64 = -0.833;

/// When the sun rises and sets at `at` on the day it is there at `utc_s`, seconds since
/// 1970, to about a minute; none where the sun stays up or down all day.
#[must_use]
pub fn rise_and_set(at: LatLon, utc_s: f64) -> Option<[f64; 2]> {
    let east_days = at.lon_deg / 360.0;
    let noon = round((utc_s - NOON_2000_S) / DAY_S + east_days) - east_days;
    let anomaly = (357.5291 + 0.985_600_28 * noon).to_radians();
    let centre = 1.9148 * sin(anomaly) + 0.02 * sin(2.0 * anomaly) + 0.0003 * sin(3.0 * anomaly);
    let longitude = anomaly + (centre + 180.0 + PERIHELION_DEG).to_radians();
    let transit = noon + 0.0053 * sin(anomaly) - 0.0069 * sin(2.0 * longitude);
    let sin_declination = sin(longitude) * sin(TILT_DEG.to_radians());
    let cos_declination = libm::sqrt(1.0 - sin_declination * sin_declination);
    let lat = at.lat_deg.to_radians();
    let cos_hour =
        (sin(RIM_DEG.to_radians()) - sin(lat) * sin_declination) / (cos(lat) * cos_declination);
    if !(-1.0..=1.0).contains(&cos_hour) {
        return None;
    }
    let half_day = acos(cos_hour) / core::f64::consts::TAU;
    Some([-half_day, half_day].map(|part| (transit + part) * DAY_S + NOON_2000_S))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::{Date, time_of_day};

    fn hours(date: (i32, u8, u8), at: LatLon, hour: f64) -> Option<[f64; 2]> {
        let (year, month, day) = date;
        let begins_s = Date { year, month, day }.begins_s().unwrap();
        let times = rise_and_set(at, begins_s + hour * 3_600.0)?;
        Some(times.map(|at_s| {
            let [h, m, s] = time_of_day(at_s);
            f64::from(h) + f64::from(m) / 60.0 + f64::from(s) / 3_600.0
        }))
    }

    #[test]
    fn the_sun_keeps_its_published_times() {
        let near = |found: Option<[f64; 2]>, wanted: [f64; 2]| {
            let found = found.unwrap();
            for (found, wanted) in found.into_iter().zip(wanted) {
                assert!((found - wanted).abs() < 0.05, "{found} {wanted}");
            }
        };
        // Greenwich at midsummer: 03:43 and 20:21 universal time.
        let greenwich = LatLon::new(51.48, 0.0);
        near(
            hours((2026, 6, 21), greenwich, 9.0),
            [3.0 + 43.0 / 60.0, 20.0 + 21.0 / 60.0],
        );
        // Wilmington at midwinter: 07:19 and 16:40 Eastern Standard Time, whether it is
        // asked before dawn or late in the evening of the same day there.
        let wilmington = LatLon::new(39.68, -75.61);
        let day = [12.0 + 19.0 / 60.0, 21.0 + 40.0 / 60.0];
        near(hours((2026, 12, 21), wilmington, 6.0), day);
        near(hours((2026, 12, 21), wilmington, 28.0), day);
    }

    #[test]
    fn the_polar_night_has_no_sunrise() {
        let north = LatLon::new(78.0, 15.0);
        assert_eq!(hours((2026, 12, 21), north, 12.0), None);
        assert_eq!(hours((2026, 6, 21), north, 12.0), None);
        assert!(hours((2026, 3, 21), north, 12.0).is_some());
    }
}
