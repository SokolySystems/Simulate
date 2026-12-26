//! Keys and knobs that avionics brought, in flight.

use sim_avionics_bay::PanelUse;
use sim_scenario::SimTimeScale;

use super::*;
use crate::tests::two_axis::{STEP_HZ, State, TwoAxis, TwoAxisMaker};

/// One step of the avionics, seconds.
const STEP_S: f64 = 1.0 / STEP_HZ as f64;

fn controls() -> Vec<PanelControl> {
    vec![
        PanelControl::key("left", "menu", "MENU"),
        PanelControl::key("right", "menu", "MENU"),
        PanelControl::knob("left", "heading", "HDG").used_as(PanelUse::Heading),
    ]
}

fn flight() -> Flight {
    flight_of(controls())
}

fn flight_of(controls: Vec<PanelControl>) -> Flight {
    let maker = TwoAxisMaker::for_livery("n642sp").with_controls(controls);
    let mut flight = Flight::new().unwrap();
    flight.equip(vec![std::rc::Rc::new(maker)]).unwrap();
    flight.select_livery("c172s", "n642sp").unwrap();
    flight.restart().unwrap();
    flight
}

/// Flies `steps` steps of the avionics, a frame for each.
fn fly(flight: &mut Flight, steps: u32) {
    for _ in 0..steps {
        fly_at_once(flight, 1);
    }
}

/// Flies `steps` steps of the avionics in one frame.
fn fly_at_once(flight: &mut Flight, steps: u32) {
    let seconds = f64::from(steps) * STEP_S;
    let ran = flight.advance_by(seconds, Default::default(), SimTimeScale::RealTime);
    ran.unwrap();
}

fn state(flight: &Flight) -> State {
    TwoAxis::of(flight.avionics().unwrap()).state.clone()
}

/// What the avionics read of their controls at each step so far.
fn read(flight: &Flight) -> Vec<Vec<Option<f64>>> {
    state(flight).controls
}

/// What they read of the control at `place` at each step after the first `since`.
fn track(flight: &Flight, place: usize, since: usize) -> Vec<f64> {
    let steps = read(flight).into_iter().skip(since);
    steps.map(|told| told[place].unwrap()).collect()
}

fn work(flight: &mut Flight, name: &str, work: ControlWork) {
    let id = flight.control_called(name).unwrap();
    let taken = flight.work(CrewAction::WorkControl {
        panel_id: id.panel,
        control_id: id.control,
        work,
    });
    assert!(taken, "{name}");
}

const PRESS: ControlWork = ControlWork::ToDetent(1);

#[test]
fn a_set_reads_its_controls_in_an_aircraft_without_systems() {
    let mut flight = flight();
    assert!(
        !flight.has_systems(),
        "nobody took the simulator's own keys"
    );
    assert_eq!(flight.untold_signals(), []);
    let names: Vec<_> = state(&flight)
        .told_of
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert_eq!(names, ["left.menu", "right.menu", "left.heading"]);
    fly(&mut flight, 3);
    let since = read(&flight).len();
    work(&mut flight, "right.menu", PRESS);
    work(&mut flight, "left.heading", ControlWork::Turn(3));
    fly(&mut flight, 2);
    assert_eq!(track(&flight, 0, since), [0.0, 0.0]);
    assert_eq!(
        track(&flight, 1, since),
        [1.0, 1.0],
        "held while a knob turns"
    );
    assert_eq!(
        track(&flight, 2, since),
        [3.0, 3.0],
        "several clicks in a step"
    );
}

/// Every press shorter than a step is in for one step and out for one, in order, also when
/// the hand moves at the very instant of a step.
#[test]
fn no_short_press_is_lost() {
    let mut flight = flight();
    fly(&mut flight, 5);
    let since = read(&flight).len();
    for _ in 0..2 {
        work(&mut flight, "left.menu", PRESS);
        work(&mut flight, "left.menu", ControlWork::Release);
    }
    fly_at_once(&mut flight, 6);
    assert_eq!(track(&flight, 0, since), [1.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
}

/// Taken back to a moment with a key in and a knob turned, the flight has them so again and
/// repeats bit for bit while the hand stays on the key.
#[test]
fn the_controls_go_back_with_the_flight() {
    // Eight frames of a quarter of a second each, in which the avionics step fifty times.
    let two_seconds = |flight: &mut Flight| {
        for _ in 0..8 {
            let ran = flight.advance_by(0.25, Default::default(), SimTimeScale::RealTime);
            ran.unwrap();
        }
    };
    let mut flight = flight();
    two_seconds(&mut flight);
    work(&mut flight, "left.heading", ControlWork::Turn(-2));
    work(&mut flight, "left.menu", PRESS);
    (0..3).for_each(|_| two_seconds(&mut flight));
    let first = state(&flight);
    assert_eq!(flight.rewind_by_seconds(4.0).unwrap(), 4.0);
    let there = state(&flight);
    assert!(there.steps < first.steps);
    assert_eq!(there.controls.last(), first.controls.last());
    (0..2).for_each(|_| two_seconds(&mut flight));
    assert_eq!(state(&flight), first);
}

/// What was done after the moment a flight is taken back to has not been done, and a press
/// that has not ended there ends at the next step when no hand is on the key any more.
#[test]
fn a_flight_taken_back_drops_what_was_done_since() {
    let mut flight = flight();
    fly(&mut flight, 50);
    work(&mut flight, "left.menu", PRESS);
    fly(&mut flight, 100);
    work(&mut flight, "left.menu", ControlWork::Release);
    work(&mut flight, "left.heading", ControlWork::Turn(5));
    fly(&mut flight, 50);
    assert_eq!(read(&flight).last().unwrap()[2], Some(5.0));
    flight.rewind_by_seconds(4.0).unwrap();
    let since = read(&flight).len();
    assert_eq!(read(&flight).last().unwrap()[0], Some(1.0), "in the press");
    fly(&mut flight, 3);
    assert_eq!(track(&flight, 0, since), [0.0, 0.0, 0.0]);
    assert_eq!(track(&flight, 2, since), [0.0, 0.0, 0.0]);
}

/// A press that still waited for a step when the checkpoint was made comes back with it, and
/// no key stays in for ever by that.
#[test]
fn a_press_that_waited_in_a_checkpoint_ends() {
    let mut flight = flight();
    fly(&mut flight, 50);
    work(&mut flight, "left.menu", PRESS);
    let saved = flight.bay.saved();
    work(&mut flight, "left.menu", ControlWork::Release);
    flight.bay.restore(saved.as_ref());
    flight.release_unheld();
    let since = read(&flight).len();
    fly(&mut flight, 4);
    assert_eq!(track(&flight, 0, since), [1.0, 0.0, 0.0, 0.0]);
}

/// Controls that cannot stand beside each other leave the set without any, and switched on.
#[test]
fn a_name_that_stands_twice_is_refused() {
    let twice = [controls(), controls()].concat();
    let refused = Desk::new(&twice, &Cockpit::default());
    let id = "left.menu".to_owned();
    assert_eq!(refused.unwrap_err(), CockpitError::Twice { id });
}

/// The model places the left unit's controls and has one of avionics that are not aboard.
const PLACES: &str = r#"{"schema_version":1,"controls":[
    {"id":"left.menu","avionics":true},
    {"id":"left.heading","avionics":true,"push":"right.menu",
     "touch":[{"centre":[0,1,0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[1,1,1]}]},
    {"id":"third.menu","avionics":true}]}"#;

#[test]
fn a_control_that_the_model_has_no_place_for_is_told() {
    let mut flight = flight();
    let all = ["left.menu", "left.heading", "right.menu"];
    assert_eq!(flight.unplaced_controls(), all, "a model without any");
    flight.place_controls(Some(PLACES));
    let scene = flight.cockpit_3d_scene().unwrap();
    assert_eq!(scene.left_out(), ["third.menu"]);
    assert_eq!(
        flight.unplaced_controls(),
        ["left.menu"],
        "nothing to touch"
    );
}

/// The avionics change with the livery, and what the drawn cockpit works changes with them.
#[test]
fn the_cockpit_follows_the_avionics_installed() {
    let mut flight = flight();
    fly(&mut flight, 2);
    work(&mut flight, "left.menu", PRESS);
    let before = flight.cockpit_3d_generation();
    flight.select_livery("c172s", "n172sp").unwrap();
    fly(&mut flight, 1);
    assert!(flight.cockpit_3d_state().is_none());
    assert_ne!(flight.cockpit_3d_generation(), before);
    let gone = flight.work(CrewAction::WorkControl {
        panel_id: 0,
        control_id: 0,
        work: ControlWork::Release,
    });
    assert!(!gone);
    flight.select_livery("c172s", "n642sp").unwrap();
    fly(&mut flight, 1);
    assert_eq!(
        track(&flight, 0, 0),
        [0.0],
        "another set, with no hand on it"
    );
}

/// The keys of the keyboard work the control that is used as what they stand for, the first
/// of two; there is none for what no control is used as.
#[test]
fn a_key_works_the_first_control_used_as_what_it_stands_for() {
    let further = PanelControl::knob("right", "heading", "HDG").used_as(PanelUse::Heading);
    let maker = [controls(), vec![further]].concat();
    let mut flight = flight_of(maker);
    assert!(flight.work_used(PanelUse::Heading, Some(-1)));
    assert!(!flight.work_used(PanelUse::Heading, None), "it is no key");
    assert!(!flight.work_used(PanelUse::Baro, Some(1)));
    fly(&mut flight, 1);
    let told = read(&flight).last().unwrap().clone();
    assert_eq!(told[2..], [Some(-1.0), Some(0.0)]);
}
