use super::*;
use crate::WindPreset;

#[test]
fn marshall_palmer_visibility_decreases_monotonically_with_dbz() {
    let r0 = reflectivity_dbz_to_precip_rate_mm_h(0.0);
    let r20 = reflectivity_dbz_to_precip_rate_mm_h(20.0);
    let r40 = reflectivity_dbz_to_precip_rate_mm_h(40.0);
    let r55 = reflectivity_dbz_to_precip_rate_mm_h(55.0);
    assert_eq!(r0, 0.0);
    assert!(r20 > 0.2 && r40 > r20 && r55 > r40);

    let v20 = precip_rate_to_visibility_m(r20, 20_000.0);
    let v40 = precip_rate_to_visibility_m(r40, 20_000.0);
    let v55 = precip_rate_to_visibility_m(r55, 20_000.0);
    assert!(v20 > v40 && v40 > v55 && v55 >= 400.0);
}

#[test]
fn nexrad_dbz_grid_drives_storm_core_sampling_and_gpu_packing() {
    let bounds = RegionalWeatherBounds::centered_km(40.6925, -74.1687, 25.0);
    let base = WeatherPreset::Storm.default_conditions(WindPreset::Gale, 0.0);
    let mut dbz = vec![12.0_f32; 16];
    dbz[5] = 56.0;
    dbz[6] = 52.0;
    let grid = RegionalWeatherGrid::from_nexrad_dbz_grid(bounds, 4, 4, &dbz, base, 7);
    assert_eq!(grid.generation(), 7);
    assert_eq!(grid.pack_rgba8_256().len(), 256 * 256 * 4);

    let clear_corner = grid.sample_at(&Geodetic::from_degrees(
        bounds.min_lat_deg,
        bounds.min_lon_deg,
        500.0,
    ));
    let core_pos = Geodetic::from_degrees(
        bounds.min_lat_deg + (bounds.max_lat_deg - bounds.min_lat_deg) / 3.0,
        bounds.min_lon_deg + (bounds.max_lon_deg - bounds.min_lon_deg) / 3.0,
        500.0,
    );
    let storm_core = grid.sample_at(&core_pos);
    assert!(storm_core.reflectivity_dbz > 50.0);
    assert!(storm_core.visibility_m < clear_corner.visibility_m);
    assert!(storm_core.ceiling_m <= clear_corner.ceiling_m);
    let field_sample = grid
        .sample(&core_pos, UtcTime::from_unix_seconds(0.0))
        .expect("storm cloud");
    assert_eq!(field_sample.kind, CloudKind::Convective);
}
