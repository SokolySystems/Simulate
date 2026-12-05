use sim_geo::{Geodetic, UtcTime};

use crate::{AtmosphereError, AtmosphereField, VacuumAtmosphere};

use super::{MarsAtmosphere, MarsClimate};

fn geo(height_m: f64) -> Geodetic {
    Geodetic {
        lat_rad: 0.0,
        lon_rad: 0.0,
        height_m,
    }
}

#[test]
fn datum_and_hellas_basin_bounds_verified() {
    let atm = MarsAtmosphere::new();
    let utc = UtcTime::from_unix_seconds(0.0);

    let datum = atm.sample(&geo(0.0), utc).expect("datum");
    assert!((datum.pressure_pa - 610.0).abs() < 1e-9);
    assert!((datum.temperature_k - 214.0).abs() < 1e-9);
    assert!(datum.density_kg_m3 > 0.014 && datum.density_kg_m3 < 0.016);
    assert!(datum.speed_of_sound_m_s > 225.0 && datum.speed_of_sound_m_s < 245.0);

    let hellas = atm.sample(&geo(-8_200.0), utc).expect("hellas");
    assert!(hellas.pressure_pa > 1_100.0);
    assert!(hellas.density_kg_m3 > datum.density_kg_m3);

    assert!(matches!(
        atm.sample(&geo(-9_500.0), utc),
        Err(AtmosphereError::OutOfRange { .. })
    ));
}

#[test]
fn thermosphere_seam_continuity_and_vacuum_fade_verified() {
    let atm = MarsAtmosphere::new();
    let utc = UtcTime::from_unix_seconds(0.0);

    let below_110 = atm.sample(&geo(109_999.99), utc).expect("below 110 km");
    let at_110 = atm.sample(&geo(110_000.0), utc).expect("at 110 km");
    assert!(((at_110.pressure_pa - below_110.pressure_pa) / at_110.pressure_pa).abs() < 1e-5);
    assert!(((at_110.density_kg_m3 - below_110.density_kg_m3) / at_110.density_kg_m3).abs() < 1e-5);

    let space = atm.sample(&geo(200_000.0), utc).expect("200 km");
    let vac = VacuumAtmosphere.sample(&geo(200_000.0), utc).expect("vac");
    assert_eq!(space, vac);
}

#[test]
fn mars_seasonal_pressure_and_global_dust_storm_verified() {
    use crate::content::AtmosphereContent;

    let clear = MarsAtmosphere::new().with_climate(MarsClimate::CLEAR_SPRING);
    let storm = MarsAtmosphere::new().with_climate(MarsClimate::global_dust_storm(4.0));
    let utc = UtcTime::from_unix_seconds(0.0);

    let clear_ground = clear.sample(&geo(0.0), utc).unwrap();
    let storm_ground = storm.sample(&geo(0.0), utc).unwrap();
    assert!(storm_ground.pressure_pa > clear_ground.pressure_pa);
    assert!((storm_ground.weather.dust_optical_depth - 4.0).abs() < 1e-12);

    let clear_mid = clear.sample(&geo(45_000.0), utc).unwrap();
    let storm_mid = storm.sample(&geo(45_000.0), utc).unwrap();
    assert!(storm_mid.density_kg_m3 > clear_mid.density_kg_m3);

    let hash_of = |field: &MarsAtmosphere| {
        let mut bytes = Vec::new();
        field.visit_content(&mut |slice| bytes.extend_from_slice(slice));
        bytes
    };
    assert_ne!(hash_of(&clear), hash_of(&storm));
}
