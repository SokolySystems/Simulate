//! Installed avionics beside the tablet and the keyboard, on a flight as the app flies it.

mod brought_cabin;
mod cockpit_screens;
mod display_only;
mod on_screen;

use std::cell::RefCell;
use std::rc::Rc;

use sim_avionics_bay::{InstalledAvionics, PanelControl, RoutePoint};
use sim_core::ControlInputs;
use sim_flight_chain::ServoShares;
use sim_input::{InputMapper, ProfileLibrary};
use sim_maplibre::{GoogleTilesConfig, SecretString};
use winit::keyboard::KeyCode;

use super::*;
use crate::bench::Bench;
use crate::controls::KeyBindings;
use crate::keyboard::Keyboard;
use crate::map_rig::ScenerySource;
use crate::tests::two_axis::panel::{TwoAxisPanel, Watch};
use crate::tests::two_axis::{Shelf, State, TwoAxis, TwoAxisMaker};

const FRAME_S: f64 = 0.05;
const CRUISE: ControlInputs = ControlInputs {
    pitch: 0.0,
    roll: 0.0,
    yaw: 0.0,
    throttle: 0.72,
};

/// What a test sees of the avionics made up for it.
struct Seen {
    panel: Rc<RefCell<Watch>>,
    shelf: Rc<Shelf>,
}

/// The equipment of N642SP, whose panel and maker are watched.
fn equipment() -> (Equipment, Seen) {
    equipment_of(TwoAxisMaker::for_livery("n642sp"))
}

/// The panel and the sets of `maker`, watched.
fn equipment_of(maker: TwoAxisMaker) -> (Equipment, Seen) {
    let panel = TwoAxisPanel::default();
    let seen = Seen {
        panel: Rc::clone(&panel.watch),
        shelf: Rc::clone(&maker.shelf),
    };
    let equipment = Equipment::default().with(Rc::new(maker), Box::new(panel));
    (equipment, seen)
}

fn bench() -> (Bench, Seen) {
    let (equipment, seen) = equipment();
    (Bench::new(equipment).unwrap(), seen)
}

/// The same in a window of `size_px` over the ground on this disk; `None` on a computer
/// that cannot draw.
fn on_a_screen(size_px: [u32; 2]) -> Option<(Bench, Seen)> {
    let (equipment, seen) = equipment();
    let bench = Bench::over(ScenerySource::Catalog, equipment, size_px).unwrap();
    Some((bench?, seen))
}

/// Imagery that may only be looked at. No server is there; that some could come is enough.
fn display_only_imagery() -> GoogleTilesConfig {
    GoogleTilesConfig {
        root_url: "http://127.0.0.1:1/root.json".to_owned(),
        ..GoogleTilesConfig::byok(SecretString::new("no key"))
    }
}

fn state(bench: &Bench) -> State {
    TwoAxis::of(bench.avionics().unwrap()).state.clone()
}

fn set(bench: &mut Bench) -> &mut TwoAxis {
    TwoAxis::of_mut(bench.avionics_mut().unwrap())
}

fn on_panel(bench: &Bench) -> Vec<String> {
    let route = bench.avionics().unwrap().route().unwrap();
    route.into_iter().map(|point| point.ident).collect()
}

fn press(bench: &mut Bench, action: CockpitAction) -> bool {
    let rig = bench.screen.as_mut().map(|screen| &mut screen.rig);
    bench.desk.press_key(action, &mut bench.flight, rig)
}

#[test]
fn a_change_of_the_route_on_one_reaches_the_other() {
    let (mut bench, _) = bench();
    bench.enter_on_tablet(&["KDOV", "ENO", "KPHL"]);
    bench.attend();
    assert_eq!(on_panel(&bench), ["KDOV", "ENO", "KPHL"]);

    let set = TwoAxis::of_mut(bench.avionics_mut().unwrap());
    let mut route = set.route().unwrap();
    route.remove(1);
    set.use_route(&route);
    bench.attend();
    assert_eq!(bench.tablet_route(), ["KDOV", "KPHL"]);
    bench.attend();
    assert_eq!(on_panel(&bench), ["KDOV", "KPHL"], "it does not come back");

    // A tablet without a route has none to offer, and the one in use goes on.
    bench.enter_on_tablet(&[]);
    bench.attend();
    assert_eq!(on_panel(&bench), ["KDOV", "KPHL"]);
    bench.enter_on_tablet(&["KPHL"]);
    bench.attend();

    let set = TwoAxis::of_mut(bench.avionics_mut().unwrap());
    set.use_route(&[]);
    bench.attend();
    assert!(bench.tablet_route().is_empty());
}

#[test]
fn a_route_offered_to_a_crew_that_is_asked_first_waits_for_their_answer() {
    let (mut bench, _) = bench();
    bench.fly(1.0, FRAME_S, CRUISE).unwrap();
    bench.enter_on_tablet(&["KDOV"]);
    bench.attend();
    TwoAxis::of_mut(bench.avionics_mut().unwrap())
        .state
        .asks_first = true;
    bench.enter_on_tablet(&["ENO", "KPHL"]);
    bench.engage_on_tablet();
    bench.attend();
    assert_eq!(on_panel(&bench), ["KDOV"], "the crew has not answered");
    assert_eq!(bench.tablet_route(), ["ENO", "KPHL"]);
    assert_eq!(state(&bench).offered.len(), 2);
    // One autopilot flies all the same, and the tablet does not claim that it is on its route.
    assert!(!bench.tablet_flies() && state(&bench).flying);
    assert!(bench.tablet.status_banner.contains("ACCEPT THE ROUTE"));

    TwoAxis::of_mut(bench.avionics_mut().unwrap()).accept_route();
    bench.attend();
    assert_eq!(on_panel(&bench), ["ENO", "KPHL"]);
    assert_eq!(bench.tablet_route(), ["ENO", "KPHL"]);
}

#[test]
fn a_new_set_gets_the_route_of_the_tablet() {
    let (mut bench, seen) = bench();
    bench.enter_on_tablet(&["KPHL"]);
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    bench.wear("n172sp").unwrap();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    assert!(bench.avionics().is_none());
    bench.enter_on_tablet(&["KDOV", "ENO"]);
    bench.wear("n642sp").unwrap();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    assert!(seen.shelf.log().iter().any(|line| line == "N642SP off"));
    assert_eq!(on_panel(&bench), ["KDOV", "ENO"]);
    assert_eq!(bench.tablet_route(), ["KDOV", "ENO"]);
}

#[test]
fn a_route_that_only_the_avionics_remember_is_shown_on_the_tablet() {
    let (mut bench, _) = bench();
    let set = TwoAxis::of_mut(bench.avionics_mut().unwrap());
    set.use_route(&[RoutePoint {
        ident: "KPHL".to_owned(),
        latitude_deg: 39.872,
        longitude_deg: -75.241,
    }]);
    bench.restart().unwrap();
    bench.attend();
    assert_eq!(bench.tablet_route(), ["KPHL"]);
    assert_eq!(on_panel(&bench), ["KPHL"]);
}

#[test]
fn startup_hands_over_once_after_the_first_readings() {
    for testing in [false, true] {
        let (mut bench, _) = bench();
        set(&mut bench).state.testing = testing;
        bench.enter_on_tablet(&["ENO", "KPHL"]);
        bench.engage_on_tablet();
        bench.attend();
        assert!(!bench.tablet_flies());
        assert_eq!(state(&bench).handed_over, 0);
        bench.fly(FRAME_S, FRAME_S, CRUISE).unwrap();
        assert_eq!(state(&bench).steps, 1);
        assert_eq!(state(&bench).handed_over, 1);
        assert_eq!(state(&bench).flying, !testing);
        set(&mut bench).state.testing = false;
        bench.fly(4.0 * FRAME_S, FRAME_S, CRUISE).unwrap();
        assert_eq!(state(&bench).handed_over, 1);
        assert_eq!(state(&bench).flying, !testing);
        let banner = if testing {
            "AUTOPILOT DID NOT ENGAGE ON THE PANEL: YOU FLY"
        } else {
            "AUTOPILOT IS ON THE PANEL, WITH THIS ROUTE"
        };
        assert_eq!(bench.tablet.status_banner, banner);
    }
}

#[test]
fn one_autopilot_flies_at_a_time() {
    let (mut bench, _) = bench();
    bench.fly(1.0, FRAME_S, CRUISE).unwrap();
    bench.enter_on_tablet(&["ENO", "KPHL"]);
    bench.engage_on_tablet();
    bench.fly(1.0, FRAME_S, CRUISE).unwrap();
    assert!(!bench.tablet_flies(), "the tablet handed it over");
    let set = state(&bench);
    assert!(set.flying && set.follows_route);
    assert_eq!(on_panel(&bench), ["ENO", "KPHL"]);

    // The other tail has no avionics to hand it to.
    bench.wear("n172sp").unwrap();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    bench.engage_on_tablet();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    assert!(bench.tablet_flies());
}

#[test]
fn a_set_that_does_not_engage_leaves_the_aircraft_to_the_pilot() {
    let (mut bench, _) = bench();
    bench.fly(1.0, FRAME_S, CRUISE).unwrap();
    bench.enter_on_tablet(&["ENO", "KPHL"]);
    set(&mut bench).state.testing = true;
    bench.engage_on_tablet();
    bench.fly(4.0 * FRAME_S, FRAME_S, CRUISE).unwrap();
    assert!(!bench.tablet_flies() && !state(&bench).flying);
    assert_eq!(bench.flight.servo_shares(), ServoShares::RELEASED);
    assert_eq!(
        state(&bench).handed_over,
        1,
        "it is not asked in every frame"
    );
    assert_eq!(
        bench.tablet.status_banner,
        "AUTOPILOT DID NOT ENGAGE ON THE PANEL: YOU FLY"
    );

    // The pilot asks again once it has tested itself.
    set(&mut bench).state.testing = false;
    bench.engage_on_tablet();
    bench.fly(4.0 * FRAME_S, FRAME_S, CRUISE).unwrap();
    assert!(!bench.tablet_flies() && state(&bench).flying);
    assert!(bench.flight.servo_shares().connected());
    assert_eq!(
        bench.tablet.status_banner,
        "AUTOPILOT IS ON THE PANEL, WITH THIS ROUTE"
    );
}

#[test]
fn the_banner_names_no_route_where_the_tablet_has_none() {
    for in_the_set in [&[][..], &["KPHL"]] {
        let (mut bench, _) = bench();
        bench.enter_on_tablet(in_the_set);
        bench.fly(1.0, FRAME_S, CRUISE).unwrap();
        bench.enter_on_tablet(&[]);
        bench.engage_on_tablet();
        bench.attend();
        assert!(state(&bench).flying);
        assert_eq!(on_panel(&bench), in_the_set);
        assert_eq!(bench.tablet.status_banner, "AUTOPILOT IS ON THE PANEL");
    }
}

#[test]
fn a_set_without_routes_leaves_the_tablet_its_own() {
    let maker = TwoAxisMaker::for_livery("n642sp").without_routes();
    let mut bench = Bench::new(equipment_of(maker).0).unwrap();
    bench.enter_on_tablet(&["ENO", "KPHL"]);
    bench.tablet.progress.to_fix = Some(1);
    bench.fly(1.0, FRAME_S, CRUISE).unwrap();
    bench.engage_on_tablet();
    bench.fly(4.0 * FRAME_S, FRAME_S, CRUISE).unwrap();
    follow_active_point(&bench.flight, &mut bench.tablet);
    assert!(!bench.tablet_flies() && state(&bench).flying);
    assert_eq!(bench.tablet.status_banner, "AUTOPILOT IS ON THE PANEL");
    assert_eq!(bench.tablet_route(), ["ENO", "KPHL"]);
    assert_eq!(bench.tablet.progress.to_fix, Some(1));
    let set = state(&bench);
    assert!(
        set.offered.is_empty() && set.route.is_empty(),
        "none offered"
    );

    // The same once the tablet has none: there is nothing to follow in the set either.
    bench.enter_on_tablet(&[]);
    follow_active_point(&bench.flight, &mut bench.tablet);
    assert_eq!(bench.tablet.progress.to_fix, Some(1));
}

#[test]
fn the_tablet_shows_the_point_the_avionics_fly_to() {
    let (mut bench, _) = bench();
    bench.enter_on_tablet(&["KDOV", "ENO", "KPHL"]);
    bench.attend();
    TwoAxis::of_mut(bench.avionics_mut().unwrap()).state.active = 2;
    follow_active_point(&bench.flight, &mut bench.tablet);
    assert_eq!(bench.tablet.progress.to_fix, Some(2));
}

#[test]
fn keys_stand_for_the_knobs() {
    let (mut bench, _) = bench();
    bench.fly(0.5, FRAME_S, CRUISE).unwrap();
    assert!(press(&mut bench, CockpitAction::ToggleAutopilot), "its own");
    assert!(state(&bench).flying);
    let shared = [
        (CockpitAction::HeadingBugLeft, PanelKey::HeadingLeft),
        (CockpitAction::HeadingBugRight, PanelKey::HeadingRight),
        (CockpitAction::SyncHeadingBug, PanelKey::HeadingSync),
        (CockpitAction::BaroDown, PanelKey::BaroDown),
        (CockpitAction::BaroUp, PanelKey::BaroUp),
        (CockpitAction::SyncBaroQnh, PanelKey::BaroLocal),
    ];
    for (action, key) in shared {
        assert!(!press(&mut bench, action), "the instruments have it too");
        assert_eq!(state(&bench).keys.last(), Some(&key));
    }
    assert!(!press(&mut bench, CockpitAction::ToggleHud));

    bench.wear("n172sp").unwrap();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    for action in [CockpitAction::ToggleAutopilot, CockpitAction::TogglePfd] {
        assert!(!press(&mut bench, action), "an aircraft with dials");
    }
}

#[test]
fn the_panel_is_told_which_set_is_flown_and_when_none_is() {
    let (mut bench, seen) = bench();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    let first = seen.panel.borrow().unit;
    assert!(first.is_some());
    bench.restart().unwrap();
    bench.attend();
    let second = seen.panel.borrow().unit;
    assert!(second.is_some() && second != first, "another set");
    bench.wear("n172sp").unwrap();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    assert_eq!(seen.panel.borrow().unit, None);
    bench.wear("n642sp").unwrap();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    assert!(seen.panel.borrow().unit.is_some());
    bench.close();
    assert_eq!(seen.panel.borrow().unit, None, "the app is closed");
    assert_eq!(seen.shelf.log().last().unwrap(), "N642SP off");
}

#[test]
fn a_set_that_a_rewind_brings_back_has_its_old_number() {
    let (mut bench, seen) = bench();
    bench.fly(2.0, FRAME_S, CRUISE).unwrap();
    let first = seen.panel.borrow().unit;
    assert!(first.is_some());
    bench.wear("n172sp").unwrap();
    bench.fly(1.0, FRAME_S, CRUISE).unwrap();
    assert_eq!(seen.panel.borrow().unit, None);
    bench.rewind(2.0).unwrap();
    bench.attend();
    assert_eq!(seen.panel.borrow().unit, first, "the same set");

    // It wears the other livery still. The next set is a new one, whatever came back.
    bench.fly(0.5, FRAME_S, CRUISE).unwrap();
    assert_eq!(seen.panel.borrow().unit, None);
    bench.wear("n642sp").unwrap();
    bench.fly(0.5, FRAME_S, CRUISE).unwrap();
    assert!(seen.panel.borrow().unit > first);
}

#[test]
fn the_talk_key_is_held_until_it_is_let_go_or_the_menu_opens() {
    let (mut bench, _) = bench();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    let keys = KeyBindings::default();
    let mut mapper = InputMapper::new(ProfileLibrary::default());
    let mut keyboard = Keyboard::default();
    for pressed in [true, true, false, true] {
        let flight = &mut bench.flight;
        let code = KeyCode::Delete;
        assert!(keyboard.handle_code(code, pressed, &keys, &mut mapper, flight));
        assert_eq!(state(&bench).talking, pressed);
    }
    keyboard.release_all(&mut mapper, &mut bench.flight);
    assert!(!state(&bench).talking);

    // An aircraft with dials has nothing to talk on, and nothing happens.
    bench.wear("n172sp").unwrap();
    bench.fly(0.1, FRAME_S, CRUISE).unwrap();
    assert!(keyboard.handle_code(KeyCode::Delete, true, &keys, &mut mapper, &mut bench.flight));
}

/// A key of the keyboard turns the set's own knob where it brought one, and comes as a
/// [`PanelKey`] where it did not. Never both, or a click would count twice.
#[test]
fn a_key_is_a_control_or_a_panel_key_and_never_both() {
    let heading = PanelControl::knob("left", "heading", "HDG").used_as(PanelUse::Heading);
    let maker = TwoAxisMaker::for_livery("n642sp").with_controls(vec![heading]);
    let (equipment, _seen) = equipment_of(maker);
    let mut flight = Flight::new().unwrap();
    let mut desk = PanelDesk::new(equipment, &mut flight).unwrap();
    flight.select_livery("c172s", "n642sp").unwrap();
    flight.restart().unwrap();
    for action in [CockpitAction::HeadingBugRight, CockpitAction::BaroUp] {
        assert!(
            !desk.press_key(action, &mut flight, None),
            "the dials follow too"
        );
    }
    flight
        .advance_by(0.1, CRUISE, sim_scenario::SimTimeScale::RealTime)
        .unwrap();
    let state = &TwoAxis::of(flight.avionics().unwrap()).state;
    assert_eq!(state.controls.last().unwrap(), &[Some(1.0)]);
    assert_eq!(state.keys, [PanelKey::BaroUp]);
}
