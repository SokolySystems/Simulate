//! Fuel required by the flight and by the reserve rules of 14 CFR 91.151 and 91.167.

use great_circle::Sphere;
use serde::{Deserialize, Serialize};

use super::flight::Flight;
use super::{NavLogInput, RouteFix, solve_wind_triangle};
use crate::aloft::{AloftSeries, SampleAltitude};

/// Legal minimum reserve for the flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReserveRule {
    /// 14 CFR 91.151(a)(1): 30 minutes at normal cruise.
    VfrDay,
    /// 14 CFR 91.151(a)(2): 45 minutes at normal cruise.
    VfrNight,
    /// 14 CFR 91.167: destination, alternate, then 45 minutes at normal cruise.
    Ifr,
}

impl ReserveRule {
    /// Reserve in minutes at normal cruise.
    #[must_use]
    pub const fn minutes(self) -> f64 {
        match self {
            Self::VfrDay => 30.0,
            Self::VfrNight | Self::Ifr => 45.0,
        }
    }

    /// Regulation the reserve comes from.
    #[must_use]
    pub const fn citation(self) -> &'static str {
        match self {
            Self::VfrDay => "14 CFR 91.151(a)(1)",
            Self::VfrNight => "14 CFR 91.151(a)(2)",
            Self::Ifr => "14 CFR 91.167",
        }
    }
}

/// Fuel build-up from engine start to the legal reserve.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuelPlan {
    /// Start, taxi and run-up fuel in gallons.
    pub taxi_gal: f64,
    /// Take-off to landing in gallons.
    pub trip_gal: f64,
    /// Destination to alternate in gallons, when an alternate is planned.
    pub alternate_gal: Option<f64>,
    /// Legal reserve in gallons.
    pub reserve_gal: f64,
    /// Legal reserve in minutes.
    pub reserve_min: f64,
    /// Regulation the reserve comes from.
    pub reserve_citation: String,
    /// Sum of the above in gallons.
    pub required_gal: f64,
    /// Usable fuel at engine start, when entered.
    pub on_board_gal: Option<f64>,
    /// Fuel left after landing at the destination.
    pub landing_gal: Option<f64>,
    /// Cruise endurance left after landing at the destination, in minutes.
    pub landing_endurance_min: Option<f64>,
    /// Fuel on board beyond what is required, negative when short.
    pub margin_gal: Option<f64>,
}

impl FuelPlan {
    pub(super) fn new(input: &NavLogInput, trip_gal: f64, alternate_gal: Option<f64>) -> Self {
        let burn = input.performance.cruise_burn_gph;
        let taxi_gal = input.performance.taxi_fuel_gal;
        let reserve_min = input.reserve_rule.minutes();
        let reserve_gal = burn * reserve_min / 60.0;
        let required_gal = taxi_gal + trip_gal + alternate_gal.unwrap_or(0.0) + reserve_gal;
        let landing_gal = input
            .fuel_on_board_gal
            .map(|on_board| on_board - taxi_gal - trip_gal);
        Self {
            taxi_gal,
            trip_gal,
            alternate_gal,
            reserve_gal,
            reserve_min,
            reserve_citation: input.reserve_rule.citation().to_owned(),
            required_gal,
            on_board_gal: input.fuel_on_board_gal,
            landing_gal,
            landing_endurance_min: landing_gal.map(|gal| gal.max(0.0) / burn * 60.0),
            margin_gal: input
                .fuel_on_board_gal
                .map(|on_board| on_board - required_gal),
        }
    }
}

/// Cruise fuel from the destination to the alternate, in the wind at the top altitude of the flight.
pub(super) fn alternate_fuel_gal(
    input: &NavLogInput,
    alternate: &RouteFix,
    flight: &Flight,
    winds: &AloftSeries,
) -> f64 {
    let Some(destination) = input.fixes.last() else {
        return 0.0;
    };
    let leg = Sphere::EARTH.leg(destination.position(), alternate.position());
    let tas = input.performance.cruise_tas_kt;
    let arrival = input
        .departure_unix
        .saturating_add(flight.ete_s().round() as i64);
    let groundspeed = winds
        .sample(
            destination.latitude_deg,
            destination.longitude_deg,
            SampleAltitude::as_flown(flight.top_altitude_ft()),
            arrival,
        )
        .and_then(|air| {
            solve_wind_triangle(leg.initial_bearing_deg, tas, air.east_kt, air.north_kt)
        })
        .map_or(tas, |triangle| triangle.groundspeed_kt);
    leg.distance_nm() / groundspeed * input.performance.cruise_burn_gph
}
