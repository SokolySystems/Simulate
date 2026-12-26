//! What avionics installed in an aircraft ask of its systems.

use sim_avionics_bay::{ServoReport, ServoState, Signal};

use super::*;
use crate::tests::one_bus::steady::{ASKED_PITCH_DEG, Steady, SteadyMaker};
use crate::tests::one_bus::{DAMPING, DISCONNECT, FULL_PITCH_DEG, LAMP_ASK};

/// A flight in the air on the aircraft of `package`, whose systems step with the flight
/// model, 120 times a second, beside avionics that step 20 times a second. They ask for
/// the lamp with `lamp`, for a nose-up attitude and for the yaw damper, from half a second
/// of flight to one second, from one and a half to two, and so on.
fn asking(package: &Package, lamp: f64) -> Flight {
    let mut flight = package.simulator(OneBusMaker::of(&package.id));
    let avionics = SteadyMaker::every(&package.id, model_steps(6)).asking(lamp);
    flight.equip(vec![Rc::new(avionics)]).unwrap();
    package.fly_in(&mut flight).unwrap();
    flight
}

/// The report of a pitch and a yaw servo that have power and make these efforts.
fn powered([pitch, yaw]: [f64; 2]) -> ServoReport {
    let servo = |effort| {
        Some(ServoState {
            ready: true,
            failed: false,
            effort: Some(effort),
        })
    };
    ServoReport {
        pitch: servo(pitch),
        yaw: servo(yaw),
        ..ServoReport::default()
    }
}

#[test]
fn what_avionics_ask_stands_until_they_ask_again() {
    let package = Package::new("asked");
    let mut flight = asking(&package, 1.0);
    let (idle, at_work) = ([0.0; 2], [ASKED_PITCH_DEG / FULL_PITCH_DEG, DAMPING]);
    assert!(flight.avionics_can_fly(), "the systems have servos");
    assert_eq!(flight.servo_report(), Some(powered(idle)));

    // The avionics ask at the end of this half second, after the systems' last step in it.
    fly(&mut flight, 0.5, 0.25);
    assert_eq!(flight.signal(TEST_LAMP), Some(0.0));
    fly(&mut flight, 0.25, 0.25);
    assert_eq!(flight.signal(TEST_LAMP), Some(1.0));
    assert_eq!(flight.servo_report(), Some(powered(at_work)));
    let set = Steady::of(flight.avionics().unwrap());
    assert_eq!(set.kept.servos, powered(at_work), "the avionics read it");

    // They stop asking at the end of this quarter second.
    fly(&mut flight, 0.25, 0.25);
    assert_eq!(flight.signal(TEST_LAMP), Some(1.0));
    fly(&mut flight, 0.25, 0.25);
    assert_eq!(flight.signal(TEST_LAMP), Some(0.0));
    assert_eq!(flight.servo_report(), Some(powered(idle)));
}

#[test]
fn what_is_asked_without_power_does_nothing() {
    let package = Package::new("asked_dead");
    let mut flight = asking(&package, 1.0);
    assert!(flight.switch_systems_fault(DEAD_BATTERY, true));
    fly(&mut flight, 0.75, 0.25);
    assert_eq!(flight.signal(TEST_LAMP), Some(0.0));
    let without_power = ServoReport {
        pitch: Some(ServoState::default()),
        yaw: Some(ServoState::default()),
        ..ServoReport::default()
    };
    assert_eq!(flight.servo_report(), Some(without_power));
}

/// What the avionics find at their last step: whether the pitch servo is ready, the volts of
/// its bus, and the button that takes it.
fn found(flight: &Flight) -> (bool, Vec<Option<f64>>) {
    let kept = &Steady::of(flight.avionics().unwrap()).kept;
    (kept.servos.pitch.unwrap().ready, kept.read.clone())
}

#[test]
fn servos_taken_by_hand_are_told_apart_from_servos_without_power() {
    let package = Package::new("asked_by_hand");
    let mut flight = package.simulator(OneBusMaker::of(&package.id));
    let step_s = 0.05;
    let avionics = SteadyMaker::every(&package.id, model_steps(6)).asking(1.0);
    let avionics = avionics.wanting(vec![
        Signal::quantity(BUS_VOLTS, "V"),
        Signal::state(DISCONNECT, &["released", "pressed"]),
    ]);
    flight.equip(vec![Rc::new(avionics)]).unwrap();
    package.fly_in(&mut flight).unwrap();
    fly(&mut flight, 0.75, 0.25);
    let as_ever = (true, vec![Some(BUS_V), Some(0.0)]);
    assert_eq!(found(&flight), as_ever);

    // However short the press, the button reads pressed for as long as the servos are gone,
    // and that is until the avionics ask nothing more of them.
    work(&mut flight, DISCONNECT, ControlWork::ToDetent(1));
    work(&mut flight, DISCONNECT, ControlWork::Release);
    for _ in 0..5 {
        fly(&mut flight, step_s, step_s);
        assert_eq!(found(&flight), (false, vec![Some(BUS_V), Some(1.0)]));
    }
    fly(&mut flight, step_s, step_s);
    assert_eq!(found(&flight), as_ever);

    assert!(flight.switch_systems_fault(DEAD_BATTERY, true));
    fly(&mut flight, step_s, step_s);
    assert_eq!(found(&flight), (false, vec![None, Some(0.0)]));
}

#[test]
fn what_was_asked_goes_with_the_avionics() {
    let package = Package::new("asked_gone");
    let mut flight = asking(&package, 1.0);
    fly(&mut flight, 0.75, 0.25);
    assert_eq!(flight.signal(TEST_LAMP), Some(1.0));
    flight.equip(Vec::new()).unwrap();
    assert!(flight.avionics().is_none());
    fly(&mut flight, 0.25, 0.25);
    assert_eq!(flight.signal(TEST_LAMP), Some(0.0));
    assert_eq!(flight.servo_report(), Some(powered([0.0; 2])));
}

#[test]
fn a_value_that_cannot_be_refuses_the_step_by_its_name() {
    // Not a number, and no place in the list of the two states.
    for (test, lamp) in [("asked_nan", f64::NAN), ("asked_place", 2.0)] {
        let package = Package::new(test);
        let mut flight = asking(&package, lamp);
        fly(&mut flight, 0.5, 0.25);
        let refused = flight
            .advance_by(0.25, cruise(), SimTimeScale::RealTime)
            .unwrap_err();
        let fault = fault_of(&refused);
        assert!(matches!(fault, SystemsError::Asked { .. }), "{fault}");
        let told = chain(&refused);
        assert!(told.contains(LAMP_ASK), "{told}");
    }
}
