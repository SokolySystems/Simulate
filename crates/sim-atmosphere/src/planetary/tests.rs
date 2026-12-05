use mbd_core::GasSpecies;
use sim_geo::{Geodetic, UtcTime};

use crate::content::AtmosphereContent;
use crate::{AtmosphereError, AtmosphereField, TitanAtmosphere, VacuumAtmosphere, VenusAtmosphere};

fn geo(height_m: f64) -> Geodetic {
    Geodetic {
        lat_rad: 0.0,
        lon_rad: 0.0,
        height_m,
    }
}

#[test]
fn venus_surface_super_rotation_and_vacuum_fade_verified() {
    let venus = VenusAtmosphere::new();
    let utc = UtcTime::from_unix_seconds(0.0);

    let sfc = venus.sample(&geo(0.0), utc).unwrap();
    assert!((sfc.pressure_pa - 9.21e6).abs() < 1.0);
    assert!((sfc.temperature_k - 737.0).abs() < 1e-9);
    assert!(sfc.density_kg_m3 > 60.0);
    assert!(sfc.composition.mole_fraction(GasSpecies::CO2) > 0.95);

    let cloud = venus.sample(&geo(65_000.0), utc).unwrap();
    assert!(cloud.wind_ned_m_s.y < -90.0);
    assert!(cloud.weather.visibility_m < 5_000.0);

    let vac = venus.sample(&geo(250_000.0), utc).unwrap();
    assert_eq!(vac, VacuumAtmosphere.sample(&geo(250_000.0), utc).unwrap());
    assert!(matches!(
        venus.sample(&geo(-6_000.0), utc),
        Err(AtmosphereError::OutOfRange { .. })
    ));
}

#[test]
fn titan_surface_tropopause_and_content_hash_verified() {
    let titan = TitanAtmosphere::new();
    let utc = UtcTime::from_unix_seconds(0.0);

    let sfc = titan.sample(&geo(0.0), utc).unwrap();
    assert!((sfc.pressure_pa - 1.467e5).abs() < 1.0);
    assert!((sfc.temperature_k - 93.7).abs() < 1e-9);
    assert!((sfc.composition.mole_fraction(GasSpecies::CH4) - 0.05).abs() < 1e-9);
    assert!(sfc.ambient_gas().dynamic_viscosity_pa_s > 0.0);

    let tropo = titan.sample(&geo(42_000.0), utc).unwrap();
    assert!((tropo.temperature_k - 70.4).abs() < 1e-9);
    assert!(tropo.pressure_pa < sfc.pressure_pa);

    let vac = titan.sample(&geo(1_200_000.0), utc).unwrap();
    assert_eq!(
        vac,
        VacuumAtmosphere.sample(&geo(1_200_000.0), utc).unwrap()
    );

    let mut hash_a = Vec::new();
    titan.visit_content(&mut |s| hash_a.extend_from_slice(s));
    assert!(!hash_a.is_empty());
}
