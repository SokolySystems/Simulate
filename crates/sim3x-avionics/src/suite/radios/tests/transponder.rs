//! What radar and other aircraft get from the transponder.

use super::super::{Operation, TransponderMode};
use super::*;
use crate::command::RadioCommand as Radio;

#[test]
fn it_changes_between_ground_and_altitude_by_itself() {
    let mut flier = level();
    let operation = |flier: &Flier| {
        let on_ground = flier.suite.sensed.on_ground;
        flier.suite.radios.transponder.operation(on_ground)
    };
    flier.fault = |s| s.on_ground = true;
    flier.fly(0.2);
    assert_eq!(operation(&flier), Operation::Ground);
    flier.fault = |_| {};
    flier.fly(0.2);
    assert_eq!(operation(&flier), Operation::Altitude);

    // Standby and On stay, on the ground and in the air.
    for (mode, stays) in [
        (TransponderMode::Standby, Operation::Standby),
        (TransponderMode::On, Operation::On),
    ] {
        assert_eq!(ask(&mut flier, Radio::Transponder(mode)), Ok(()));
        for fault in [
            |s: &mut crate::sensed::Sensed| s.on_ground = true,
            |_: &mut crate::sensed::Sensed| {},
        ] {
            flier.fault = fault;
            flier.fly(0.2);
            assert_eq!(operation(&flier), stays);
        }
    }
    let labels = [
        Operation::Standby,
        Operation::On,
        Operation::Ground,
        Operation::Altitude,
    ]
    .map(Operation::label);
    assert_eq!(labels, ["STBY", "ON", "GND", "ALT"]);
}

#[test]
fn radar_gets_the_code_and_the_altitude_the_mode_allows() {
    let mut flier = level();
    assert_eq!(ask(&mut flier, Radio::Code(0o4271)), Ok(()));
    assert_eq!(ask(&mut flier, Radio::Ident), Ok(()));
    flier.fly(1.0);
    let reply = |flier: &Flier| flier.suite.radios.transponder.reply(&flier.suite.sensed);
    let answer = reply(&flier).unwrap();
    assert_eq!(answer.code, 0o4271);
    assert!(answer.ident);
    let altitude = answer.altitude_ft.unwrap();
    assert_eq!(
        Some(altitude),
        flier.suite.sensed.air.map(|a| a.pressure_alt_ft)
    );

    // The pulse ends by itself.
    flier.fly(18.0);
    assert!(!reply(&flier).unwrap().ident);

    let mode = Radio::Transponder(TransponderMode::On);
    assert_eq!(ask(&mut flier, mode), Ok(()));
    assert_eq!(reply(&flier).unwrap().altitude_ft, None);
    let mode = Radio::Transponder(TransponderMode::Standby);
    assert_eq!(ask(&mut flier, mode), Ok(()));
    assert_eq!(reply(&flier), None);
    assert_eq!(ask(&mut flier, Radio::Ident), Err(Refusal::KeyInhibited));
}

#[test]
fn a_position_is_broadcast_until_the_crew_or_the_receiver_ends_it() {
    let mut flier = level();
    assert_eq!(
        ask(&mut flier, Radio::FlightId("AEB1977".to_owned())),
        Ok(())
    );
    let sent = |flier: &Flier| {
        flier
            .suite
            .radios
            .transponder
            .broadcast(&flier.suite.sensed)
    };
    let able = |flier: &Flier| {
        flier
            .suite
            .radios
            .transponder
            .can_broadcast(&flier.suite.sensed)
    };
    let broadcast = sent(&flier).unwrap();
    assert_eq!(broadcast.flight_id, "AEB1977");
    assert_eq!(Some(broadcast.at), flier.suite.sensed.gps.map(|fix| fix.at));

    assert_eq!(ask(&mut flier, Radio::Broadcast(false)), Ok(()));
    assert_eq!((sent(&flier), able(&flier)), (None, false));
    assert_eq!(ask(&mut flier, Radio::Broadcast(true)), Ok(()));
    assert!(sent(&flier).is_some());
    flier.gps = false;
    flier.fly(0.2);
    assert_eq!((sent(&flier), able(&flier)), (None, false));
    flier.gps = true;
    flier.fly(0.2);

    // In standby nothing goes out, though the broadcast itself is able.
    let standby = Radio::Transponder(TransponderMode::Standby);
    assert_eq!(ask(&mut flier, standby), Ok(()));
    assert_eq!((sent(&flier), able(&flier)), (None, true));
}

#[test]
fn a_reply_is_shown_for_a_moment() {
    let mut flier = level();
    let shown = |flier: &Flier| flier.suite.radios.transponder.replied();
    assert!(!shown(&flier));
    flier.fault = |s| s.units.replying = true;
    flier.fly(0.1);
    assert!(shown(&flier));
    flier.fault = |_| {};
    flier.fly(0.2);
    assert!(shown(&flier));
    flier.fly(0.5);
    assert!(!shown(&flier));
}

#[test]
fn a_flight_identification_can_be_sent_or_is_refused() {
    let mut flier = level();
    for refused in ["TOOLONG99", "AB-12", "abc"] {
        let answer = ask(&mut flier, Radio::FlightId(refused.to_owned()));
        assert_eq!(answer, Err(Refusal::ValueOutOfRange), "{refused}");
        assert_eq!(flier.suite.radios.transponder.flight_id, "N12345");
    }
    assert_eq!(ask(&mut flier, Radio::FlightId(String::new())), Ok(()));
    assert_eq!(flier.suite.radios.transponder.flight_id, "");
}
