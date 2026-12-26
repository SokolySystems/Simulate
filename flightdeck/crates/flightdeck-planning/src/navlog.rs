//! Wind-corrected nav log: headings, groundspeed, time, fuel and reserves for a route.

mod flight;
mod fuel;
mod leg_sums;
mod path;
mod performance;
#[cfg(test)]
mod tests;
mod wind_triangle;

use flightdeck_map::flight_plan::approx_magnetic_variation_deg;
use great_circle::LatLon;
use serde::{Deserialize, Serialize};

use crate::aloft::{AloftProvenance, AloftSeries};
use crate::error::NavLogError;
use flight::Flight;

pub use flight::{FlightPhase, TrackPoint};
pub use fuel::{FuelPlan, ReserveRule};
pub use performance::PlanningPerformance;
pub use wind_triangle::{WindTriangle, solve_wind_triangle};

/// One point of the planned route.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteFix {
    /// Identifier shown to the pilot.
    pub ident: String,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// Longitude in degrees.
    pub longitude_deg: f64,
}

impl RouteFix {
    /// Where the fix is.
    #[must_use]
    pub const fn position(&self) -> LatLon {
        LatLon::new(self.latitude_deg, self.longitude_deg)
    }
}

/// Everything a nav log depends on besides the wind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavLogInput {
    /// Route from departure to destination, without the missed approach.
    pub fixes: Vec<RouteFix>,
    /// Departure elevation in feet MSL.
    pub departure_elevation_ft: f64,
    /// Destination elevation in feet MSL.
    pub destination_elevation_ft: f64,
    /// Planned cruise altitude in feet.
    pub cruise_altitude_ft: f64,
    /// Planned take-off time in Unix seconds.
    pub departure_unix: i64,
    /// Aircraft performance.
    pub performance: PlanningPerformance,
    /// Usable fuel at engine start in gallons, when the pilot has entered it.
    #[serde(default)]
    pub fuel_on_board_gal: Option<f64>,
    /// Alternate airport, when one is planned.
    #[serde(default)]
    pub alternate: Option<RouteFix>,
    /// Reserve rule that applies to this flight.
    pub reserve_rule: ReserveRule,
}

/// Mean wind on a leg.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegWind {
    /// Direction the wind blows from, degrees true.
    pub from_true_deg: f64,
    /// Speed in knots.
    pub speed_kt: f64,
    /// Headwind component in knots, negative for a tailwind.
    pub headwind_kt: f64,
    /// Outside air temperature in degrees Celsius.
    pub temperature_c: f64,
}

/// One row of the nav log, flown from `from` to `to`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavLogLeg {
    /// Identifier the leg starts at.
    pub from: String,
    /// Identifier the leg ends at.
    pub to: String,
    /// Great-circle length in nautical miles.
    pub distance_nm: f64,
    /// Magnetic course at the leg midpoint in degrees.
    pub course_magnetic_deg: f64,
    /// Magnetic heading that holds the course in this wind.
    pub heading_magnetic_deg: f64,
    /// Altitude when crossing the end of the leg, in feet.
    pub altitude_ft: f64,
    /// Mean true airspeed in knots.
    pub true_airspeed_kt: f64,
    /// Mean groundspeed in knots.
    pub groundspeed_kt: f64,
    /// Mean wind, absent when the forecast does not cover the whole leg.
    pub wind: Option<LegWind>,
    /// Time on the leg in seconds.
    pub ete_s: f64,
    /// Arrival time at the end of the leg in Unix seconds.
    pub eta_unix: i64,
    /// Fuel used on the leg in gallons.
    pub fuel_gal: f64,
    /// Fuel left at the end of the leg, when fuel on board is known.
    pub fuel_remaining_gal: Option<f64>,
}

/// A point where the flight changes phase.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseChange {
    /// Distance from departure in nautical miles.
    pub distance_nm: f64,
    /// Altitude in feet.
    pub altitude_ft: f64,
    /// Time in Unix seconds.
    pub at_unix: i64,
}

/// How much of the route the wind forecast covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindCoverage {
    /// Every leg has forecast wind.
    Full,
    /// Some legs were computed in still air.
    Partial,
    /// The whole route was computed in still air.
    None,
}

/// A complete nav log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavLog {
    /// Rows in route order.
    pub legs: Vec<NavLogLeg>,
    /// Route length in nautical miles.
    pub distance_nm: f64,
    /// Time from take-off to landing in seconds.
    pub ete_s: f64,
    /// Planned take-off time in Unix seconds.
    pub departure_unix: i64,
    /// Planned landing time in Unix seconds.
    pub arrival_unix: i64,
    /// Mean headwind over the route in knots, negative for a tailwind.
    pub mean_headwind_kt: Option<f64>,
    /// Highest altitude reached in feet; below the planned cruise on short routes.
    pub top_altitude_ft: f64,
    /// End of the climb.
    pub top_of_climb: PhaseChange,
    /// Start of the descent.
    pub top_of_descent: PhaseChange,
    /// Fuel required and available.
    pub fuel: FuelPlan,
    /// Wind forecast coverage.
    pub wind_coverage: WindCoverage,
    /// Forecast used, when any.
    pub winds: Option<AloftProvenance>,
    /// True when climb and descent figures are planning assumptions, not aircraft data.
    pub climb_descent_assumed: bool,
}

/// One candidate cruise altitude, compared on the same route and wind.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AltitudeOption {
    /// Cruise altitude in feet.
    pub altitude_ft: f64,
    /// Time from take-off to landing in seconds.
    pub ete_s: f64,
    /// Trip fuel in gallons.
    pub fuel_gal: f64,
    /// Mean headwind over the route in knots, negative for a tailwind.
    pub mean_headwind_kt: Option<f64>,
    /// Mean outside air temperature at cruise in degrees Celsius, or at the highest point of a
    /// flight that never levels off.
    pub temperature_c: Option<f64>,
    /// False when the route is too short to reach the altitude.
    pub reached: bool,
}

/// A nav log and the path it was computed along.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedFlight {
    /// The nav log.
    pub log: NavLog,
    /// Distance, position, altitude and time along the route.
    pub track: Vec<TrackPoint>,
}

/// Flies `input` through the forecast `winds`.
///
/// Legs without forecast wind are flown in still air and carry no wind, so the caller can say so.
///
/// # Errors
///
/// Returns [`NavLogError`] when the route has fewer than two distinct points, the performance is
/// not usable, or the wind leaves no headway.
pub fn plan_flight(input: &NavLogInput, winds: &AloftSeries) -> Result<PlannedFlight, NavLogError> {
    let flight = Flight::fly(input, winds)?;
    let alternate_gal = input
        .alternate
        .as_ref()
        .map(|alternate| fuel::alternate_fuel_gal(input, alternate, &flight, winds));
    let fuel = FuelPlan::new(input, flight.fuel_gal(), alternate_gal);
    let mut remaining = input
        .fuel_on_board_gal
        .map(|on_board| on_board - input.performance.taxi_fuel_gal);
    let legs: Vec<NavLogLeg> = input
        .fixes
        .windows(2)
        .zip(flight.legs())
        .filter_map(|(pair, flown)| {
            let [from, to] = pair else { return None };
            if let Some(gal) = remaining.as_mut() {
                *gal -= flown.fuel_gal;
            }
            Some(leg_row(from, to, flown, remaining))
        })
        .collect();
    let covered = legs.iter().filter(|leg| leg.wind.is_some()).count();
    let wind_coverage = if covered == 0 {
        WindCoverage::None
    } else if covered == legs.len() {
        WindCoverage::Full
    } else {
        WindCoverage::Partial
    };
    let log = NavLog {
        legs,
        distance_nm: flight.distance_nm(),
        ete_s: flight.ete_s(),
        departure_unix: input.departure_unix,
        arrival_unix: input
            .departure_unix
            .saturating_add(flight.ete_s().round() as i64),
        mean_headwind_kt: flight.mean_headwind_kt(),
        top_altitude_ft: flight.top_altitude_ft(),
        top_of_climb: flight.top_of_climb(),
        top_of_descent: flight.top_of_descent(),
        fuel,
        wind_coverage,
        winds: (wind_coverage != WindCoverage::None)
            .then(|| winds.provenance())
            .flatten(),
        climb_descent_assumed: input.performance.climb_descent_assumed,
    };
    Ok(PlannedFlight {
        log,
        track: flight.into_track(),
    })
}

/// Compares cruise altitudes for the same route, time and wind.
///
/// An altitude the flight cannot be planned at, for example against more wind than airspeed, is
/// left out.
#[must_use]
pub fn compare_altitudes(
    input: &NavLogInput,
    altitudes_ft: &[f64],
    winds: &AloftSeries,
) -> Vec<AltitudeOption> {
    altitudes_ft
        .iter()
        .filter_map(|&altitude_ft| {
            let candidate = NavLogInput {
                cruise_altitude_ft: altitude_ft,
                ..input.clone()
            };
            let flight = Flight::fly(&candidate, winds).ok()?;
            Some(AltitudeOption {
                altitude_ft,
                ete_s: flight.ete_s(),
                fuel_gal: flight.fuel_gal(),
                mean_headwind_kt: flight.mean_headwind_kt(),
                temperature_c: flight
                    .cruise_temperature_c()
                    .or_else(|| flight.top_temperature_c(winds)),
                reached: flight.top_altitude_ft() >= altitude_ft - 1.0,
            })
        })
        .collect()
}

fn leg_row(
    from: &RouteFix,
    to: &RouteFix,
    flown: &leg_sums::FlownLeg,
    fuel_remaining_gal: Option<f64>,
) -> NavLogLeg {
    let variation = approx_magnetic_variation_deg(flown.mid_lat_deg, flown.mid_lon_deg);
    let magnetic = |true_deg: f64| {
        let degrees = (true_deg - variation).rem_euclid(360.0);
        if degrees < 0.5 {
            degrees + 360.0
        } else {
            degrees
        }
    };
    NavLogLeg {
        from: from.ident.clone(),
        to: to.ident.clone(),
        distance_nm: flown.distance_nm,
        course_magnetic_deg: magnetic(flown.course_true_deg),
        heading_magnetic_deg: magnetic(flown.course_true_deg + flown.wind_correction_deg),
        altitude_ft: flown.end_altitude_ft,
        true_airspeed_kt: flown.true_airspeed_kt,
        groundspeed_kt: flown.groundspeed_kt,
        wind: flown.wind,
        ete_s: flown.ete_s,
        eta_unix: flown.end_unix,
        fuel_gal: flown.fuel_gal,
        fuel_remaining_gal,
    }
}
