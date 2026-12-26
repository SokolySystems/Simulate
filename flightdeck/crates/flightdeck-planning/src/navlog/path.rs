//! The route as short great-circle steps.

use flightdeck_map::flight_plan::{LegDivision, divide_leg};
use great_circle::{Arc, LatLon, Sphere};

use super::{FlightPhase, NavLogInput, RouteFix, TrackPoint, solve_wind_triangle};
use crate::aloft::{AloftPoint, AloftSeries, SampleAltitude};
use crate::error::NavLogError;

/// Climb and descent of a light aircraft change altitude by a few hundred feet over a step, well
/// inside the spacing of the forecast levels. The most steps cap the work on ocean-length legs.
const STEPS: LegDivision = LegDivision {
    longest_nm: 1.0,
    min_parts: 1,
    max_parts: 512,
};

/// One step before the wind is known.
#[derive(Clone, Copy)]
pub(super) struct Step {
    pub(super) leg: usize,
    pub(super) start_nm: f64,
    pub(super) length_nm: f64,
    pub(super) lat_deg: f64,
    pub(super) lon_deg: f64,
    pub(super) course_true_deg: f64,
}

impl Step {
    pub(super) fn track_point(
        &self,
        distance_nm: f64,
        altitude_ft: f64,
        at_unix: i64,
        phase: FlightPhase,
    ) -> TrackPoint {
        TrackPoint {
            distance_nm,
            latitude_deg: self.lat_deg,
            longitude_deg: self.lon_deg,
            altitude_ft,
            course_true_deg: self.course_true_deg,
            at_unix,
            phase,
        }
    }

    pub(super) fn air(
        &self,
        winds: &AloftSeries,
        altitude_ft: f64,
        at_unix: i64,
    ) -> Option<AloftPoint> {
        winds.sample(
            self.lat_deg,
            self.lon_deg,
            SampleAltitude::as_flown(altitude_ft),
            at_unix,
        )
    }

    pub(super) fn speed(
        &self,
        input: &NavLogInput,
        tas: f64,
        air: Option<&AloftPoint>,
    ) -> Result<(f64, f64), NavLogError> {
        let Some(air) = air else {
            return Ok((tas, 0.0));
        };
        solve_wind_triangle(self.course_true_deg, tas, air.east_kt, air.north_kt)
            .map(|triangle| (triangle.groundspeed_kt, triangle.headwind_kt))
            .ok_or_else(|| NavLogError::NoHeadway {
                near: input
                    .fixes
                    .get(self.leg.saturating_add(1))
                    .map(|fix| fix.ident.clone())
                    .unwrap_or_default(),
                wind_kt: air.speed_kt(),
                tas_kt: tas,
            })
    }
}

/// Splits every leg into great-circle steps, sampled at the middle of each step.
pub(super) fn route_steps(fixes: &[RouteFix]) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut start_nm = 0.0;
    for (leg, pair) in fixes.windows(2).enumerate() {
        let [from, to] = pair else { continue };
        let points = divide_leg(Sphere::EARTH, from.position(), to.position(), STEPS);
        for ends in points.windows(2) {
            let [start, end] = *ends else {
                continue;
            };
            let step = Sphere::EARTH.leg(start, end);
            let length_nm = step.distance_nm();
            if length_nm <= 0.0 {
                continue;
            }
            let mid = midpoint(start, end);
            steps.push(Step {
                leg,
                start_nm,
                length_nm,
                lat_deg: mid.lat_deg,
                lon_deg: mid.lon_deg,
                course_true_deg: step.initial_bearing_deg,
            });
            start_nm += length_nm;
        }
    }
    steps
}

/// Distance at which `step` ends its leg, when it is the last one of it.
pub(super) fn steps_end_leg(steps: &[Step], step: &Step) -> Option<f64> {
    let last = steps.iter().rev().find(|other| other.leg == step.leg)?;
    (last.start_nm == step.start_nm).then_some(step.start_nm + step.length_nm)
}

pub(super) fn midpoint(from: LatLon, to: LatLon) -> LatLon {
    let way = Arc::between(from, to);
    way.at(way.length_rad() / 2.0)
}
