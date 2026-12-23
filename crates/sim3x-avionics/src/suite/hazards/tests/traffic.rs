use alloc::borrow::ToOwned;
use alloc::vec;

use crate::command::{Command, Select};
use crate::demo::Flier;
use crate::sensed::{Sensed, Traffic};

/// Another aircraft `nm` away on the true `bearing`, `above_ft` the pressure altitude flown,
/// going the opposite way.
fn other(sensed: &Sensed, ident: &str, [bearing, nm, above_ft]: [f64; 3]) -> Traffic {
    let fix = sensed.gps.unwrap();
    Traffic {
        ident: ident.to_owned(),
        at: fix.at.moved(bearing, nm),
        altitude_ft: Some(sensed.air.unwrap().pressure_alt_ft + above_ft),
        track_deg: Some(fix.track_deg + 180.0),
        ground_speed_kt: 100.0,
        ..Traffic::default()
    }
}

#[test]
fn heights_are_compared_as_pressure_altitudes_whatever_the_altimeter_is_set_to() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| sensed.traffic = Some(vec![other(sensed, "N1", [0.0, 4.0, 700.0])]);
    for inhg in [29.92, 30.42, 29.12] {
        flier.send(Command::Select(Select::Baro(inhg)));
        flier.fly(0.2);
        let above = flier.suite.hazards.traffic[0].above_ft.unwrap();
        assert!((above - 700.0).abs() < 1.0, "{above} at {inhg}");
    }
    let shown = flier.suite.flight.altitude_ft.unwrap();
    assert!((shown - flier.altitude_ft).abs() > 500.0, "{shown}");
}
