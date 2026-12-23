//! What the avionics do with readings that are not to be believed.

use super::*;
use crate::sensed::EngineSensors;
use crate::suite::afcs::{AfcsKey, Disconnect, Lateral};
use alloc::boxed::Box;

/// Flies level on the autopilot along the plan, then for `for_s` seconds with `fault`.
fn flown_with(fault: fn(&mut Sensed), for_s: f64) -> Flier {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let field = Box::new(point("KTST", PointKind::Airport, 0.0, 0.0));
    flier.send(Command::Plan(PlanCommand::DirectTo(field, None)));
    flier.send(Command::Afcs(AfcsKey::Autopilot));
    flier.send(Command::Afcs(AfcsKey::Nav));
    flier.fly(5.0);
    assert!(flier.suite.afcs.engaged && flier.suite.afcs.lateral == Lateral::Gps);
    flier.fault = fault;
    flier.fly(for_s);
    flier
}

#[test]
fn an_attitude_too_old_or_impossible_is_a_failed_one() {
    let faults: [fn(&mut Sensed); 4] = [
        |sensed| sensed.ages.attitude_s = 0.3,
        |sensed| sensed.ages.attitude_s = f64::NAN,
        |sensed| sensed.attitude.as_mut().unwrap().roll_deg = f64::NAN,
        |sensed| sensed.attitude.as_mut().unwrap().pitch_deg = 91.0,
    ];
    for fault in faults {
        let suite = flown_with(fault, STEP_S).suite;
        assert_eq!(suite.sensed.attitude, None);
        assert_eq!(suite.status.attitude, Reversion::Failed);
        assert_eq!(suite.afcs.disconnect, Some(Disconnect::Automatic));
        assert!(!suite.afcs.engaged && !suite.afcs.director);
        assert_eq!(suite.afcs.servo_commands().follow, None);
    }
    let suite = flown_with(|sensed| sensed.ages.attitude_s = 0.2, STEP_S).suite;
    assert!(suite.afcs.engaged);
}

#[test]
fn a_heading_that_is_no_number_fails_alone() {
    let fault = |sensed: &mut Sensed| {
        sensed.attitude.as_mut().unwrap().heading_deg = Some(f64::NAN);
    };
    let suite = flown_with(fault, STEP_S).suite;
    assert_eq!(suite.sensed.attitude.unwrap().heading_deg, None);
    assert!(suite.afcs.engaged);
}

#[test]
fn air_data_too_old_or_impossible_are_failed_ones() {
    let faults: [fn(&mut Sensed); 3] = [
        |sensed| sensed.ages.air_s = 0.6,
        |sensed| sensed.air.as_mut().unwrap().ias_kt = -5.0,
        |sensed| sensed.air.as_mut().unwrap().pressure_alt_ft = f64::INFINITY,
    ];
    for fault in faults {
        let suite = flown_with(fault, STEP_S).suite;
        assert_eq!(suite.flight.altitude_ft, None);
        assert_eq!(suite.status.air, Reversion::Failed);
        assert_eq!(suite.afcs.disconnect, Some(Disconnect::Automatic));
    }
}

#[test]
fn a_position_too_old_or_off_the_earth_is_not_navigated_on() {
    let faults: [fn(&mut Sensed); 3] = [
        |sensed| sensed.ages.gps_s = 2.1,
        |sensed| sensed.gps.as_mut().unwrap().at.lat_deg = 90.5,
        |sensed| sensed.gps.as_mut().unwrap().track_deg = f64::NAN,
    ];
    for fault in faults {
        let suite = flown_with(fault, STEP_S).suite;
        assert_eq!(suite.fms.guidance, None);
        assert_eq!(suite.nav.cdi.right, None);
        // The wings are levelled and the pilot is shown which mode was lost.
        assert_eq!(suite.afcs.lateral, Lateral::Roll);
        assert!(suite.afcs.flashing.lost_lateral.is_some());
        assert!(suite.afcs.engaged);
    }
}

#[test]
fn a_probe_that_fails_leaves_the_others() {
    let fault = |sensed: &mut Sensed| {
        sensed.engine.egt_f[2] = Some(f64::NAN);
        sensed.engine.oil_psi = Some(f64::INFINITY);
    };
    let mut flier = Flier::touring();
    flier.fault = fault;
    flier.fly(STEP_S);
    let engine = flier.suite.sensed.engine;
    assert_eq!((engine.egt_f[2], engine.oil_psi), (None, None));
    assert!(engine.egt_f[1].is_some() && engine.rpm.is_some());
    flier.fault = |sensed| sensed.ages.engine_s = 2.5;
    flier.fly(STEP_S);
    assert_eq!(flier.suite.sensed.engine, EngineSensors::default());
}

#[test]
fn servos_not_heard_from_are_not_engaged() {
    let suite = flown_with(|sensed| sensed.ages.servos_s = 0.6, STEP_S).suite;
    assert_eq!(suite.afcs.disconnect, Some(Disconnect::Automatic));
}

#[test]
fn an_interruption_is_not_flown_through() {
    let mut flier = flown_with(|_| {}, STEP_S);
    let sensed = flier.suite.sensed.clone();
    let (before, tanks) = (flier.suite.timers.clone(), flier.suite.tanks);
    flier.suite.step(sensed.clone(), f64::NAN, &EmptyNavDb);
    assert_eq!(flier.suite.timers, before);
    flier.suite.step(sensed, 3_600.0, &EmptyNavDb);
    assert!(flier.suite.tanks.elapsed_s - tanks.elapsed_s <= 1.0);
}
