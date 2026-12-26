use core::f64::consts::{FRAC_PI_2, PI};

use super::*;

/// Two airports whose distance, course and crossing courses the Aviation Formulary by Ed Williams
/// works out as examples.
const LAX: LatLon = LatLon::new(33.95, -118.4);
const JFK: LatLon = LatLon::new(40.0 + 38.0 / 60.0, -(73.0 + 47.0 / 60.0));

const NORTH_POLE: LatLon = LatLon::new(90.0, 0.0);
const NO_PLACE: LatLon = LatLon::new(f64::NAN, 0.0);

fn assert_close(got: f64, want: f64, within: f64) {
    assert!((got - want).abs() <= within, "{got} is not {want}");
}

fn assert_same_place(got: LatLon, want: LatLon) {
    assert!(got.central_angle_rad(want) < 1.0e-12, "{got:?} {want:?}");
}

#[test]
fn distance_and_course_match_the_worked_example() {
    assert_close(LAX.central_angle_rad(JFK), 0.623_585, 5.0e-7);
    assert_close(LAX.initial_bearing_deg(JFK).to_radians(), 1.150_035, 5.0e-7);
}

#[test]
fn offset_from_a_leg_matches_the_law_of_cosines_and_is_positive_to_the_right() {
    let place = LatLon::new(34.5, -116.5);
    let offset = Arc::between(LAX, JFK).offset(place);
    assert_close(offset.right_rad, 0.002_167_778_165, 1.0e-12);
    assert_close(offset.along_rad, 0.028_969_104_871, 1.0e-12);
    assert!(Sphere::EARTH.cross_track_m(LAX, JFK, place) > 0.0);
    assert!(Sphere::EARTH.cross_track_m(JFK, LAX, place) < 0.0);
}

#[test]
fn courses_meet_where_the_worked_example_says_and_only_ahead() {
    let (reo, bke) = (LatLon::new(42.600, -117.866), LatLon::new(44.840, -117.806));
    let within = 45.0_f64.to_radians();
    let met = courses_meet(reo, 51.0, bke, 137.0, within).expect("they cross");
    assert_close(met.lat_deg, 43.572, 5.0e-4);
    assert_close(met.lon_deg, -116.189, 5.0e-4);
    assert_eq!(courses_meet(reo, 231.0, bke, 317.0, within), None);
    assert_eq!(courses_meet(reo, 51.0, bke, 137.0, 0.001), None);
    assert_eq!(courses_meet(NORTH_POLE, 51.0, bke, 137.0, PI), None);
}

#[test]
fn the_same_course_from_two_places_on_it_meets_nowhere() {
    let ahead = LAX.beyond(66.0, 0.1);
    let course = (ahead.initial_bearing_deg(LAX) + 180.0).rem_euclid(360.0);
    assert_eq!(courses_meet(LAX, 66.0, ahead, course, 1.0), None);
}

#[test]
fn a_course_and_distance_lead_back_to_the_place() {
    let places = [
        LAX,
        JFK,
        LatLon::new(-41.3, 174.8),
        LatLon::new(65.0, -179.9),
        LatLon::new(89.9, 30.0),
        LatLon::new(-0.001, 0.001),
    ];
    for from in places {
        for to in places {
            let leg = Sphere::EARTH.leg(from, to);
            let there = Sphere::EARTH.destination(from, leg.initial_bearing_deg, leg.distance_m);
            assert_close(Sphere::EARTH.distance_m(there, to), 0.0, 1.0e-5);
            assert!((-180.0..180.0).contains(&there.lon_deg), "{there:?}");
        }
    }
}

#[test]
fn a_leg_over_the_date_line_is_the_short_way() {
    let (east, west) = (LatLon::new(0.0, 179.5), LatLon::new(0.0, -179.5));
    let leg = Sphere::EARTH.leg(east, west);
    assert_close(leg.distance_m, EARTH_MEAN_RADIUS_M.to_radians(), 1.0e-6);
    assert_close(leg.initial_bearing_deg, 90.0, 1.0e-9);
    assert_close(
        Sphere::EARTH.leg(west, east).initial_bearing_deg,
        270.0,
        1.0e-9,
    );
}

#[test]
fn a_centimetre_and_half_the_world_are_both_exact() {
    let near = Sphere::EARTH.destination(JFK, 30.0, 0.01);
    assert_close(Sphere::EARTH.distance_m(JFK, near), 0.01, 1.0e-8);
    let opposite = LatLon::new(-JFK.lat_deg, JFK.lon_deg + 180.0);
    assert_close(JFK.central_angle_rad(opposite), PI, 1.0e-7);
    let pole = LatLon::new(0.0, 12.0).beyond(0.0, FRAC_PI_2);
    assert_close(pole.lat_deg, 90.0, 1.0e-12);
}

#[test]
fn an_arc_holds_its_ends_and_bends_towards_the_pole() {
    let (newark, francisco) = (LatLon::new(40.69, -74.17), LatLon::new(37.62, -122.38));
    let arc = Arc::between(newark, francisco);
    assert_close(
        arc.length_rad(),
        newark.central_angle_rad(francisco),
        1.0e-12,
    );
    assert_same_place(arc.at(0.0), newark);
    assert_same_place(arc.at(arc.length_rad()), francisco);
    let halfway = arc.at(arc.length_rad() * 0.5);
    assert!(halfway.lat_deg > 41.0, "{halfway:?}");
    assert_close(arc.offset(halfway).right_rad, 0.0, 1.0e-12);
}

#[test]
fn the_nearest_part_of_an_arc_is_abeam_or_an_end() {
    let arc = Arc::between(LatLon::new(0.0, 0.0), LatLon::new(0.0, 10.0));
    let degree = 1.0_f64.to_radians();
    let abeam = arc.nearest(LatLon::new(1.0, 4.0));
    assert_close(abeam.along_rad, 4.0 * degree, 1.0e-12);
    assert_close(abeam.away_rad, degree, 1.0e-12);
    let before = arc.nearest(LatLon::new(0.0, -3.0));
    assert_close(before.along_rad, 0.0, 0.0);
    assert_close(before.away_rad, 3.0 * degree, 1.0e-12);
    let beyond = arc.nearest(LatLon::new(0.0, 12.0));
    assert_close(beyond.along_rad, 10.0 * degree, 1.0e-12);
    assert_close(beyond.away_rad, 2.0 * degree, 1.0e-12);
}

#[test]
fn arcs_cross_only_between_their_ends() {
    let along = Arc::between(LatLon::new(0.0, 0.0), LatLon::new(0.0, 10.0));
    let across = Arc::between(LatLon::new(-1.0, 4.0), LatLon::new(1.0, 4.0));
    let aside = Arc::between(LatLon::new(-1.0, 14.0), LatLon::new(1.0, 14.0));
    let at = along.crossing_rad(&across).expect("they cross");
    assert_close(at, 4.0_f64.to_radians(), 1.0e-12);
    assert_eq!(along.crossing_rad(&aside), None);
    assert_eq!(along.crossing_rad(&along), None);
}

#[test]
fn an_arc_without_length_is_its_place() {
    let arc = Arc::between(LAX, LAX);
    let to_jfk = LAX.central_angle_rad(JFK);
    assert_close(arc.length_rad(), 0.0, 0.0);
    assert_same_place(arc.at(0.0), LAX);
    assert_close(arc.nearest(JFK).away_rad, to_jfk, 1.0e-12);
    assert_close(arc.offset(JFK).along_rad, to_jfk, 1.0e-12);
    assert_close(arc.offset(JFK).right_rad, 0.0, 0.0);
    assert_close(Sphere::EARTH.leg(LAX, LAX).initial_bearing_deg, 0.0, 0.0);
}

#[test]
fn a_move_north_and_east_is_a_course_and_distance() {
    let moved = Sphere::EARTH.moved(JFK, 3_000.0, 4_000.0);
    let leg = Sphere::EARTH.leg(JFK, moved);
    assert_close(leg.distance_m, 5_000.0, 1.0e-6);
    assert_close(leg.initial_bearing_deg, 53.130_102, 1.0e-6);
    let (north_m, east_m) = leg.north_east_m();
    assert_close(north_m, 3_000.0, 1.0e-6);
    assert_close(east_m, 4_000.0, 1.0e-6);
    assert_same_place(Sphere::EARTH.moved(JFK, 0.0, 0.0), JFK);
}

#[test]
fn a_coordinate_that_is_not_a_number_is_never_a_match() {
    assert!(NO_PLACE.central_angle_rad(JFK).is_nan());
    assert!(Sphere::EARTH.distance_m(JFK, NO_PLACE).is_nan());
    assert!(Sphere::EARTH.cross_track_m(NO_PLACE, LAX, JFK).is_nan());
    assert!(Arc::between(LAX, JFK).nearest(NO_PLACE).away_rad.is_nan());
    for arc in [Arc::between(LAX, NO_PLACE), Arc::between(NO_PLACE, LAX)] {
        assert!(arc.nearest(JFK).away_rad.is_nan());
    }
}

#[test]
fn a_radius_that_is_none_is_the_earth() {
    for radius_m in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(Sphere::new(radius_m), Sphere::EARTH);
    }
    let moon = Sphere::new(1_737_400.0);
    assert_close(
        moon.distance_m(LatLon::new(0.0, 0.0), LatLon::new(0.0, 90.0)),
        1_737_400.0 * FRAC_PI_2,
        1.0e-6,
    );
}

#[test]
fn a_geojson_position_keeps_its_order() {
    assert_eq!(LatLon::from_lon_lat([-74.17, 40.69]).lat_deg, 40.69);
    assert_eq!(LatLon::new(40.69, -74.17).lon_lat(), [-74.17, 40.69]);
}

#[test]
fn a_circle_is_a_closed_ring_in_one_piece() {
    let radius_m = 30.0 * METRES_PER_NM;
    for centre in [JFK, LatLon::new(-16.8, 179.9), LatLon::new(51.9, -179.8)] {
        let ring = Sphere::EARTH.circle(centre, radius_m, 36);
        assert_eq!(ring.len(), 37);
        assert_eq!(ring.first(), ring.last());
        for corner in &ring {
            let away_m = Sphere::EARTH.distance_m(centre, LatLon::from_lon_lat(*corner));
            assert_close(away_m, radius_m, 1.0e-6);
            assert!((corner[0] - centre.lon_deg).abs() < 2.0, "{corner:?}");
        }
        assert!(ring[0][1] > centre.lat_deg && ring[9][0] > centre.lon_deg);
    }
}

#[test]
fn a_box_holds_the_circle_and_touches_it() {
    let radius_m = 250_000.0;
    for centre in [JFK, LatLon::new(70.0, 25.0), LatLon::new(-16.8, 179.9)] {
        let bounds = Sphere::EARTH.bounds(centre, radius_m);
        let ring = Sphere::EARTH.circle(centre, radius_m, 3_600);
        let most = |of: fn(&[f64; 2]) -> f64| ring.iter().map(of).fold(f64::MIN, f64::max);
        assert_close(bounds.east_deg, most(|corner| corner[0]), 1.0e-5);
        assert_close(bounds.west_deg, -most(|corner| -corner[0]), 1.0e-5);
        assert_close(bounds.north_deg, most(|corner| corner[1]), 1.0e-9);
        assert_close(bounds.south_deg, -most(|corner| -corner[1]), 1.0e-9);
    }
    let sides = |lon| {
        Sphere::EARTH
            .bounds(LatLon::new(0.0, lon), radius_m)
            .wrapped_sides_deg()
    };
    let (west, east) = sides(179.0);
    assert!(west > 176.0 && east < -178.0, "{west}, {east}");
    let (west, east) = sides(-75.0);
    assert!(west < east);
    let polar = Sphere::EARTH.bounds(LatLon::new(89.0, 25.0), radius_m);
    assert_eq!(polar.wrapped_sides_deg(), (-180.0, 180.0));
    assert_close(polar.north_deg, 90.0, 0.0);
    assert_close(polar.east_deg - polar.west_deg, 360.0, 1.0e-9);
}

#[test]
fn a_course_flown_backwards_is_the_opposite_course() {
    let back = Sphere::EARTH.destination(JFK, 30.0, -40_000.0);
    assert_same_place(back, Sphere::EARTH.destination(JFK, 210.0, 40_000.0));
}
