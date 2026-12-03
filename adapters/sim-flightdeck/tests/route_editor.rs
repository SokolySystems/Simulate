//! Cross-platform shared EFB route-planning tests (`route_editor`).

use sim_flightdeck::route_editor::{
    EARTH_MEAN_RADIUS_M, OptimalInsertDisposition, RouteLegHit, RoutePointCoord,
    format_coordinate_ident, great_circle_distance_m, nearest_route_leg_hit,
    optimal_insertion_index, sanitize_route_ident,
};

#[test]
fn optimal_insertion_appends_under_two_and_inserts_midpoint_between_kewr_n51() {
    let single = [RoutePointCoord {
        lat_deg: 40.6925,
        lon_deg: -74.1687,
    }];
    assert_eq!(
        optimal_insertion_index(&single, 0, 40.5576, -74.7364, false, EARTH_MEAN_RADIUS_M),
        (1, OptimalInsertDisposition::Append)
    );

    let route = [
        RoutePointCoord {
            lat_deg: 40.6925,
            lon_deg: -74.1687,
        },
        RoutePointCoord {
            lat_deg: 40.5576,
            lon_deg: -74.7364,
        },
    ];
    let (idx, disp) =
        optimal_insertion_index(&route, 0, 40.6400, -74.4500, false, EARTH_MEAN_RADIUS_M);
    assert_eq!(idx, 1);
    assert_eq!(disp, OptimalInsertDisposition::InsertBetween { index: 1 });
}

#[test]
fn airport_far_beyond_destination_appends_to_tail() {
    let route = [
        RoutePointCoord {
            lat_deg: 40.6925,
            lon_deg: -74.1687,
        },
        RoutePointCoord {
            lat_deg: 40.5576,
            lon_deg: -74.7364,
        },
    ];
    let (idx, disp) =
        optimal_insertion_index(&route, 0, 39.1295, -75.4660, true, EARTH_MEAN_RADIUS_M);
    assert_eq!(idx, 2);
    assert_eq!(disp, OptimalInsertDisposition::AppendAirportAfterTail);
}

#[test]
fn formatting_and_sanitization_match_ipad_efb_conventions() {
    assert_eq!(format_coordinate_ident(40.64, -74.45), "40.64N/74.45W");
    assert_eq!(
        sanitize_route_ident("40.64n/74.45w", "WPT"),
        "40.64N/74.45W"
    );
    assert_eq!(sanitize_route_ident("   ", "FALLBACK"), "FALLBACK");
    let dist_km =
        great_circle_distance_m(40.6925, -74.1687, 40.5576, -74.7364, EARTH_MEAN_RADIUS_M)
            / 1_000.0;
    assert!((45.0..=55.0).contains(&dist_km));
}

#[test]
fn nearest_route_leg_hit_picks_closest_leg_and_ignores_fix_endpoints() {
    let leg0 = vec![Some([0.0, 0.0]), Some([50.0, 0.0]), Some([100.0, 0.0])];
    let leg1 = vec![
        Some([100.0, 0.0]),
        Some([100.0, 50.0]),
        Some([100.0, 100.0]),
    ];
    let hit = nearest_route_leg_hit(&[leg0.clone(), leg1.clone()], [52.0, 6.0], 18.0);
    assert_eq!(
        hit,
        Some(RouteLegHit {
            leg_index: 0,
            insert_index: 1,
            distance_px: 6.0,
            t: 0.52,
        })
    );
    let second = nearest_route_leg_hit(&[leg0.clone(), leg1.clone()], [104.0, 50.0], 18.0);
    assert_eq!(second.map(|h| (h.leg_index, h.insert_index)), Some((1, 2)));
    // Endpoints (`t < 0.04` or `t > 0.96`) must not steal waypoint clicks.
    assert_eq!(
        nearest_route_leg_hit(std::slice::from_ref(&leg0), [1.0, 1.0], 18.0),
        None
    );
    assert_eq!(
        nearest_route_leg_hit(std::slice::from_ref(&leg0), [99.0, 1.0], 18.0),
        None
    );
    assert_eq!(nearest_route_leg_hit(&[leg0], [50.0, 25.0], 18.0), None);
}
