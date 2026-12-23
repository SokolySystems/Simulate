//! The data-link weather against the weather it observes.

use glam::DVec3;
use sim_atmosphere::{AtmosphereError, AtmosphereField, AtmosphereSample};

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

#[test]
fn a_broadcast_arrives_whole_with_the_weather_it_observed() {
    let world = World::default();
    let mut link = DataLink::default();
    let mut steps = 0;
    let weather = loop {
        let utc_s = START_UNIX_S + f64::from(steps) * STEP_S;
        steps += 1;
        assert!(steps < 200, "the broadcast never came to an end");
        if let Some(weather) = link.listen(FIELD, utc_s, &Front, &world) {
            break weather;
        }
    };
    let metar = weather.metars.iter().find(|m| m.ident == "KTST").unwrap();
    assert_eq!(metar.wind_deg.unwrap().round(), 225.0);
    assert_eq!(metar.wind_kt.round(), 20.0);
    assert_eq!(metar.ceiling_ft, Some(2_000.0));
    assert!(metar.text.starts_with("METAR KTST 02"), "{}", metar.text);
    for part in ["23020KT", "3SM", "OVC020", "M02", "A2983"] {
        assert!(metar.text.contains(part), "{part} in {}", metar.text);
    }
    let picture = weather.precipitation.unwrap();
    let level = |lon_deg: f64| {
        let column = ((lon_deg - picture.south_west.lon_deg) / picture.cell_lon_deg) as usize;
        let row = ((FIELD.lat_deg - picture.south_west.lat_deg) / picture.cell_lat_deg) as usize;
        picture.levels[row * usize::from(picture.columns) + column]
    };
    assert_eq!(
        [level(FIELD.lon_deg - 0.5), level(FIELD.lon_deg + 0.5)],
        [0, 8]
    );
}

#[test]
fn a_held_broadcast_grows_old_until_the_next_is_complete() {
    let world = World::default();
    let mut link = DataLink::default();
    let mut oldest = 0.0_f64;
    let mut ages = Vec::new();
    for step in 0..(200.0 / STEP_S) as u32 {
        let utc_s = START_UNIX_S + f64::from(step) * STEP_S;
        if let Some(weather) = link.listen(FIELD, utc_s, &Front, &world) {
            let age = weather.precipitation.unwrap().age_min;
            oldest = oldest.max(age);
            ages.push(age);
        }
    }
    assert!(
        (2.0..2.2).contains(&oldest),
        "{oldest} minutes at the oldest"
    );
    assert!(
        ages.windows(2).any(|pair| pair[1] < pair[0]),
        "a new broadcast replaced it"
    );
}
