use alloc::borrow::ToOwned;

use super::{Nearness, Standing, standing};
use crate::demo::{FIELD, Flier};
use crate::navdata::{Airspace, AirspaceClass};
use crate::sensed::GpsFix;

/// Three miles round the field, up to 2500 feet.
fn space() -> Airspace {
    Airspace {
        name: "TEST CLASS D".to_owned(),
        class: AirspaceClass::D,
        floor_ft: 0.0,
        ceiling_ft: 2_500.0,
        outline: (0..60_u8)
            .map(|side| FIELD.moved(f64::from(side) * 6.0, 3.0))
            .collect(),
        agency: None,
    }
}

/// How it stands to an aircraft at 120 knots, `nm` west of the field, flying `track`.
fn seen(nm: f64, track: f64, altitude_ft: f64) -> Option<Standing> {
    let fix = GpsFix {
        at: FIELD.moved(270.0, nm),
        altitude_ft,
        ground_speed_kt: 120.0,
        track_deg: track,
        vertical_fpm: 0.0,
        accuracy_ft: 10.0,
        augmented: true,
    };
    standing(&space(), &fix, altitude_ft)
}

#[test]
fn an_airspace_is_ahead_near_both_or_round_the_aircraft() {
    let of = |nm, track| seen(nm, track, 2_000.0).map(|standing| standing.nearness);
    assert_eq!(of(20.0, 90.0), Some(Nearness::Ahead));
    assert_eq!(of(4.5, 90.0), Some(Nearness::NearAndAhead));
    assert_eq!(of(4.5, 360.0), Some(Nearness::Near));
    assert_eq!(of(1.0, 90.0), Some(Nearness::Inside));
    // Too far to be entered within ten minutes, and flown past.
    assert_eq!((of(24.0, 90.0), of(12.0, 360.0)), (None, None));
}

#[test]
fn the_time_to_entry_is_told() {
    // Seventeen miles to the edge at two a minute.
    let seconds = seen(20.0, 90.0, 2_000.0).unwrap().entry_s.unwrap();
    assert!((seconds - 510.0).abs() < 2.0, "{seconds}");
}

#[test]
fn an_airspace_the_aircraft_flies_over_is_not_ahead() {
    assert_eq!(seen(20.0, 90.0, 4_000.0), None);
    // Just above it, it is near and no more.
    let above = |nm| seen(nm, 90.0, 2_600.0).map(|standing| standing.nearness);
    assert_eq!((above(20.0), above(1.0)), (None, Some(Nearness::Near)));
}

#[test]
fn an_aircraft_that_stands_still_enters_nothing() {
    let mut flier = Flier::at(270.0, 3.5, 90.0);
    flier.fly(1.0);
    let mut fix = flier.suite.sensed.gps.unwrap();
    fix.ground_speed_kt = 0.0;
    let standing = standing(&space(), &fix, 2_000.0).unwrap();
    assert_eq!(
        (standing.nearness, standing.entry_s),
        (Nearness::Near, None)
    );
}
