//! The airport nearest a position, as a guess at where a flight has landed.

use flightbag_core::airport::AerodromeTier;
use flightdeck_ownship::planet::PlanetaryReference;
use great_circle::{LatLon, METRES_PER_NM};

use super::NavdataStore;
use super::builtin_airports::PickedAirport;
use super::simwpt::{CATEGORY_BIT_AIRPORTS, NavPointKind, SimWptIndex};
use super::symbology::{AeroChartStyle, classify_record};

/// An airport farther away than this, 35 NM, says nothing about where the aircraft is.
const MAX_DISTANCE_M: f64 = 35.0 * METRES_PER_NM;

impl NavdataStore {
    /// The airport nearest `point`, a latitude and longitude in degrees, and at most 35 NM away.
    ///
    /// Whether the map shows the airport at some zoom does not matter here. Without valid
    /// navigation data, and outside the area it covers, the built-in airports answer: an airport
    /// does not move when a data cycle ends.
    #[must_use]
    pub fn nearest_airport(
        &self,
        planet: &PlanetaryReference,
        point: (f64, f64),
        now_utc_s: f64,
    ) -> Option<PickedAirport> {
        let (lat_deg, lon_deg) = point;
        if !planet.is_earth_wgs84() || !lat_deg.is_finite() || !lon_deg.is_finite() {
            return None;
        }
        let from_pack = self
            .index
            .as_ref()
            .filter(|_| self.is_valid_at(now_utc_s))
            .and_then(|index| nearest_in_pack(index, planet, point));
        [from_pack, nearest_builtin(planet, point)]
            .into_iter()
            .flatten()
            .min_by(|a, b| a.distance_m.total_cmp(&b.distance_m))
    }
}

fn nearest_in_pack(
    index: &SimWptIndex,
    planet: &PlanetaryReference,
    (lat_deg, lon_deg): (f64, f64),
) -> Option<PickedAirport> {
    let here = LatLon::new(lat_deg, lon_deg);
    let around = planet.sphere().bounds(here, MAX_DISTANCE_M);
    let (west_deg, east_deg) = around.wrapped_sides_deg();
    let airports = flightbag_airports::builtin();
    index
        .query_bbox(
            around.south_deg,
            west_deg,
            around.north_deg,
            east_deg,
            CATEGORY_BIT_AIRPORTS,
        )
        .into_iter()
        .filter(|record| record.kind == NavPointKind::Airport)
        .map(|record| {
            let place = LatLon::new(record.lat_deg, record.lon_deg);
            (planet.sphere().distance_m(here, place), record)
        })
        .filter(|(distance_m, _)| *distance_m <= MAX_DISTANCE_M)
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(distance_m, record)| {
            let airport = classify_record(record, airports, AeroChartStyle::Base);
            PickedAirport {
                ident: airport.ident,
                name: airport.name,
                lat_deg: airport.lat_deg,
                lon_deg: airport.lon_deg,
                distance_m,
            }
        })
}

fn nearest_builtin(
    planet: &PlanetaryReference,
    (lat_deg, lon_deg): (f64, f64),
) -> Option<PickedAirport> {
    let airports = flightbag_airports::builtin();
    let index = airports.nearest(
        lat_deg,
        lon_deg,
        MAX_DISTANCE_M / 1_000.0,
        AerodromeTier::Tier4Minor,
    )?;
    let airport = airports.get(index)?;
    Some(PickedAirport {
        ident: airport.ids.primary.as_str().to_owned(),
        name: airport.name.to_string(),
        lat_deg: airport.lat_deg,
        lon_deg: airport.lon_deg,
        distance_m: planet.sphere().distance_m(
            LatLon::new(lat_deg, lon_deg),
            LatLon::new(airport.lat_deg, airport.lon_deg),
        ),
    })
}

#[cfg(test)]
mod tests;
