//! What avionics installed in an aircraft read of its systems.

use sim_avionics_bay::{Signal, StepsTurned, Units, Untold, Why};

use super::*;
use crate::tests::logbook::{Logbook, LogbookMaker};
use crate::tests::one_bus::steady::{Kept, Steady, SteadyMaker, fifty_hz, told_by_one_bus};
use crate::tests::one_bus::{TUNED, TUNING};

/// A flight in the air on the aircraft of `package`, which has its systems if
/// `with_systems`, beside the avionics `avionics` makes.
pub(super) fn beside(package: &Package, with_systems: bool, avionics: SteadyMaker) -> Flight {
    let mut flight = if with_systems {
        package.simulator(OneBusMaker::of(&package.id))
    } else {
        let mut flight = Flight::new().unwrap();
        flight.bring_packages(&[package.folder()]);
        flight
    };
    flight.equip(vec![Rc::new(avionics)]).unwrap();
    package.fly_in(&mut flight).unwrap();
    flight
}

/// What the avionics kept at their last step.
pub(super) fn kept(flight: &Flight) -> Kept {
    let set = flight.avionics().expect("the avionics fit the aircraft");
    Steady::of(set).kept.clone()
}

/// The signals the avionics want and are not told, each with the reason.
fn untold(flight: &Flight) -> Vec<(Signal, Why)> {
    let untold = flight.untold_signals();
    let with_reason = |untold: &Untold| (untold.wanted.clone(), untold.why());
    untold.iter().map(with_reason).collect()
}

#[test]
fn avionics_read_what_the_last_step_of_the_systems_left() {
    // The systems step with the flight model, 120 times a second, and the avionics at
    // every sixth of those steps. A frame of a quarter second ends on a step of both.
    let package = Package::new("read");
    let maker = SteadyMaker::every(&package.id, model_steps(6));
    let mut flight = beside(&package, true, maker);
    assert_eq!(kept(&flight).named, SIGNALS.len(), "named with the power");
    assert_eq!(untold(&flight), []);
    assert_eq!(flight.untaken_asks(), []);

    fly(&mut flight, 1.0, 0.25);
    let after = kept(&flight);
    assert_eq!(after.steps, 20);
    assert_eq!(after.read, [Some(BUS_V), Some(0.0), Some(120.0)]);
    assert_eq!(
        flight.signal(STEPS),
        Some(120.0),
        "the step they read after"
    );

    work(&mut flight, FLAPS, ControlWork::ToDetent(1));
    fly(&mut flight, 0.5, 0.25);
    let running = [Some(BUS_V), Some(1.0), Some(180.0)];
    assert_eq!(kept(&flight).read, running, "the flap motor runs");

    assert!(flight.switch_systems_fault(DEAD_BATTERY, true));
    fly(&mut flight, 0.25, 0.25);
    let dead = [None, Some(0.0), Some(210.0)];
    assert_eq!(kept(&flight).read, dead, "a dead bus tells no volts");
}

#[test]
fn avionics_read_every_step_of_a_knob_without_ends_with_its_direction() {
    // The avionics step at every sixth step of the flight model and of the systems.
    let package = Package::new("tuned");
    let wants = vec![Signal::steps_turned(TUNED)];
    let maker = SteadyMaker::every(&package.id, model_steps(6)).wanting(wants);
    let mut flight = beside(&package, true, maker);
    assert_eq!(untold(&flight), []);
    let mut knob = StepsTurned::default();
    let mut turned_since = |flight: &mut Flight, turns: &[i32]| {
        for steps in turns {
            work(flight, TUNING, ControlWork::Turn(*steps));
        }
        fly(flight, 0.25, 0.25);
        knob.since_last(kept(flight).read[0])
    };
    assert_eq!(turned_since(&mut flight, &[]), 0);
    // Several turns in one instant are all there, and nothing is read twice.
    assert_eq!(turned_since(&mut flight, &[1, 1, 3]), 5);
    assert_eq!(turned_since(&mut flight, &[]), 0);
    assert_eq!(turned_since(&mut flight, &[2, -4]), -2);
    assert_eq!(flight.signal(TUNED), Some(3.0));
}

#[test]
fn a_signal_that_is_not_told_as_wanted_reads_as_nothing_and_is_named() {
    let package = Package::new("untold");
    let misspelt = Signal::quantity("bus.volt", "V");
    let other_states = Signal::state(FLAP_MOTOR, &["off", "starting", "running"]);
    let wants = vec![
        misspelt.clone(),
        Signal::quantity(BUS_VOLTS, "V"),
        other_states.clone(),
    ];
    let maker = SteadyMaker::every(&package.id, fifty_hz()).wanting(wants);
    let mut flight = beside(&package, true, maker);
    let reasons = [
        (misspelt, Why::NoSuchName),
        (other_states, Why::OtherStates),
    ];
    assert_eq!(untold(&flight), reasons);
    let told = flight.untold_signals().pop().and_then(|untold| untold.told);
    assert_eq!(told, Some(Signal::state(FLAP_MOTOR, &["off", "running"])));

    work(&mut flight, FLAPS, ControlWork::ToDetent(1));
    fly(&mut flight, 0.5, 0.25);
    assert_eq!(flight.signal(FLAP_MOTOR), Some(1.0));
    assert_eq!(kept(&flight).read, [None, Some(BUS_V), None]);
}

#[test]
fn avionics_in_an_aircraft_without_systems_are_told_nothing() {
    let package = Package::new("bare");
    let maker = SteadyMaker::every(&package.id, fifty_hz());
    let mut flight = beside(&package, false, maker);
    assert_eq!(
        flight.signal(BUS_VOLTS),
        None,
        "no systems in this aircraft"
    );
    let untaken: Vec<Why> = flight.untaken_asks().iter().map(Untold::why).collect();
    assert_eq!(untaken, [Why::NoSuchName], "it takes nothing either");
    let none_named = told_by_one_bus()
        .into_iter()
        .map(|want| (want, Why::NoSuchName));
    assert_eq!(untold(&flight), none_named.collect::<Vec<_>>());

    fly(&mut flight, 0.5, 0.25);
    let after = kept(&flight);
    assert_eq!(after.steps, 25);
    assert_eq!(after.named, 0);
    assert_eq!(after.read, [None, None, None]);
}

#[test]
fn signals_stand_at_the_instant_of_the_systems_last_step() {
    let package = Package::new("read_at");
    let slow = OneBusMaker::of(&package.id).stepping_every(model_steps(10));
    let mut flight = package.simulator(slow);
    let avionics = LogbookMaker {
        aircraft: package.id.clone(),
        period: model_steps(2),
        units: Units::default(),
    };
    flight.equip(vec![Rc::new(avionics)]).unwrap();
    package.fly_in(&mut flight).unwrap();
    fly(&mut flight, 1.0, 0.25);
    let entries = Logbook::entries_of(flight.avionics().unwrap());
    let steps = SIGNALS.iter().position(|name| *name == STEPS).unwrap();
    let told: Vec<(SimInstant, f64)> = entries
        .iter()
        .map(|entry| {
            let at = entry.signals_at.unwrap();
            assert!(at <= entry.airframe_at && entry.airframe_at <= entry.now);
            (at, entry.signals[steps].unwrap())
        })
        .collect();
    // Five steps of the avionics to one of the systems, all with the same signals.
    for run in told.chunks(5) {
        assert!(run.iter().all(|one| one == &run[0]), "{run:?}");
    }
    for pair in told.chunks(5).collect::<Vec<_>>().windows(2) {
        let ((before, _), (after, _)) = (pair[0][0], pair[1][0]);
        assert_eq!(after, before.advanced(model_steps(10)));
    }
}
