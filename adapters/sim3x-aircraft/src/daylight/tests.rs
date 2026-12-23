use super::{clear_sky_lux, on_the_panel_lux, sun_height_deg};
use sim_geo::Geodetic;

/// The equinox of March 2026, 14:46 UTC.
const EQUINOX_UTC_S: f64 = 1_774_017_960.0;

#[test]
fn the_sun_stands_where_the_almanac_puts_it() {
    // At an equinox the sun is overhead on the equator where it is noon, less the seven and
    // a half minutes the sundial is behind the clock.
    let noon_lon = (12.0 - (14.0 + 46.0 / 60.0)) * 15.0 + 7.5 / 4.0;
    let below = sun_height_deg(Geodetic::from_degrees(0.0, noon_lon, 0.0), EQUINOX_UTC_S);
    assert!(below > 89.7, "{below}");
    let pole = sun_height_deg(Geodetic::from_degrees(90.0, 0.0, 0.0), EQUINOX_UTC_S);
    assert!(pole.abs() < 0.05, "{pole}");
}

#[test]
fn daylight_falls_from_noon_through_twilight_to_night() {
    let known = [(90.0, 1.29e5), (0.0, 759.0), (-6.0, 3.4), (-12.0, 0.008)];
    for (height, lux) in known {
        let found = clear_sky_lux(height);
        assert!((found / lux - 1.0).abs() < 0.05, "{height}: {found}");
    }
    let mut last = f64::INFINITY;
    for tenth in (-250..=900).rev() {
        let lux = clear_sky_lux(f64::from(tenth) / 10.0);
        assert!(lux <= last * 1.02, "{tenth}: {lux} after {last}");
        last = lux;
    }
    assert!(last < 1e-9);
}

#[test]
fn the_panel_is_light_at_noon_and_dark_at_midnight() {
    let place = Geodetic::from_degrees(39.7, -75.6, 1_000.0);
    // Noon and midnight, local time, of the 21st of June 2026.
    let noon = on_the_panel_lux(place, 1_782_061_200.0);
    let midnight = on_the_panel_lux(place, 1_782_018_000.0);
    assert!(noon > 5_000.0 && midnight < 0.01, "{noon} {midnight}");
}
