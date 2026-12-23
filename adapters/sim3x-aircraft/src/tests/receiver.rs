//! The traffic the receiver hears, and what it says of itself.

use sim_atmosphere::AtmosphereField;
use sim3x_avionics::sensed::{ReceiverState, Traffic};

use super::*;
use crate::data_link::{receiver, transponding};

#[test]
fn an_aircraft_known_by_its_height_answers_with_its_pressure_altitude() {
    let place = Geodetic::from_degrees(39.0, -75.5, 0.0);
    let geoid_ft = egm96_undulation_m(place.lat_rad, place.lon_rad) * FEET_PER_METRE;
    let air = GeoidStandardAtmosphere::new();
    let heard = |altitude_ft| Traffic {
        at: LatLon::new(39.0, -75.5),
        altitude_ft,
        geometric_ft: Some(5_000.0 + geoid_ft),
        ..Traffic::default()
    };
    let heights = |air: Option<&dyn AtmosphereField>| {
        let both = vec![heard(None), heard(Some(4_700.0))];
        let known = transponding(both, START_UNIX_S, air);
        known.iter().map(|t| t.altitude_ft).collect::<Vec<_>>()
    };
    let measured = heights(Some(&air));
    // On a standard day pressure altitude is height above the sea.
    assert!(
        (measured[0].unwrap() - 5_000.0).abs() < 15.0,
        "{measured:?}"
    );
    assert_eq!(measured[1], Some(4_700.0), "what it sends itself stands");
    assert_eq!(heights(None), [None, Some(4_700.0)]);
}

#[test]
fn the_receiver_says_whether_it_works_and_what_it_hears() {
    let said = [
        receiver(false, true, true),
        receiver(true, false, true),
        receiver(true, true, false),
    ];
    let states = said.map(|link| link.state);
    let expected = [
        ReceiverState::Failed,
        ReceiverState::Unavailable,
        ReceiverState::Operating,
    ];
    assert_eq!(states, expected);
    assert!(receiver(true, true, true).uplink);
}
