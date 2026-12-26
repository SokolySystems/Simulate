//! Flies the route in short steps through the forecast.

use great_circle::LatLon;
use serde::{Deserialize, Serialize};

use super::leg_sums::{FlownLeg, Sums};
use super::path::{Step, route_steps, steps_end_leg};
use super::{NavLogInput, PhaseChange, solve_wind_triangle};
use crate::aloft::{AloftSeries, SampleAltitude};
use crate::error::NavLogError;

/// Pattern altitude above the destination where the descent ends.
const PATTERN_HEIGHT_FT: f64 = 1_000.0;

/// Part of the flight a step belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlightPhase {
    /// Climbing to cruise.
    Climb,
    /// Level at the cruise altitude.
    Cruise,
    /// Descending to the pattern.
    Descent,
}

/// The aircraft at one point of the planned flight.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackPoint {
    /// Distance from departure in nautical miles.
    pub distance_nm: f64,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// Longitude in degrees.
    pub longitude_deg: f64,
    /// Altitude in feet.
    pub altitude_ft: f64,
    /// True course in degrees.
    pub course_true_deg: f64,
    /// Time in Unix seconds.
    pub at_unix: i64,
    /// Phase of flight.
    pub phase: FlightPhase,
}

impl TrackPoint {
    /// Where the point is.
    #[must_use]
    pub const fn position(&self) -> LatLon {
        LatLon::new(self.latitude_deg, self.longitude_deg)
    }
}

/// A flown route.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Flight {
    legs: Vec<FlownLeg>,
    track: Vec<TrackPoint>,
    mean_headwind_kt: Option<f64>,
    cruise_temperature_c: Option<f64>,
}

impl Flight {
    pub(super) fn fly(input: &NavLogInput, winds: &AloftSeries) -> Result<Self, NavLogError> {
        input.performance.check()?;
        let steps = route_steps(&input.fixes);
        let total_nm: f64 = steps.iter().map(|step| step.length_nm).sum();
        if total_nm < 0.05 {
            return Err(NavLogError::RouteTooShort);
        }
        let descent = descent_altitudes(input, &steps, total_nm, winds);
        let perf = &input.performance;
        let mut altitude_ft = input.departure_elevation_ft;
        let mut elapsed_s = 0.0_f64;
        let mut climbing = true;
        let mut sums: Vec<Sums> = input.fixes.windows(2).map(|_| Sums::default()).collect();
        let mut cruise = Sums::default();
        let mut track = Vec::with_capacity(steps.len().saturating_add(1));

        for (step, &descent_ft) in steps.iter().zip(&descent) {
            let ceiling_ft = input.cruise_altitude_ft.min(descent_ft);
            climbing = climbing && altitude_ft < ceiling_ft - 1.0;
            let phase = if climbing {
                FlightPhase::Climb
            } else if descent_ft < input.cruise_altitude_ft {
                FlightPhase::Descent
            } else {
                FlightPhase::Cruise
            };
            let (tas, burn) = match phase {
                FlightPhase::Climb => (perf.climb_tas_kt, perf.climb_burn_gph),
                FlightPhase::Cruise => (perf.cruise_tas_kt, perf.cruise_burn_gph),
                FlightPhase::Descent => (perf.descent_tas_kt, perf.descent_burn_gph),
            };
            let at_unix = input
                .departure_unix
                .saturating_add(elapsed_s.round() as i64);
            track.push(step.track_point(step.start_nm, altitude_ft, at_unix, phase));
            let air = step.air(winds, altitude_ft, at_unix);
            let (groundspeed, headwind) = step.speed(input, tas, air.as_ref())?;
            let time_s = step.length_nm / groundspeed * 3_600.0;
            elapsed_s += time_s;
            altitude_ft = match phase {
                FlightPhase::Climb => {
                    (altitude_ft + perf.climb_rate_fpm * time_s / 60.0).min(ceiling_ft)
                }
                FlightPhase::Cruise | FlightPhase::Descent => ceiling_ft,
            };
            let fuel_gal = burn * time_s / 3_600.0;
            if let Some(sum) = sums.get_mut(step.leg) {
                sum.add(
                    step.length_nm,
                    time_s,
                    fuel_gal,
                    tas,
                    air.as_ref(),
                    headwind,
                );
            }
            if phase == FlightPhase::Cruise {
                cruise.add(
                    step.length_nm,
                    time_s,
                    fuel_gal,
                    tas,
                    air.as_ref(),
                    headwind,
                );
            }
            if let Some(leg_end) = steps_end_leg(&steps, step) {
                track.push(TrackPoint {
                    altitude_ft,
                    at_unix: input
                        .departure_unix
                        .saturating_add(elapsed_s.round() as i64),
                    ..step.track_point(leg_end, altitude_ft, at_unix, phase)
                });
            }
        }
        Ok(Self::assemble(input, sums, &cruise, track))
    }

    fn assemble(
        input: &NavLogInput,
        sums: Vec<Sums>,
        cruise: &Sums,
        track: Vec<TrackPoint>,
    ) -> Self {
        let total_time: f64 = sums.iter().map(|sum| sum.time_s).sum();
        let wind_time: f64 = sums.iter().map(|sum| sum.wind_time_s).sum();
        let headwind_time: f64 = sums.iter().map(|sum| sum.headwind_time).sum();
        let mut elapsed_s = 0.0;
        let mut flown_nm = 0.0;
        let legs = input
            .fixes
            .windows(2)
            .zip(sums)
            .filter_map(|(pair, sum)| {
                let [from, to] = pair else { return None };
                elapsed_s += sum.time_s;
                flown_nm += sum.distance_nm;
                let end_altitude_ft = altitude_at(&track, flown_nm);
                let end_unix = input
                    .departure_unix
                    .saturating_add(f64::round(elapsed_s) as i64);
                Some(sum.into_leg(from, to, end_altitude_ft, end_unix))
            })
            .collect();
        Self {
            legs,
            track,
            mean_headwind_kt: (wind_time > 0.0 && wind_time >= total_time - 1.0)
                .then_some(headwind_time / wind_time),
            cruise_temperature_c: (cruise.wind_time_s > 0.0)
                .then_some(cruise.temperature_time / cruise.wind_time_s),
        }
    }

    pub(super) fn legs(&self) -> &[FlownLeg] {
        &self.legs
    }

    pub(super) fn into_track(self) -> Vec<TrackPoint> {
        self.track
    }

    pub(super) fn distance_nm(&self) -> f64 {
        self.legs.iter().map(|leg| leg.distance_nm).sum()
    }

    pub(super) fn ete_s(&self) -> f64 {
        self.legs.iter().map(|leg| leg.ete_s).sum()
    }

    pub(super) fn fuel_gal(&self) -> f64 {
        self.legs.iter().map(|leg| leg.fuel_gal).sum()
    }

    pub(super) const fn mean_headwind_kt(&self) -> Option<f64> {
        self.mean_headwind_kt
    }

    pub(super) const fn cruise_temperature_c(&self) -> Option<f64> {
        self.cruise_temperature_c
    }

    pub(super) fn top_temperature_c(&self, winds: &AloftSeries) -> Option<f64> {
        let top = self
            .track
            .iter()
            .max_by(|a, b| a.altitude_ft.total_cmp(&b.altitude_ft))?;
        winds
            .sample(
                top.latitude_deg,
                top.longitude_deg,
                SampleAltitude::as_flown(top.altitude_ft),
                top.at_unix,
            )
            .map(|air| air.temperature_c)
    }

    pub(super) fn top_altitude_ft(&self) -> f64 {
        self.track
            .iter()
            .map(|point| point.altitude_ft)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    pub(super) fn top_of_climb(&self) -> PhaseChange {
        self.phase_change(self.track.iter().find(|p| p.phase != FlightPhase::Climb))
    }

    pub(super) fn top_of_descent(&self) -> PhaseChange {
        self.phase_change(self.track.iter().find(|p| p.phase == FlightPhase::Descent))
    }

    /// A phase that never starts is reported at the end of the flight.
    fn phase_change(&self, found: Option<&TrackPoint>) -> PhaseChange {
        found.or(self.track.last()).map_or(
            PhaseChange {
                distance_nm: 0.0,
                altitude_ft: 0.0,
                at_unix: 0,
            },
            |point| PhaseChange {
                distance_nm: point.distance_nm,
                altitude_ft: point.altitude_ft,
                at_unix: point.at_unix,
            },
        )
    }
}

/// Highest altitude at the end of each step from which the descent still reaches the pattern.
///
/// Computed backwards from the destination, because the groundspeed in the descent decides how
/// far out it starts.
fn descent_altitudes(
    input: &NavLogInput,
    steps: &[Step],
    total_nm: f64,
    winds: &AloftSeries,
) -> Vec<f64> {
    let perf = &input.performance;
    let mut altitude_ft = input.destination_elevation_ft + PATTERN_HEIGHT_FT;
    let mut altitudes = vec![altitude_ft; steps.len()];
    for (step, slot) in steps.iter().zip(altitudes.iter_mut()).rev() {
        *slot = altitude_ft;
        if altitude_ft >= input.cruise_altitude_ft {
            continue;
        }
        // Still-air time is close enough to choose the forecast hour.
        let after_s = (step.start_nm.min(total_nm)) / perf.cruise_tas_kt * 3_600.0;
        let at_unix = input.departure_unix.saturating_add(after_s.round() as i64);
        let groundspeed = step
            .air(winds, altitude_ft, at_unix)
            .and_then(|air| {
                solve_wind_triangle(
                    step.course_true_deg,
                    perf.descent_tas_kt,
                    air.east_kt,
                    air.north_kt,
                )
            })
            .map_or(perf.descent_tas_kt, |triangle| triangle.groundspeed_kt);
        altitude_ft += perf.descent_rate_fpm * step.length_nm / groundspeed * 60.0;
    }
    altitudes
}

fn altitude_at(track: &[TrackPoint], distance_nm: f64) -> f64 {
    track
        .iter()
        .min_by(|a, b| {
            (a.distance_nm - distance_nm)
                .abs()
                .total_cmp(&(b.distance_nm - distance_nm).abs())
        })
        .map_or(0.0, |point| point.altitude_ft)
}
