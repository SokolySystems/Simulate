use super::*;
use great_circle::EARTH_MEAN_RADIUS_M;

const EARTH_M: f64 = EARTH_MEAN_RADIUS_M;

fn request(
    bearing_deg: f64,
    reference: BearingReference,
    leg_length_nm: f64,
) -> CrossBearingRequest {
    CrossBearingRequest {
        ident: "SBJ".to_owned(),
        latitude_deg: 40.583,
        longitude_deg: -74.742,
        bearing_deg,
        reference,
        leg_length_nm,
        is_earth: true,
        body_radius_meters: EARTH_M,
    }
}

/// Course on which the leg arrives over the crossed point, and the length of the leg.
fn arrival(request: &CrossBearingRequest, leg: &CrossBearingLeg) -> (f64, f64) {
    let back = Sphere::new(request.body_radius_meters).leg(
        LatLon::new(request.latitude_deg, request.longitude_deg),
        LatLon::new(leg.latitude_deg, leg.longitude_deg),
    );
    (
        (back.initial_bearing_deg + 180.0).rem_euclid(360.0),
        back.distance_nm(),
    )
}

fn angle_between(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

#[test]
fn leg_arrives_on_the_bearing_with_the_length_asked_for() {
    for (lat, lon) in [(40.583, -74.742), (-33.9, 151.2), (0.0, 0.0), (78.2, 15.6)] {
        for bearing in [
            0.0, 1.0, 45.0, 90.0, 179.0, 180.0, 233.0, 270.0, 359.0, 360.0,
        ] {
            for length in LEG_LENGTH_PRESETS_NM.into_iter().chain([0.5, 12.5, 500.0]) {
                let request = CrossBearingRequest {
                    latitude_deg: lat,
                    longitude_deg: lon,
                    ..request(bearing, BearingReference::True, length)
                };
                let leg = cross_bearing_leg(&request).expect("valid request");
                let (course, distance) = arrival(&request, &leg);
                assert!(
                    angle_between(course, bearing) < 1e-6,
                    "{request:?} {course}"
                );
                assert!((distance - length).abs() < 1e-6, "{request:?} {distance}");
            }
        }
    }
}

#[test]
fn magnetic_bearing_uses_the_variation_at_the_point() {
    let request = request(270.0, BearingReference::Magnetic, 5.0);
    let leg = cross_bearing_leg(&request).expect("valid request");
    let east = leg.variation_east_deg.expect("the Earth has a variation");
    // New Jersey is about twelve degrees west.
    assert!((-14.0..-10.0).contains(&east), "{east}");
    assert!(angle_between(leg.bearing_true_deg, 270.0 + east) < 1e-9);
    assert!(angle_between(leg.bearing_magnetic_deg.expect("magnetic"), 270.0) < 1e-9);
    assert!(angle_between(arrival(&request, &leg).0, 270.0 + east) < 1e-6);
    // Flying west over the point, the aircraft comes from the east.
    assert!(leg.longitude_deg > request.longitude_deg);
}

#[test]
fn labels_say_bearing_and_length_and_repeat_exactly() {
    let label = |bearing, reference, length| {
        let leg = cross_bearing_leg(&request(bearing, reference, length)).expect("valid request");
        (leg.ident, leg.name)
    };
    assert_eq!(
        label(270.0, BearingReference::Magnetic, 5.0),
        (
            "SBJ-IN270-5".to_owned(),
            "5 NM inbound leg to cross SBJ on 270°M".to_owned()
        )
    );
    assert_eq!(
        label(7.0, BearingReference::True, 12.5),
        (
            "SBJ-IN007T-12.5".to_owned(),
            "12.5 NM inbound leg to cross SBJ on 007°T".to_owned()
        )
    );
    assert_eq!(label(0.0, BearingReference::True, 10.0).0, "SBJ-IN360T-10");
    assert_eq!(
        label(270.0, BearingReference::Magnetic, 5.0),
        label(270.0, BearingReference::Magnetic, 5.0)
    );
    // A coordinate name is too long to carry a bearing as well.
    assert_eq!(inbound_ident_prefix("40.64N/74.45W"), "PT-IN");
    assert_eq!(inbound_ident_prefix("kewr"), "KEWR-IN");
}

#[test]
fn leg_crosses_the_date_line() {
    let request = CrossBearingRequest {
        latitude_deg: 10.0,
        longitude_deg: 179.95,
        ..request(270.0, BearingReference::True, 10.0)
    };
    let leg = cross_bearing_leg(&request).expect("valid request");
    assert!((-180.0..-179.8).contains(&leg.longitude_deg), "{leg:?}");
    assert!(angle_between(arrival(&request, &leg).0, 270.0) < 1e-6);
}

#[test]
fn preview_runs_from_the_inbound_point_to_the_point() {
    let request = request(90.0, BearingReference::True, 10.0);
    let leg = cross_bearing_leg(&request).expect("valid request");
    assert_eq!(
        leg.samples.first(),
        Some(&[leg.latitude_deg, leg.longitude_deg])
    );
    assert_eq!(
        leg.samples.last(),
        Some(&[request.latitude_deg, request.longitude_deg])
    );
}

#[test]
fn requests_that_cannot_be_flown_say_why() {
    let error = |request: CrossBearingRequest| cross_bearing_leg(&request).expect_err("refused");
    let valid = || request(270.0, BearingReference::True, 5.0);
    for bearing_deg in [-1.0, 360.1, f64::NAN, f64::INFINITY] {
        assert_eq!(
            error(CrossBearingRequest {
                bearing_deg,
                ..valid()
            }),
            CrossBearingError::Bearing
        );
    }
    for leg_length_nm in [0.0, -5.0, 0.49, 500.1, f64::NAN] {
        assert_eq!(
            error(CrossBearingRequest {
                leg_length_nm,
                ..valid()
            }),
            CrossBearingError::LegLength
        );
    }
    for latitude_deg in [90.1, f64::NAN] {
        assert_eq!(
            error(CrossBearingRequest {
                latitude_deg,
                ..valid()
            }),
            CrossBearingError::Position
        );
    }
    assert_eq!(
        error(CrossBearingRequest {
            is_earth: false,
            ..request(270.0, BearingReference::Magnetic, 5.0)
        }),
        CrossBearingError::MagneticOffEarth
    );
    // 500 NM is most of the way round a body of 100 km radius.
    assert_eq!(
        error(CrossBearingRequest {
            body_radius_meters: 100_000.0,
            is_earth: false,
            ..request(270.0, BearingReference::True, 500.0)
        }),
        CrossBearingError::LegLength
    );
}

#[test]
fn other_bodies_have_true_bearings_only() {
    let leg = cross_bearing_leg(&CrossBearingRequest {
        is_earth: false,
        body_radius_meters: 1_737_400.0,
        ..request(45.0, BearingReference::True, 5.0)
    })
    .expect("valid request");
    assert_eq!(leg.variation_east_deg, None);
    assert_eq!(leg.bearing_magnetic_deg, None);
    assert_eq!(BearingReference::default_for(false), BearingReference::True);
    assert_eq!(
        BearingReference::default_for(true),
        BearingReference::Magnetic
    );
}
