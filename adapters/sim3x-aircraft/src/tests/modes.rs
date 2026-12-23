//! The autopilot's modes, closed through the aeroplane.

use sim_flight_chain::servo_controls;
use sim3x_avionics::navdata::PointKind;
use sim3x_avionics::suite::afcs::{Disconnect, Lateral, SpeedLimit, Vertical};
use sim3x_avionics::suite::fms::{PlanCommand, PlanEdit};

use super::*;

#[test]
fn a_heading_is_turned_to_and_held_at_the_altitude() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.engage_level();
    let start_ft = flown.height_ft();
    let selected = sim3x_avionics::earth::wrap_360(flown.heading_deg() + 90.0);
    flown.send(Command::Select(Select::Heading(selected)));
    let (mut steepest, mut strayed) = (0.0_f64, 0.0_f64);
    flown.watch(60.0, |flown| {
        steepest = steepest.max(flown.bank_pitch()[0]);
        strayed = strayed.max((flown.height_ft() - start_ft).abs());
    });
    assert!(
        (15.0..28.0).contains(&steepest),
        "banked {steepest} degrees"
    );
    assert!(strayed < 80.0, "strayed {strayed} ft from the altitude");
    let mut off = 0.0_f64;
    flown.watch(30.0, |flown| {
        off = off.max(wrap_180(flown.heading_deg() - selected).abs());
    });
    assert!(off < 2.0, "{off} degrees off the heading");
    let left_ft = (flown.height_ft() - start_ft).abs();
    assert!(left_ft < 40.0, "{left_ft} ft off the altitude");
}

#[test]
fn a_climb_at_a_vertical_speed_captures_the_selected_altitude() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.engage_level();
    flown.send(Command::Select(Select::Altitude(4_000.0)));
    flown.hands.throttle = 1.0;
    flown.press(AfcsKey::VerticalSpeed);
    flown.press(AfcsKey::Wheel(5));
    flown.fly(30.0);
    let rate = flown.deck.suite.sensed.air.unwrap().vs_fpm;
    let asked = flown.deck.suite.afcs.reference.vs_fpm;
    assert!(asked >= 300.0, "the wheel asked for {asked} fpm");
    assert!((rate - asked).abs() < 80.0, "climbs {rate} of {asked} fpm");
    flown.fly(240.0);
    assert_eq!(flown.deck.suite.afcs.vertical, Vertical::Altitude);
    let shown = flown.deck.suite.flight.altitude_ft.unwrap();
    assert!((shown - 4_000.0).abs() < 40.0, "level at {shown} ft");
}

#[test]
fn a_leg_of_the_plan_is_intercepted_and_tracked() {
    let mut flown = Flown::at(FIELD.moved(0.0, 3.0), 60.0);
    let point = |course, nm| {
        Box::new(sim3x_avionics::demo::point(
            "WAYPT",
            PointKind::Fix,
            course,
            nm,
        ))
    };
    for (index, (course, nm)) in [(270.0, 5.0), (90.0, 40.0)].into_iter().enumerate() {
        flown.send(Command::Plan(PlanCommand::Edit(PlanEdit::Insert(
            index,
            point(course, nm),
        ))));
    }
    flown.send(Command::Plan(PlanCommand::ActivateLeg(1)));
    flown.engage_level();
    let toward = sim3x_avionics::earth::wrap_360(flown.heading_deg() + 60.0);
    flown.send(Command::Select(Select::Heading(toward)));
    flown.press(AfcsKey::Nav);
    flown.fly(300.0);
    assert_eq!(flown.deck.suite.afcs.lateral, Lateral::Gps);
    let mut off_nm = 0.0_f64;
    flown.watch(60.0, |flown| {
        off_nm = off_nm.max(flown.place().about(FIELD, 90.0).across_nm.abs());
    });
    assert!(off_nm < 0.08, "{off_nm} nm off the leg");
}

#[test]
fn an_approach_is_flown_down_its_path_to_the_runway() {
    let mut flown = Flown::at(FIELD.moved(262.0, 24.0), 90.0);
    let procedures = sim3x_avionics::navdata::NavDb::procedures(&flown.world, "KTST");
    let approach = procedures
        .iter()
        .find(|head| head.guidance == sim3x_avionics::navdata::ApproachGuidance::Lpv)
        .expect("a satellite approach with a path");
    let load = PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: approach.key.clone(),
        transition: None,
        activate: true,
    };
    flown.send(Command::Plan(load));
    flown.engage_level();
    // Without a transition the final course is met on a heading the controller gives.
    let vector = sim3x_avionics::earth::wrap_360(flown.heading_deg() - 40.0);
    flown.send(Command::Select(Select::Heading(vector)));
    flown.send(Command::Select(Select::Altitude(2_000.0)));
    flown.press(AfcsKey::VerticalSpeed);
    flown.press(AfcsKey::Wheel(-5));
    flown.press(AfcsKey::Approach);
    let threshold = FIELD.moved(270.0, 0.5);
    let mut lowest = None;
    for _ in 0..(1_200.0 / STEP_S) as usize {
        flown.throttle_for(90.0);
        flown.step();
        let height = flown.height_ft() - sim3x_avionics::demo::FIELD_FT;
        if height < 250.0 {
            let place = flown.place().about(threshold, 90.0);
            lowest = Some((height, place.along_nm, place.across_nm));
            break;
        }
    }
    let (height_ft, along_nm, across_nm) = lowest.expect("the path was followed down");
    assert_eq!(flown.deck.suite.afcs.vertical, Vertical::Glidepath);
    assert!(across_nm.abs() < 0.03, "{across_nm} nm beside the course");
    let path_ft =
        -along_nm * sim3x_avionics::earth::FEET_PER_NM * 3.0_f64.to_radians().tan() + 50.0;
    assert!(
        (height_ft - path_ft).abs() < 60.0,
        "{height_ft} ft where the path is at {path_ft}"
    );
}

#[test]
fn the_pilot_keeps_the_throttle_and_the_rudder_and_gets_the_rest_back() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.engage_level();
    flown.hands = ControlInputs {
        throttle: 0.62,
        roll: 0.31,
        pitch: 0.02,
        yaw: 0.07,
    };
    flown.fly(2.0);
    let moved = |flown: &Flown| {
        let airframe = flown.board.airframe();
        airframe.servos().combine(
            airframe.pilot_controls(),
            servo_controls(flown.board.last_command()),
        )
    };
    let flying = moved(&flown);
    assert_eq!([flying.throttle, flying.yaw], [0.62, 0.07]);
    assert!(
        (flying.roll - 0.31).abs() > 0.05,
        "the servo has the ailerons"
    );

    flown.press(AfcsKey::Disconnect);
    // The display's next step releases the servos, the aeroplane's next cycle is by hand.
    flown.step();
    flown.step();
    assert!(!flown.deck.suite.afcs.engaged);
    assert_eq!(moved(&flown), flown.hands);
}

#[test]
fn a_pilot_who_forgets_the_throttle_keeps_the_speed_and_loses_the_altitude() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.engage_level();
    let start_ft = flown.height_ft();
    flown.hands.throttle = 0.2;
    flown.fly(60.0);
    let mut slowest = f64::MAX;
    flown.watch(60.0, |flown| {
        slowest = slowest.min(flown.deck.suite.sensed.air.unwrap().ias_kt);
    });
    let suite = &flown.deck.suite;
    assert_eq!(suite.afcs.limit, Some(SpeedLimit::Minimum));
    let [least_kt, _] = suite.aircraft.autopilot.speed_kt;
    assert!(slowest > least_kt - 4.0, "slowed to {slowest} kt");
    assert!(flown.height_ft() < start_ft - 200.0);
}

#[test]
fn the_trim_motor_takes_the_load_off_the_elevator_servo() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.engage_level();
    let before = flown.deck.suite.sensed.engine.pitch_trim.unwrap();
    // Slower flight needs the nose held up.
    flown.hands.throttle *= 0.72;
    flown.fly(90.0);
    let suite = &flown.deck.suite;
    let after = suite.sensed.engine.pitch_trim.unwrap();
    assert!(after > before + 0.02, "trimmed up from {before} to {after}");
    let effort = suite.sensed.servos.pitch_effort;
    assert!(effort.abs() < 0.08, "the servo still holds {effort}");
}

#[test]
fn the_trim_switch_takes_the_autopilot_off_and_moves_the_trim() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.engage_level();
    let trim = |flown: &Flown| flown.deck.suite.sensed.engine.pitch_trim.unwrap();
    let before = trim(&flown);
    flown.yoke.trim = 1;
    flown.fly(1.0);
    flown.yoke.trim = 0;
    let afcs = &flown.deck.suite.afcs;
    assert!(!afcs.engaged);
    assert!(matches!(afcs.disconnect, Some(Disconnect::Manual(_))));
    flown.fly(0.1);
    let moved = trim(&flown) - before;
    assert!((0.04..0.07).contains(&moved), "moved by {moved}");
}

#[test]
fn protection_pushes_harder_the_steeper_the_bank() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.fly(1.0);
    flown.hands.roll = 0.35;
    let mut felt = Vec::new();
    flown.watch(12.0, |flown| {
        let bank = flown.deck.suite.sensed.attitude.unwrap().roll_deg;
        felt.push((bank, flown.board.airframe().servos().aileron));
    });
    let share_at = |low: f64, high: f64| {
        let within = felt.iter().filter(|(bank, _)| (low..high).contains(bank));
        within.map(|(_, share)| *share).fold(0.0, f64::max)
    };
    assert_eq!(share_at(0.0, 40.0), 0.0, "no push before the limit");
    let (little, more) = (share_at(45.0, 47.0), share_at(50.0, 53.0));
    assert!(little > 0.0 && more > little, "{little} then {more}");
}
