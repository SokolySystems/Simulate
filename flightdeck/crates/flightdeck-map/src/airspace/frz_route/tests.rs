use super::{LatLon, frz_contact, frz_contains, nm_to_frz};

const DCA: LatLon = LatLon::new(38.852, -77.038);
const CGS: LatLon = LatLon::new(38.981, -76.922);
const VKX: LatLon = LatLon::new(38.748, -76.957);
const IAD: LatLon = LatLon::new(38.944, -77.456);
const BWI: LatLon = LatLon::new(39.175, -76.668);
const RIC: LatLon = LatLon::new(37.505, -77.320);
const BOS: LatLon = LatLon::new(42.363, -71.006);
const ATL: LatLon = LatLon::new(33.637, -84.428);
const SFO: LatLon = LatLon::new(37.619, -122.375);
const LAX: LatLon = LatLon::new(33.943, -118.408);

#[test]
fn the_zone_holds_the_airports_that_the_notice_names() {
    for (name, point) in [("DCA", DCA), ("CGS", CGS), ("VKX", VKX)] {
        assert!(frz_contains(point), "{name}");
    }
    for (name, point) in [("IAD", IAD), ("BWI", BWI), ("RIC", RIC)] {
        assert!(!frz_contains(point), "{name}");
    }
}

#[test]
fn a_leg_across_the_zone_is_found_without_a_point_inside() {
    let contact = frz_contact(&[IAD, BWI]);
    assert!(!contact.starts_inside && !contact.ends_inside);
    let from_end = contact.nm_from_end.unwrap();
    assert!((3.0..20.0).contains(&from_end), "{from_end}");

    // The same leg cut into pieces crosses at the same place.
    let halfway = LatLon::new(39.0614, -77.0627);
    let cut = frz_contact(&[IAD, halfway, BWI]).nm_from_end.unwrap();
    assert!((cut - from_end).abs() < 0.2, "{cut} against {from_end}");
}

#[test]
fn a_long_leg_follows_the_great_circle() {
    let contact = frz_contact(&[ATL, BOS]);
    let direct = nm_to_frz(&[ATL, BOS]).unwrap();
    assert!(direct < 60.0, "{direct}");
    assert_eq!(contact.nm_from_end.is_some(), direct == 0.0);
}

#[test]
fn ends_inside_are_told_apart() {
    let arriving = frz_contact(&[RIC, CGS]);
    assert!(!arriving.starts_inside && arriving.ends_inside);
    assert_eq!(arriving.nm_from_end, Some(0.0));
    let leaving = frz_contact(&[VKX, RIC]);
    assert!(leaving.starts_inside && !leaving.ends_inside);
    assert_eq!(leaving.nm_from_end, Some(0.0));
}

#[test]
fn a_route_around_the_zone_does_not_meet_it() {
    let west_about = [RIC, LatLon::new(38.6, -78.0), LatLon::new(39.4, -77.6), BWI];
    assert_eq!(frz_contact(&west_about).nm_from_end, None);
    let distance = nm_to_frz(&west_about).unwrap();
    assert!((1.0..60.0).contains(&distance), "{distance}");
}

#[test]
fn the_other_coast_is_far_away() {
    assert_eq!(frz_contact(&[SFO, LAX]).nm_from_end, None);
    assert!(nm_to_frz(&[SFO, LAX]).unwrap() > 1_900.0);
}

#[test]
fn the_opposite_side_of_the_earth_is_not_the_zone() {
    // The planes of these circles cut each other twice, and one place is the antipode of the zone.
    let antipode = [LatLon::new(-38.9, 102.0), LatLon::new(-38.8, 104.0)];
    assert_eq!(frz_contact(&antipode).nm_from_end, None);
}

#[test]
fn short_and_strange_routes_are_answered() {
    assert_eq!(frz_contact(&[]), super::FrzContact::default());
    assert_eq!(nm_to_frz(&[]), None);
    let parked = frz_contact(&[DCA]);
    assert!(parked.starts_inside && parked.ends_inside);
    assert_eq!(nm_to_frz(&[DCA]), Some(0.0));
    assert!(nm_to_frz(&[RIC, RIC]).unwrap() > 50.0);
    assert_eq!(
        frz_contact(&[LatLon::new(f64::NAN, 0.0), RIC]).nm_from_end,
        None
    );
}
