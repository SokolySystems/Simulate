use great_circle::METRES_PER_NM;

use super::*;
use crate::flight_plan::models::WaypointKind;

const KEWR: LatLon = LatLon::new(40.692_5, -74.168_7);
const KSFO: LatLon = LatLon::new(37.618_8, -122.375);

fn airport(ident: &str, place: LatLon) -> FlightPlanWaypoint {
    FlightPlanWaypoint {
        ident: ident.to_owned(),
        kind: WaypointKind::Airport,
        latitude_deg: place.lat_deg,
        longitude_deg: place.lon_deg,
        ..FlightPlanWaypoint::default()
    }
}

/// The side view of the direct route from Newark to San Francisco, flown from `own`.
fn side_view(own: LatLon) -> VerticalProfileSnapshot {
    build_vertical_profile_snapshot(&VerticalProfileInput {
        title: "KEWR to KSFO".to_owned(),
        airport_elev_ft: 13.0,
        waypoints: vec![airport("KEWR", KEWR), airport("KSFO", KSFO)],
        active_ident: Some("KSFO".to_owned()),
        body_radius_meters: Sphere::EARTH.radius_m(),
        ownship_lat_deg: Some(own.lat_deg),
        ownship_lon_deg: Some(own.lon_deg),
        ownship_altitude_msl_m: Some(11_000.0),
        terrain_samples: Vec::new(),
        precision_glideslope: true,
        is_preview: false,
    })
    .unwrap()
}

#[test]
fn an_aircraft_on_a_long_leg_is_in_the_side_view() {
    let whole_nm = Sphere::EARTH.distance_nm(KEWR, KSFO);
    let leg = Arc::between(KEWR, KSFO);
    for flown in [0.1, 0.25, 0.5, 0.75, 0.9] {
        let view = side_view(leg.at(leg.length_rad() * flown));
        let shown_nm = view.ownship_distance_nm.unwrap_or(f64::NAN);
        assert!(
            (shown_nm - whole_nm * flown).abs() < 1e-6,
            "{flown} of the leg: {shown_nm} of {whole_nm} NM"
        );
    }
}

#[test]
fn an_aircraft_beside_the_leg_is_shown_abeam_until_it_is_too_far_off() {
    let leg = Arc::between(KEWR, KSFO);
    let middle = leg.at(leg.length_rad() / 2.0);
    let course = middle.initial_bearing_deg(KSFO);
    let beside = |nm: f64| Sphere::EARTH.destination(middle, course + 90.0, nm * METRES_PER_NM);
    let abeam_nm = Sphere::EARTH.distance_nm(KEWR, middle);
    let near = side_view(beside(8.0)).ownship_distance_nm.unwrap();
    assert!((near - abeam_nm).abs() < 0.05, "{near}, {abeam_nm}");
    assert_eq!(side_view(beside(12.0)).ownship_distance_nm, None);
}

#[test]
fn terrain_is_sampled_under_the_way_that_is_flown() {
    let route = [airport("KEWR", KEWR), airport("KSFO", KSFO)];
    let samples = along_track_sample_coordinates(&route, Sphere::EARTH.radius_m(), 5);
    let leg = Arc::between(KEWR, KSFO);
    assert_eq!(samples.len(), 5);
    for sample in samples {
        let place = LatLon::new(sample.latitude_deg, sample.longitude_deg);
        let away_m = Sphere::EARTH.metres(leg.nearest(place).away_rad);
        assert!(away_m < 1.0, "{} NM: {away_m} m", sample.distance_nm);
        let flown_nm = Sphere::EARTH.distance_nm(KEWR, place);
        assert!((flown_nm - sample.distance_nm).abs() < 1e-6);
    }
}
