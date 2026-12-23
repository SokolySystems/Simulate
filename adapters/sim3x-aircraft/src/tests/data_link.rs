//! The data-link weather against the weather it observes.

use glam::DVec3;
use sim_atmosphere::{AtmosphereError, AtmosphereField, AtmosphereSample};

use sim3x_avionics::sensed::{AloftStation, Weather, WeatherProduct};

use super::*;
use crate::data_link::DataLink;

/// A south-west wind of twenty knots, low cloud, and rain east of the airport.
struct Front;

impl AtmosphereField for Front {
    fn sample(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let mut sample = GeoidStandardAtmosphere::new().sample(position, utc)?;
        sample.wind_ned_m_s =
            DVec3::new(1.0, 1.0, 0.0) * (20.0 * 1_852.0 / 3_600.0 / 2.0_f64.sqrt());
        sample.weather.visibility_m = 4_828.0;
        sample.weather.sea_level_pressure_pa = 101_000.0;
        sample.weather.dewpoint_k = 271.15;
        let height_ft = position.height_m * FEET_PER_METRE;
        if (1_500.0..4_000.0).contains(&height_ft) {
            sample.weather.liquid_water_content_kg_m3 = 3.0e-4;
        }
        if position.lon_rad.to_degrees() > FIELD.lon_deg {
            sample.weather.radar_reflectivity_dbz = 42.0;
        }
        Ok(sample)
    }
}

/// What the receiver holds after `minutes`, each step of the avionics heard.
fn heard_for(link: &mut DataLink, from_s: f64, minutes: f64) -> Weather {
    let world = World::default();
    let steps = (minutes * 60.0 / STEP_S) as u32;
    (0..=steps).fold(Weather::default(), |_, step| {
        let utc_s = from_s + f64::from(step) * STEP_S;
        link.listen(FIELD, utc_s, &Front, &world)
    })
}

#[test]
fn what_the_stations_observe_is_received() {
    let weather = heard_for(&mut DataLink::default(), START_UNIX_S, 1.0);
    let metar = weather.metars.iter().find(|m| m.ident == "KTST").unwrap();
    assert_eq!(metar.wind_deg.unwrap().round(), 225.0);
    assert_eq!(metar.wind_kt.round(), 20.0);
    assert_eq!(metar.ceiling_ft, Some(2_000.0));
    assert!(metar.text.starts_with("METAR KTST 02"), "{}", metar.text);
    for part in ["23020KT", "3SM", "OVC020", "M02", "A2983"] {
        assert!(metar.text.contains(part), "{part} in {}", metar.text);
    }
}

#[test]
fn a_day_that_does_not_change_is_forecast_as_it_is() {
    let weather = heard_for(&mut DataLink::default(), START_UNIX_S, 1.0);
    let forecast = weather.forecasts.iter().find(|f| f.ident == "KTST");
    // 1 783 000 000 s is the second of July 2026, 13:46.
    let text = &forecast.unwrap().text;
    assert_eq!(text, "TAF KTST 021346Z 0213/0313 23020KT 3SM OVC020");
}

#[test]
fn the_radars_sort_the_echoes_as_the_broadcast_does() {
    let weather = heard_for(&mut DataLink::default(), START_UNIX_S, 1.0);
    let (west, east) = (FIELD.moved(270.0, 25.0), FIELD.moved(90.0, 25.0));
    for radar in [weather.regional, weather.national] {
        let picture = radar.newest.unwrap();
        // Forty-two decibels lie in the fourth of the seven levels.
        assert_eq!([picture.at(west), picture.at(east)], [Some(0), Some(4)]);
    }
}

#[test]
fn the_air_aloft_is_forecast_from_the_surface_up() {
    let weather = heard_for(&mut DataLink::default(), START_UNIX_S, 1.0);
    let near = |station: &&AloftStation| station.at.distance_nm(FIELD) < 40.0;
    let station = weather.aloft.of.iter().find(near).unwrap();
    let altitudes: Vec<f64> = station.levels.iter().map(|l| l.altitude_ft).collect();
    assert_eq!(altitudes.first(), Some(&0.0));
    assert_eq!(altitudes.last(), Some(&42_000.0));
    let level = station.levels.iter().find(|l| l.altitude_ft == 9_000.0);
    let level = level.unwrap();
    assert_eq!(
        [level.from_deg.round(), level.speed_kt.round()],
        [225.0, 20.0]
    );
    // The standard atmosphere is two degrees colder for each thousand feet.
    assert!(
        (level.temperature_c + 2.8).abs() < 0.3,
        "{}",
        level.temperature_c
    );
}

#[test]
fn the_clouds_are_as_high_as_the_highest_water() {
    let weather = heard_for(&mut DataLink::default(), START_UNIX_S, 1.0);
    let tops = weather.cloud_tops.unwrap().at(FIELD).unwrap();
    assert_eq!(f64::from(tops) * Weather::TOPS_STEP_FT, 3_000.0);
}

#[test]
fn nothing_is_told_of_what_no_station_can_see() {
    let weather = heard_for(&mut DataLink::default(), START_UNIX_S, 1.0);
    let unknown = [
        WeatherProduct::Sigmet,
        WeatherProduct::Airmet,
        WeatherProduct::CentreAdvisory,
        WeatherProduct::FlightRestriction,
        WeatherProduct::PilotReport,
        WeatherProduct::Notam,
        WeatherProduct::Lightning,
        WeatherProduct::Turbulence,
        WeatherProduct::Icing,
    ];
    for product in unknown {
        assert_eq!(weather.age_min(product), None, "{product:?}");
    }
}

#[test]
fn every_product_grows_old_until_it_is_sent_again() {
    let world = World::default();
    let mut link = DataLink::default();
    let products = [
        WeatherProduct::RegionalRadar,
        WeatherProduct::Metar,
        WeatherProduct::Taf,
        WeatherProduct::NationalRadar,
        WeatherProduct::Aloft,
        WeatherProduct::CloudTops,
    ];
    let mut oldest = products.map(|_| 0.0_f64);
    for step in 0..(31.0 * 60.0 / STEP_S) as u32 {
        let utc_s = START_UNIX_S + f64::from(step) * STEP_S;
        let weather = link.listen(FIELD, utc_s, &Front, &world);
        for (oldest, product) in oldest.iter_mut().zip(products) {
            *oldest = weather.age_min(product).unwrap_or(0.0).max(*oldest);
        }
    }
    for (oldest, product) in oldest.into_iter().zip(products) {
        let every = product.sent_every_min();
        // The pieces take a few seconds to come in, and one product waits for another.
        assert!(
            (every - 0.1..every + 0.5).contains(&oldest),
            "{product:?}: {oldest}"
        );
    }
}

#[test]
fn going_back_in_time_forgets_what_was_observed_later() {
    let mut link = DataLink::default();
    heard_for(&mut link, START_UNIX_S, 1.0);
    let world = World::default();
    let weather = link.listen(FIELD, START_UNIX_S - 600.0, &Front, &world);
    assert_eq!(weather, Weather::default());
}
