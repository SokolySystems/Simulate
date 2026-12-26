use super::*;
use great_circle::{EARTH_MEAN_RADIUS_M, LatLon, Sphere};

const EARTH_M: f64 = EARTH_MEAN_RADIUS_M;

fn morristown(right_points: f64, down_points: f64, map_bearing_deg: f64) -> LegFraming {
    LegFraming {
        latitude_deg: 40.799,
        longitude_deg: -74.415,
        leg_length_nm: 5.0,
        leg_length_points: 100.0,
        right_points,
        down_points,
        map_bearing_deg,
        body_radius_m: EARTH_M,
    }
}

/// Where a map drawn like the view shows a place, right of and below its middle in points.
fn on_screen(view: &MapView, map_bearing_deg: f64, lat_deg: f64, lon_deg: f64) -> (f64, f64) {
    let middle = LatLon::new(view.latitude_deg, view.longitude_deg);
    let leg = Sphere::EARTH.leg(middle, LatLon::new(lat_deg, lon_deg));
    let parallel_m = TAU * EARTH_M * lat_deg.to_radians().cos();
    let points = leg.distance_m / (parallel_m / (TILE_POINTS * view.zoom.exp2()));
    let (sin, cos) = (leg.initial_bearing_deg - map_bearing_deg)
        .to_radians()
        .sin_cos();
    (points * sin, -points * cos)
}

#[test]
fn the_point_lands_where_asked_whichever_way_the_map_is_turned() {
    for bearing in [0.0, 45.0, 90.0, 200.0, 359.0] {
        for (right, down) in [(0.0, 0.0), (0.0, 150.0), (180.0, 0.0), (-60.0, -90.0)] {
            let framing = morristown(right, down, bearing);
            let view = frame_leg(&framing).unwrap();
            let (x, y) = on_screen(&view, bearing, 40.799, -74.415);
            assert!(
                (x - right).abs() < 0.5 && (y - down).abs() < 0.5,
                "map up {bearing}°: wanted {right}, {down}, got {x:.2}, {y:.2}"
            );
        }
    }
}

#[test]
fn the_leg_gets_its_length_on_the_screen() {
    let view = frame_leg(&morristown(0.0, 0.0, 0.0)).unwrap();
    let start = Sphere::EARTH.destination(LatLon::new(40.799, -74.415), 270.0, 5.0 * METRES_PER_NM);
    let (x, y) = on_screen(&view, 0.0, start.lat_deg, start.lon_deg);
    assert!((x.hypot(y) - 100.0).abs() < 0.5, "{}", x.hypot(y));
}

#[test]
fn extreme_legs_stop_at_the_zoom_limits_and_still_land_where_asked() {
    for (leg_length_nm, zoom) in [(0.01, MAX_ZOOM), (20_000.0, MIN_ZOOM)] {
        let framing = LegFraming {
            leg_length_nm,
            ..morristown(0.0, 0.0, 0.0)
        };
        let view = frame_leg(&framing).unwrap();
        assert!((view.zoom - zoom).abs() < 1e-9);
        assert!((view.latitude_deg - 40.799).abs() < 1e-9);
    }
}

#[test]
fn the_middle_of_the_map_may_be_across_the_date_line() {
    let framing = LegFraming {
        longitude_deg: 179.99,
        ..morristown(-200.0, 0.0, 0.0)
    };
    let view = frame_leg(&framing).unwrap();
    assert!((-180.0..-179.5).contains(&view.longitude_deg), "{view:?}");
}

#[test]
fn what_cannot_be_shown_gives_no_view() {
    let good = morristown(0.0, 0.0, 0.0);
    for bad in [
        LegFraming {
            latitude_deg: 88.0,
            ..good
        },
        LegFraming {
            longitude_deg: f64::NAN,
            ..good
        },
        LegFraming {
            leg_length_nm: 0.0,
            ..good
        },
        LegFraming {
            leg_length_points: -1.0,
            ..good
        },
        LegFraming {
            body_radius_m: 0.0,
            ..good
        },
    ] {
        assert_eq!(frame_leg(&bad), None, "{bad:?}");
    }
}
