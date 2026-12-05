use std::sync::Arc;

use sim_geo::{Geodetic, UtcTime};
use world_aloft::{AloftLevel, AloftModel, SoundingProfile};
use world_atmosphere::Altitude;
use world_core::{DecimalYear, GeodeticPosition, Ned, ValidityWindow};

use crate::{
    AtmosphereContent, AtmosphereField, EarthCompositeAtmosphere, Nrlmsise00Atmosphere,
    StandardAtmosphere, WeatherState, utc_to_decimal_year,
};

fn build_aloft(utc: UtcTime) -> Arc<AloftModel> {
    let mut store = AloftModel::default();
    let now = utc_to_decimal_year(utc);
    let valid = ValidityWindow {
        from: DecimalYear(now.value() - 0.1),
        until: DecimalYear(now.value() + 0.1),
    };
    let sounding = SoundingProfile::new(
        1,
        Some(GeodeticPosition::wgs84(39.18, -75.53, 0.0)),
        40_000.0,
        valid,
        vec![AloftLevel {
            altitude: Altitude::GeometricMsl(5_000.0),
            temperature_k: 256.0,
            pressure_pa: None,
            wind_ned_m_s: Ned {
                north_m: 15.0,
                east_m: -6.0,
                down_m: 0.4,
            },
            gust_m_s: 3.5,
            turbulence_edr: 0.25,
        }],
    )
    .unwrap();
    store.upsert_sounding(sounding).unwrap();
    Arc::new(store)
}

#[test]
fn composite_column_is_continuous_from_sea_level_to_exosphere() {
    let model = EarthCompositeAtmosphere::standard();
    let utc = UtcTime::from_unix_seconds(1_780_000_000.0);
    let heights = [
        0.0,
        10_000.0,
        32_000.0,
        74_999.0,
        75_000.0,
        85_000.0,
        95_000.0,
        95_001.0,
        250_000.0,
        2_000_000.0,
    ];
    let samples: Vec<_> = heights
        .iter()
        .map(|&h| {
            let pos = Geodetic::from_degrees(39.18, -75.53, h);
            model.sample(&pos, utc).unwrap()
        })
        .collect();
    for pair in samples.windows(2) {
        let Some((&a, &b)) = pair.first().zip(pair.get(1)) else {
            continue;
        };
        assert!(a.temperature_k.is_finite() && b.temperature_k.is_finite());
        assert!(b.pressure_pa <= a.pressure_pa);
    }
    let sample_at = |h: f64| {
        model
            .sample(&Geodetic::from_degrees(39.18, -75.53, h), utc)
            .unwrap()
    };
    let below_low = sample_at(74_999.0);
    let at_low = sample_at(75_000.0);
    let rel_rho_low = (below_low.density_kg_m3 - at_low.density_kg_m3).abs() / at_low.density_kg_m3;
    assert!(rel_rho_low < 1e-3);
    let at_high = sample_at(95_000.0);
    let above_high = sample_at(95_001.0);
    let rel_rho_high =
        (at_high.density_kg_m3 - above_high.density_kg_m3).abs() / at_high.density_kg_m3;
    assert!(rel_rho_high < 1e-3);
    assert!(samples.last().is_some_and(|s| s.density_kg_m3 > 0.0));
}

#[test]
fn composite_preserves_aloft_weather_low_fades_high_and_handles_isa_ceiling() {
    let utc = UtcTime::from_unix_seconds(1_780_000_000.0);
    let aloft = build_aloft(utc);
    let composite = EarthCompositeAtmosphere::new(aloft, Nrlmsise00Atmosphere::quiet());

    let low = composite
        .sample(&Geodetic::from_degrees(39.18, -75.53, 5_000.0), utc)
        .unwrap();
    assert!((low.wind_ned_m_s.x - 15.0).abs() < 1e-6);
    assert!((low.weather.gust_ned_m_s.length() - 3.5).abs() < 1e-6);
    assert!((low.weather.turbulence_edr - 0.25).abs() < 1e-6);

    let high = composite
        .sample(&Geodetic::from_degrees(39.18, -75.53, 55_000.0), utc)
        .unwrap();
    assert_eq!(high.wind_ned_m_s.length(), 0.0);
    assert_eq!(high.weather, WeatherState::CLEAR);

    // StandardAtmosphere returns OutOfRange above 32 km; composite must fall back cleanly.
    let isa_only =
        EarthCompositeAtmosphere::new(Arc::new(StandardAtmosphere), Nrlmsise00Atmosphere::quiet());
    let mid = isa_only
        .sample(&Geodetic::from_degrees(39.18, -75.53, 45_000.0), utc)
        .unwrap();
    assert!(mid.density_kg_m3 > 0.0 && mid.pressure_pa > 0.0);

    let mut bytes_a = Vec::new();
    EarthCompositeAtmosphere::standard().visit_content(&mut |s| bytes_a.extend_from_slice(s));
    let mut bytes_b = Vec::new();
    composite.visit_content(&mut |s| bytes_b.extend_from_slice(s));
    assert_ne!(bytes_a, bytes_b);
}
