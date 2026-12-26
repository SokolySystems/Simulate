use super::*;

#[test]
fn a_pan_moves_the_centre_as_far_as_the_hand() {
    for (lat_deg, lon_deg) in [
        (40.69, -74.17),
        (88.5, 10.0),
        (51.9, 179.99),
        (-77.8, -179.99),
    ] {
        for (east_m, north_m) in [(10_000.0, 0.0), (0.0, -10_000.0), (6_000.0, 8_000.0)] {
            let mut state = SsiState {
                center_lat_deg: lat_deg,
                center_lon_deg: lon_deg,
                ..SsiState::default()
            };
            state.pan_geo(east_m, north_m);
            let moved = Sphere::EARTH.leg(
                LatLon::new(lat_deg, lon_deg),
                LatLon::new(state.center_lat_deg, state.center_lon_deg),
            );
            let (north, east) = moved.north_east_m();
            assert!(
                (east - east_m).abs() < 1.0,
                "{lat_deg} {lon_deg}: {east} m east"
            );
            assert!(
                (north - north_m).abs() < 1.0,
                "{lat_deg} {lon_deg}: {north} m north"
            );
            assert!((-180.0..=180.0).contains(&state.center_lon_deg));
        }
    }
}
