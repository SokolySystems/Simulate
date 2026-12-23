use alloc::borrow::ToOwned;
use alloc::vec;
use alloc::vec::Vec;

use super::super::Threat;
use super::heard;
use crate::command::{AlertCommand, Command, Select, Setting};
use crate::demo::Flier;
use crate::sensed::{ReceiverState, Sensed, Traffic};
use crate::suite::alerts::Sound;
use crate::suite::settings::{AltitudeMode, HazardSetup, TrafficSetup};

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

fn threats(flier: &Flier) -> Vec<(&str, Threat)> {
    let tracks = flier.suite.hazards.traffic.iter();
    tracks
        .map(|t| (t.traffic.ident.as_str(), t.threat))
        .collect()
}

fn set_up(flier: &mut Flier, traffic: TrafficSetup) {
    flier.send(Command::Set(Setting::Hazards(HazardSetup {
        traffic,
        ..HazardSetup::default()
    })));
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

#[test]
fn six_miles_and_twelve_hundred_feet_are_near() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| {
        sensed.traffic = Some(vec![
            other(sensed, "IN", [0.0, 5.9, 1_150.0]),
            other(sensed, "FAR", [0.0, 6.1, 1_150.0]),
            other(sensed, "HIGH", [0.0, 5.9, 1_250.0]),
        ]);
    };
    flier.fly(0.1);
    let expected = [
        ("IN", Threat::Near),
        ("HIGH", Threat::Other),
        ("FAR", Threat::Other),
    ];
    assert_eq!(threats(&flier), expected);
}

/// Head on, a little under half a minute away.
fn head_on(sensed: &mut Sensed) {
    let fix = sensed.gps.unwrap();
    let nm = (fix.ground_speed_kt + 100.0) * 27.0 / 3_600.0;
    sensed.traffic = Some(vec![other(sensed, "N1", [fix.track_deg, nm, 0.0])]);
}

#[test]
fn a_faster_or_higher_aircraft_is_warned_earlier() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = head_on;
    flier.fly(0.1);
    assert_eq!(threats(&flier), [("N1", Threat::Near)], "at 105 knots");
    flier.tas_kt = 130.0;
    flier.fly(0.1);
    assert_eq!(threats(&flier), [("N1", Threat::Alert)], "at 130 knots");
    flier.tas_kt = 105.0;
    flier.fly(0.1);
    assert_eq!(threats(&flier), [("N1", Threat::Near)]);
    flier.altitude_ft = 12_000.0;
    flier.fly(0.1);
    assert_eq!(threats(&flier), [("N1", Threat::Alert)], "at 12000 feet");
}

#[test]
fn one_that_climbs_into_the_way_is_an_alert_and_one_without_a_height_is_none() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| {
        let fix = sensed.gps.unwrap();
        let near = |sensed: &Sensed, ident| Traffic {
            track_deg: Some(fix.track_deg),
            ground_speed_kt: fix.ground_speed_kt,
            ..other(sensed, ident, [90.0, 0.1, -900.0])
        };
        let mut climbing = near(sensed, "UP");
        climbing.vs_fpm = 1_200.0;
        let level = near(sensed, "LEVEL");
        let mut silent = near(sensed, "SILENT");
        silent.altitude_ft = None;
        sensed.traffic = Some(vec![climbing, level, silent]);
    };
    flier.fly(0.1);
    let found = threats(&flier);
    assert_eq!(found[0], ("UP", Threat::Alert));
    assert!(found.contains(&("LEVEL", Threat::Near)));
    assert!(found.contains(&("SILENT", Threat::Near)));
}

#[test]
fn each_altitude_mode_leaves_out_its_heights_but_never_a_threat() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| {
        let heights = [
            ("U8", 8_000.0),
            ("U2", 2_000.0),
            ("D2", -2_000.0),
            ("D8", -8_000.0),
        ];
        let at = |(ident, above)| other(sensed, ident, [0.0, 8.0, above]);
        sensed.traffic = Some(heights.map(at).to_vec());
    };
    flier.altitude_ft = 9_500.0;
    let modes = [
        (AltitudeMode::Unrestricted, vec!["U8", "U2", "D2", "D8"]),
        (AltitudeMode::Normal, vec!["U2", "D2"]),
        (AltitudeMode::Above, vec!["U8", "U2", "D2"]),
        (AltitudeMode::Below, vec!["U2", "D2", "D8"]),
    ];
    for (altitude, expected) in modes {
        let setup = TrafficSetup {
            altitude,
            ..TrafficSetup::default()
        };
        set_up(&mut flier, setup);
        flier.fly(0.1);
        let shown: Vec<_> = threats(&flier)
            .into_iter()
            .map(|(ident, _)| ident)
            .collect();
        assert_eq!(shown, expected, "{altitude:?}");
    }
}

#[test]
fn without_its_page_the_alerts_are_on_and_the_heights_normal() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| {
        let ahead = other(sensed, "N1", [90.0, 0.1, 0.0]);
        sensed.traffic = Some(vec![ahead, other(sensed, "U8", [0.0, 8.0, 8_000.0])]);
    };
    let quiet = TrafficSetup {
        alerts: false,
        altitude: AltitudeMode::Above,
        ..TrafficSetup::default()
    };
    set_up(&mut flier, quiet);
    flier.fly(0.1);
    assert_eq!(
        threats(&flier),
        [("N1", Threat::Near), ("U8", Threat::Other)]
    );
    assert_eq!(heard(&flier, Sound::Traffic), 0);
    set_up(
        &mut flier,
        TrafficSetup {
            page: false,
            ..quiet
        },
    );
    flier.fly(0.1);
    assert_eq!(threats(&flier), [("N1", Threat::Alert)]);
    assert_eq!(heard(&flier, Sound::Traffic), 1);
}

#[test]
fn the_voice_comes_with_each_further_alert() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| sensed.traffic = Some(vec![other(sensed, "N1", [90.0, 0.1, 0.0])]);
    flier.fly(5.0);
    assert_eq!(heard(&flier, Sound::Traffic), 1);
    flier.send(Command::Alert(AlertCommand::SilenceTraffic));
    assert!(flier.suite.hazards.traffic_silenced);
    flier.fault = |sensed| {
        let two = ["N1", "N2"].map(|ident| other(sensed, ident, [90.0, 0.1, 0.0]));
        sensed.traffic = Some(two.to_vec());
    };
    flier.fly(5.0);
    assert_eq!(heard(&flier, Sound::Traffic), 2);
    assert!(!flier.suite.hazards.traffic_silenced, "another one is news");
    flier.fault = |_| {};
    flier.fly(1.0);
    assert!(flier.suite.hazards.traffic_alert().is_none());
}

#[test]
fn the_service_is_called_when_it_comes_and_when_it_goes() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| sensed.data_link.uplink = true;
    flier.fly(1.0);
    assert_eq!(
        heard(&flier, Sound::Traffic),
        1,
        "a ground station came in range"
    );
    for (fault, calls) in [
        (
            (|sensed| sensed.data_link.state = ReceiverState::Failed) as fn(&mut Sensed),
            1,
        ),
        (|sensed| sensed.data_link.state = ReceiverState::Standby, 1),
        (|_| {}, 1),
        (
            |sensed| sensed.data_link.state = ReceiverState::Unavailable,
            2,
        ),
    ] {
        flier.fault = fault;
        flier.fly(1.0);
        assert_eq!(heard(&flier, Sound::TrafficLost), calls);
    }
    let mut sound = flier.suite.settings.sound;
    sound.traffic_lost = false;
    flier.send(Command::Set(Setting::Sound(sound)));
    flier.fault = |_| {};
    flier.fly(1.0);
    flier.fault = |sensed| sensed.data_link.state = ReceiverState::Failed;
    flier.fly(1.0);
    assert_eq!(
        heard(&flier, Sound::TrafficLost),
        2,
        "the call is turned off"
    );
    assert!(flier.suite.sensed.traffic.is_none());
}

#[test]
fn it_is_seen_how_another_moves_relative_to_the_aircraft() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    // Ahead on the same track and slower: it is being overtaken.
    flier.fault = |sensed| {
        let fix = sensed.gps.unwrap();
        let mut ahead = other(sensed, "N1", [fix.track_deg, 2.0, 0.0]);
        ahead.track_deg = Some(fix.track_deg);
        ahead.ground_speed_kt = fix.ground_speed_kt - 30.0;
        sensed.traffic = Some(vec![ahead]);
    };
    flier.fly(0.1);
    let track = &flier.suite.hazards.traffic[0];
    assert!((track.closing_kt().unwrap() - 30.0).abs() < 0.5);
    let [north, east] = track.place_in_nm(120.0).unwrap();
    assert!(
        north.abs() < 0.05 && (east - 1.0).abs() < 0.05,
        "{north} {east}"
    );
}
