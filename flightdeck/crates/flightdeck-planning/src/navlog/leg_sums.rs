//! Totals and means over one leg.

use super::path::midpoint;
use super::{LegWind, RouteFix, solve_wind_triangle};
use crate::aloft::AloftPoint;

/// Totals over one route leg.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FlownLeg {
    pub(super) distance_nm: f64,
    pub(super) course_true_deg: f64,
    pub(super) mid_lat_deg: f64,
    pub(super) mid_lon_deg: f64,
    pub(super) wind_correction_deg: f64,
    pub(super) end_altitude_ft: f64,
    pub(super) true_airspeed_kt: f64,
    pub(super) groundspeed_kt: f64,
    pub(super) wind: Option<LegWind>,
    pub(super) ete_s: f64,
    pub(super) end_unix: i64,
    pub(super) fuel_gal: f64,
}

/// Time-weighted sums of the steps flown so far.
#[derive(Default)]
pub(super) struct Sums {
    pub(super) distance_nm: f64,
    pub(super) time_s: f64,
    fuel_gal: f64,
    airspeed_time: f64,
    east_time: f64,
    north_time: f64,
    pub(super) temperature_time: f64,
    pub(super) headwind_time: f64,
    pub(super) wind_time_s: f64,
}

impl Sums {
    pub(super) fn add(
        &mut self,
        distance_nm: f64,
        time_s: f64,
        fuel_gal: f64,
        tas_kt: f64,
        air: Option<&AloftPoint>,
        headwind_kt: f64,
    ) {
        self.distance_nm += distance_nm;
        self.time_s += time_s;
        self.fuel_gal += fuel_gal;
        self.airspeed_time += tas_kt * time_s;
        if let Some(air) = air {
            self.wind_time_s += time_s;
            self.east_time += air.east_kt * time_s;
            self.north_time += air.north_kt * time_s;
            self.temperature_time += air.temperature_c * time_s;
            self.headwind_time += headwind_kt * time_s;
        }
    }

    pub(super) fn into_leg(
        self,
        from: &RouteFix,
        to: &RouteFix,
        end_altitude_ft: f64,
        end_unix: i64,
    ) -> FlownLeg {
        let mid = midpoint(from.position(), to.position());
        let course_true_deg = mid.initial_bearing_deg(to.position());
        let time_s = self.time_s.max(f64::MIN_POSITIVE);
        let true_airspeed_kt = self.airspeed_time / time_s;
        // A leg only partly inside the forecast has no honest mean wind.
        let covered = self.wind_time_s > 0.0 && self.wind_time_s >= self.time_s - 1.0;
        let mean = AloftPoint {
            east_kt: self.east_time / time_s,
            north_kt: self.north_time / time_s,
            temperature_c: self.temperature_time / time_s,
            relative_humidity_pct: None,
        };
        let wind_correction_deg = if covered {
            solve_wind_triangle(
                course_true_deg,
                true_airspeed_kt,
                mean.east_kt,
                mean.north_kt,
            )
            .map_or(0.0, |triangle| triangle.correction_deg)
        } else {
            0.0
        };
        FlownLeg {
            distance_nm: self.distance_nm,
            course_true_deg,
            mid_lat_deg: mid.lat_deg,
            mid_lon_deg: mid.lon_deg,
            wind_correction_deg,
            end_altitude_ft,
            true_airspeed_kt,
            groundspeed_kt: self.distance_nm / time_s * 3_600.0,
            wind: covered.then(|| LegWind {
                from_true_deg: mean.from_true_deg(),
                speed_kt: mean.speed_kt(),
                headwind_kt: self.headwind_time / time_s,
                temperature_c: mean.temperature_c,
            }),
            ete_s: self.time_s,
            end_unix,
            fuel_gal: self.fuel_gal,
        }
    }
}
