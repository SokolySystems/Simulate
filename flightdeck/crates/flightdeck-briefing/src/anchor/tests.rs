use super::*;

const KEWR: LatLon = LatLon::new(40.692_5, -74.168_7);
const KSFO: LatLon = LatLon::new(37.618_8, -122.375);
const KSAN: LatLon = LatLon::new(32.733_6, -117.189_7);

fn route(places: &[LatLon]) -> Vec<BriefingRouteWaypoint> {
    places
        .iter()
        .map(|place| BriefingRouteWaypoint {
            ident: String::new(),
            latitude_deg: place.lat_deg,
            longitude_deg: place.lon_deg,
        })
        .collect()
}

#[test]
fn a_notice_beside_a_long_leg_is_placed_where_the_flight_passes_it() {
    let leg = Arc::between(KEWR, KSFO);
    let abeam = leg.at(leg.length_rad() / 2.0);
    let course = abeam.initial_bearing_deg(KSFO);
    let place = Sphere::EARTH.destination(abeam, course + 90.0, 20.0 * METRES_PER_NM);
    let (along_nm, cross_nm, bearing_deg) = project_point_onto_route(place, &route(&[KEWR, KSFO]));
    let half_nm = Sphere::EARTH.distance_nm(KEWR, KSFO) / 2.0;
    assert!((along_nm - half_nm).abs() < 0.1, "{along_nm}, {half_nm}");
    assert!((cross_nm - 20.0).abs() < 0.1, "{cross_nm}");
    assert!((bearing_deg - KEWR.initial_bearing_deg(KSFO)).abs() < 1e-9);
}

#[test]
fn a_notice_at_the_end_of_the_route_counts_all_legs() {
    let route = route(&[KEWR, KSFO, KSFO, KSAN]);
    let whole_nm = Sphere::EARTH.distance_nm(KEWR, KSFO) + Sphere::EARTH.distance_nm(KSFO, KSAN);
    let (along_nm, cross_nm, bearing_deg) = project_point_onto_route(KSAN, &route);
    assert!((along_nm - whole_nm).abs() < 1e-6 && cross_nm < 1e-6);
    assert!((bearing_deg - KSFO.initial_bearing_deg(KSAN)).abs() < 1e-9);
    assert!((total_route_length_nm(&route) - whole_nm).abs() < 1e-9);
}
