use sim_geo::{BodyEllipsoid, LocalFrame};
use sim_maplibre::MARS_RENDER_BODY;
use sim_scenery::position_to_geodetic;

use super::{
    ConformalSurface, assert_banked_ellipsoid_alignment, assert_banked_sphere_alignment,
    hud_runway, planetary_strip,
};

#[test]
fn martian_hud_runway_aligns_on_both_mars_sphere_and_oblate_mars_ellipsoid() {
    let mars = BodyEllipsoid::MARS_IAU;
    // Jezero Crater sits at ~-2,550 m below the Martian datum, with 1.19% equatorial N/M
    // oblateness (nearly 2x Earth's). Both rendering surfaces must align sub-pixel, while
    // differing by ~10+ m at 3 NM as required by their distinct geometries.
    let rwy = planetary_strip(
        mars,
        18.4446,
        77.4509,
        -2_550.0,
        55.0_f64.to_radians(),
        1_800.0,
    );
    let sphere_surface = ConformalSurface::GlobeSphere {
        physics: mars,
        render_body: MARS_RENDER_BODY,
    };
    let ellip_surface = ConformalSurface::ellipsoid(mars);

    for range_m in [280.0_f64, 950.0, 5_556.0] {
        assert_banked_sphere_alignment("MARS", "06", sphere_surface, None, &rwy, range_m);
        assert_banked_ellipsoid_alignment("MARS", "06", ellip_surface, &rwy, range_m);
    }

    let thr_geo = position_to_geodetic(rwy.threshold);
    let thr_local = LocalFrame::at(&thr_geo);
    let (sb, cb) = rwy.true_bearing_rad.sin_cos();
    let eye_fixed = mars.geodetic_to_fixed(&thr_geo)
        - (thr_local.north() * cb + thr_local.east() * sb) * 5_556.0
        + thr_local.up() * 300.0;
    let on_sphere = hud_runway(eye_fixed, sphere_surface, None, &rwy);
    let on_ellip = hud_runway(eye_fixed, ellip_surface, None, &rwy);
    let lateral_diff_m = (on_sphere.threshold_m[1] - on_ellip.threshold_m[1]).abs();
    assert!(
        lateral_diff_m > 10.0,
        "Mars 1.19% oblateness must separate sphere vs ellipsoid by >10 m at 3 NM (got {lateral_diff_m:.2} m)"
    );
}
