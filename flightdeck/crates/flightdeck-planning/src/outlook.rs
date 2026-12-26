//! Conditions at one airport, from the station that best speaks for it.

use airmass_core::FlightCategory;
use great_circle::{LatLon, Sphere};
use serde::{Deserialize, Serialize};

use crate::navlog::RouteFix;
use crate::terminal::{Conditions, ExpectedConditions, StationForecast, StationObservation};

/// Farthest station whose observation is offered for an airport without its own.
pub const OBSERVATION_RANGE_NM: f64 = 30.0;
/// Farthest terminal forecast offered. A TAF covers 5 SM around its airport, so anything beyond
/// is guidance and is shown with its distance.
pub const FORECAST_RANGE_NM: f64 = 40.0;
/// How long before its validity a forecast is already offered. Services withdraw a forecast when
/// they issue the next one, which starts up to an hour later.
const FORECAST_LEAD_S: i64 = 3_600;
/// Oldest observation still offered as current.
const OBSERVATION_MAX_AGE_S: i64 = 2 * 3_600;

/// What is known about the weather at an airport at a given time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AirportOutlook {
    /// Airport identifier.
    pub ident: String,
    /// Time the flight is there in Unix seconds.
    pub at_unix: i64,
    /// Nearest current observation.
    pub observed: Option<ObservedOutlook>,
    /// Nearest forecast that covers the time or starts within the hour after it.
    pub forecast: Option<ForecastOutlook>,
    /// Density altitude in feet from the observation.
    pub density_altitude_ft: Option<f64>,
}

/// An observation offered for an airport.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedOutlook {
    /// Reporting station.
    pub station: String,
    /// Distance from the airport in nautical miles.
    pub distance_nm: f64,
    /// Observation time in Unix seconds.
    pub observed_unix: i64,
    /// Flight category.
    pub category: Option<FlightCategory>,
    /// Report text.
    pub raw: String,
    /// Decoded conditions.
    pub conditions: Conditions,
    /// Temperature in degrees Celsius.
    pub temperature_c: Option<f64>,
    /// Dew point in degrees Celsius.
    pub dewpoint_c: Option<f64>,
    /// Altimeter setting in inches of mercury.
    pub altimeter_in_hg: Option<f64>,
}

/// A forecast offered for an airport.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastOutlook {
    /// Station the forecast is for.
    pub station: String,
    /// Distance from the airport in nautical miles.
    pub distance_nm: f64,
    /// Issue time in Unix seconds.
    pub issued_unix: Option<i64>,
    /// Forecast text.
    pub raw: String,
    /// Time the conditions are for in Unix seconds: when the flight is there, or the start of the
    /// forecast if that is later.
    pub expected_at_unix: i64,
    /// Conditions expected at that time.
    pub expected: ExpectedConditions,
}

impl AirportOutlook {
    /// Joins an airport to the nearest useful reports.
    #[must_use]
    pub fn new<'a>(
        airport: &RouteFix,
        elevation_ft: f64,
        at_unix: i64,
        now_unix: i64,
        observations: impl Iterator<Item = &'a StationObservation>,
        forecasts: impl Iterator<Item = &'a StationForecast>,
    ) -> Self {
        let observed = observations
            .filter(|o| (now_unix - o.observed_unix).abs() <= OBSERVATION_MAX_AGE_S)
            .map(|o| (distance_nm(airport, o.latitude_deg, o.longitude_deg), o))
            .filter(|(distance, _)| *distance <= OBSERVATION_RANGE_NM)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let forecast = forecasts
            .filter_map(|f| {
                let distance = distance_nm(airport, f.latitude_deg, f.longitude_deg);
                if distance > FORECAST_RANGE_NM || f.valid_from_unix - at_unix > FORECAST_LEAD_S {
                    return None;
                }
                let expected_at = at_unix.max(f.valid_from_unix);
                Some((distance, f, expected_at, f.at(expected_at)?))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            ident: airport.ident.clone(),
            at_unix,
            density_altitude_ft: observed.and_then(|(_, o)| {
                Some(density_altitude_ft(
                    elevation_ft,
                    o.altimeter_in_hg?,
                    o.temperature_c?,
                ))
            }),
            observed: observed.map(|(distance_nm, o)| ObservedOutlook {
                station: o.station.clone(),
                distance_nm,
                observed_unix: o.observed_unix,
                category: o.conditions.category(),
                raw: o.raw.clone(),
                conditions: o.conditions.clone(),
                temperature_c: o.temperature_c,
                dewpoint_c: o.dewpoint_c,
                altimeter_in_hg: o.altimeter_in_hg,
            }),
            forecast: forecast.map(|(distance_nm, f, expected_at_unix, expected)| {
                ForecastOutlook {
                    station: f.station.clone(),
                    distance_nm,
                    issued_unix: f.issued_unix,
                    raw: f.raw.clone(),
                    expected_at_unix,
                    expected,
                }
            }),
        }
    }

    /// Lowest category to plan for: the forecast at the time, or the observation without one.
    #[must_use]
    pub fn planning_category(&self) -> Option<FlightCategory> {
        self.forecast.as_ref().map_or_else(
            || self.observed.as_ref().and_then(|o| o.category),
            |f| f.expected.worst_category,
        )
    }
}

/// Density altitude in feet from field elevation, altimeter setting and temperature.
#[must_use]
pub fn density_altitude_ft(elevation_ft: f64, altimeter_in_hg: f64, temperature_c: f64) -> f64 {
    let pressure_altitude =
        elevation_ft + 145_366.45 * (1.0 - (altimeter_in_hg / 29.921_26).powf(0.190_284));
    let standard_c = 15.0 - 0.001_981_2 * pressure_altitude;
    pressure_altitude + 118.8 * (temperature_c - standard_c)
}

fn distance_nm(from: &RouteFix, latitude_deg: f64, longitude_deg: f64) -> f64 {
    Sphere::EARTH.distance_nm(from.position(), LatLon::new(latitude_deg, longitude_deg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::{parse_forecasts, parse_observations};

    const NOW: i64 = 1_798_017_300;

    fn solberg(at_unix: i64) -> AirportOutlook {
        let observations = parse_observations(include_bytes!("../fixtures/metar.json")).unwrap();
        let forecasts = parse_forecasts(include_bytes!("../fixtures/taf.json")).unwrap();
        AirportOutlook::new(
            &RouteFix {
                ident: "N51".to_owned(),
                latitude_deg: 40.5829,
                longitude_deg: -74.7366,
            },
            195.0,
            at_unix,
            NOW,
            observations.iter(),
            forecasts.iter(),
        )
    }

    #[test]
    fn a_field_without_reports_uses_the_nearest_station_and_says_how_far() {
        let outlook = solberg(NOW + 3_600);
        let observed = outlook.observed.as_ref().unwrap();
        assert_eq!(observed.station, "KMMU");
        assert!((observed.distance_nm - 19.6).abs() < 0.5, "{observed:?}");
        assert_eq!(outlook.forecast.as_ref().unwrap().station, "KEWR");
        assert_eq!(outlook.planning_category(), Some(FlightCategory::Vfr));
    }

    #[test]
    fn planning_uses_the_forecast_for_the_arrival_not_the_present_weather() {
        // 24 December 06Z: 3SM RA BKN009.
        let outlook = solberg(NOW + 20 * 3_600 + 45 * 60);
        assert_eq!(
            outlook.observed.as_ref().unwrap().category,
            Some(FlightCategory::Vfr)
        );
        assert_eq!(outlook.planning_category(), Some(FlightCategory::Ifr));
    }

    #[test]
    fn a_forecast_about_to_start_is_offered_for_its_first_hour() {
        let forecasts = parse_forecasts(include_bytes!("../fixtures/taf.json")).unwrap();
        let start = forecasts.iter().map(|f| f.valid_from_unix).min().unwrap();
        let before = solberg(start - 60).forecast.unwrap();
        assert_eq!(before.expected_at_unix, start);
        assert_eq!(before.expected, solberg(start).forecast.unwrap().expected);
        assert_eq!(solberg(start - FORECAST_LEAD_S - 1).forecast, None);
        assert_eq!(
            solberg(start + 60).forecast.unwrap().expected_at_unix,
            start + 60
        );
    }

    #[test]
    fn density_altitude_matches_the_published_example() {
        // Standard conditions, then a hot day at a high field.
        assert!((density_altitude_ft(0.0, 29.92, 15.0)).abs() < 5.0);
        let leadville = density_altitude_ft(9_934.0, 30.20, 25.0);
        assert!((leadville - 13_200.0).abs() < 250.0, "{leadville}");
    }
}
