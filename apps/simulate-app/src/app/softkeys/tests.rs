//! Function keys on the softkeys of two displays, in flight.

use std::rc::Rc;

use sim_avionics_bay::{PanelControl, PanelUse};
use sim_scenario::SimTimeScale;

use super::*;
use crate::tests::two_axis::{STEP_HZ, TwoAxis, TwoAxisMaker};

fn flight(units: &[&str]) -> Flight {
    let softkey = |unit: &str, number| {
        let name = format!("softkey_{number}");
        PanelControl::key(unit, &name, &name).used_as(PanelUse::Softkey(number))
    };
    let controls = units
        .iter()
        .flat_map(|unit| [softkey(unit, 1), softkey(unit, 2)])
        .chain([PanelControl::key("audio", "menu", "MENU")]);
    let maker = TwoAxisMaker::for_livery("n642sp").with_controls(controls.collect());
    let mut flight = Flight::new().unwrap();
    flight.equip(vec![Rc::new(maker)]).unwrap();
    flight.select_livery("c172s", "n642sp").unwrap();
    flight.restart().unwrap();
    flight
}

/// What the avionics read of their softkeys after another step.
fn read(flight: &mut Flight) -> Vec<bool> {
    let step_s = 1.0 / STEP_HZ as f64;
    let ran = flight.advance_by(step_s, Default::default(), SimTimeScale::RealTime);
    ran.unwrap();
    let set = TwoAxis::of(flight.avionics().unwrap());
    let told = set.state.controls.last().unwrap();
    let softkeys = told.len() - 1;
    told.iter()
        .take(softkeys)
        .map(|value| *value == Some(1.0))
        .collect()
}

const DOWN: Stroke = Stroke {
    number: 2,
    pressed: true,
    repeat: false,
    shift: true,
};
const UP: Stroke = Stroke {
    pressed: false,
    ..DOWN
};
const REPEAT: Stroke = Stroke {
    repeat: true,
    ..DOWN
};

#[test]
fn a_softkey_is_in_for_as_long_as_its_key_is_down() {
    let mut flight = flight(&["left"]);
    let mut keys = Softkeys::default();
    assert!(keys.stroke(&mut flight, DOWN, None));
    assert_eq!(read(&mut flight), [false, true]);
    // Shift is let go first, and the keyboard repeats the key meanwhile.
    let late = Stroke {
        shift: false,
        ..REPEAT
    };
    assert!(keys.stroke(&mut flight, late, None));
    assert_eq!(read(&mut flight), [false, true]);
    let up = Stroke { shift: false, ..UP };
    assert!(keys.stroke(&mut flight, up, None));
    assert_eq!(read(&mut flight), [false, false]);
    assert!(!keys.stroke(&mut flight, up, None), "it holds nothing now");
}

#[test]
fn it_is_that_of_the_display_pointed_at_or_of_the_first() {
    for (pointed, in_) in [
        (None, [false, true, false, false]),
        (Some("right"), [false, false, false, true]),
        // The audio panel has keys and no softkeys.
        (Some("audio"), [false, true, false, false]),
    ] {
        let mut flight = flight(&["left", "right"]);
        let mut keys = Softkeys::default();
        assert!(keys.stroke(&mut flight, DOWN, pointed));
        assert_eq!(read(&mut flight), in_, "{pointed:?}");
    }
}

/// Without Shift, or without a softkey, the key goes on to what the simulator does with it.
#[test]
fn the_simulator_keeps_its_own_function_keys() {
    let mut flight = flight(&["left"]);
    let mut keys = Softkeys::default();
    let plain = Stroke {
        shift: false,
        ..DOWN
    };
    assert!(!keys.stroke(&mut flight, plain, None));
    let none = Stroke { number: 7, ..DOWN };
    assert!(!keys.stroke(&mut flight, none, None));
    assert_eq!(read(&mut flight), [false, false]);
    let mut bare = Flight::new().unwrap();
    assert!(!keys.stroke(&mut bare, DOWN, None));
}

/// The window lost the focus and its keyboard with it: the key came up unseen.
#[test]
fn a_softkey_whose_key_came_up_unseen_is_let_go() {
    let mut flight = flight(&["left"]);
    let mut keys = Softkeys::default();
    keys.stroke(&mut flight, DOWN, None);
    assert_eq!(read(&mut flight), [false, true]);
    flight.take_hands_off();
    assert_eq!(read(&mut flight), [false, false]);
    let plain = Stroke {
        shift: false,
        ..DOWN
    };
    assert!(
        !keys.stroke(&mut flight, plain, None),
        "the simulator's again"
    );
}
