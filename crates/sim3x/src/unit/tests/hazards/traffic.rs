//! The traffic page and the traffic on the map.

use sim_glass::Knob;

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::sensed::{DataLink, ReceiverState, Sensed, TrafficService};
use sim3x_avionics::suite::settings::{AltitudeMode, MapSetup, Shown};

use super::super::crew::Crew;
use super::{among, other};
use crate::unit::Key;
use crate::unit::act::{Act, HazardAct, Page, Popup, Setup, Tabs};

/// Four around: two that lie over each other, one high above, and one that taxies.
fn four(sensed: &mut Sensed) {
    let taxiing = sim3x_avionics::sensed::Traffic {
        on_ground: true,
        ..other(sensed, "AB4", [3.0, 200.0, -2_900.0])
    };
    sensed.traffic = Some(vec![
        other(sensed, "AB1", [4.0, 60.0, 1_000.0]),
        other(sensed, "AB2", [4.05, 61.0, -1_100.0]),
        other(sensed, "AB3", [5.0, 300.0, 5_000.0]),
        taxiing,
    ]);
}

fn on_page() -> Crew {
    let mut crew = among(four);
    crew.unit.state.show(Page::Traffic);
    crew.look();
    crew
}

fn picks(ident: &str) -> Act {
    Act::Hazard(HazardAct::Choose(Some(ident.to_owned())))
}

fn set_map(crew: &mut Crew, change: impl FnOnce(&mut MapSetup)) {
    let mut map = crew.flier.suite.settings.map;
    change(&mut map);
    crew.flier.send(Command::Set(Setting::Map(map)));
    crew.pass(0.1);
}

#[test]
fn its_range_is_its_own_and_goes_through_four_settings() {
    let mut crew = on_page();
    let map = crew.unit.state.map.range_nm();
    assert_eq!(crew.unit.state.hazards.rings_nm(), [2.0, 6.0]);
    crew.tap(&Act::Hazard(HazardAct::ZoomTraffic(-1)));
    assert_eq!(crew.unit.state.hazards.rings_nm(), [6.0, 12.0]);
    crew.turn(Knob::Right, true, -5);
    assert_eq!(crew.unit.state.hazards.rings_nm(), [12.0, 40.0]);
    crew.turn(Knob::Right, true, 9);
    assert_eq!(crew.unit.state.hazards.rings_nm(), [0.5, 2.0]);
    assert_eq!(crew.unit.state.map.range_nm().to_bits(), map.to_bits());
}

#[test]
fn an_aircraft_is_picked_out_and_next_turns_to_the_one_behind_it() {
    let mut crew = on_page();
    assert_eq!(crew.lettered("CR: "), 0);
    crew.tap_on(|act| *act == picks("AB1") || *act == picks("AB2"));
    let first = crew.unit.state.hazards.chosen.clone().unwrap();
    assert_eq!([crew.lettered("CR: "), crew.lettered("TRK: ")], [1, 1]);
    assert_eq!(crew.lettered("Next"), 1);
    let behind = if first == "AB1" { "AB2" } else { "AB1" };
    // The button lies over the scope, so it is the topmost that picks out the other.
    crew.tap(&picks(behind));
    assert_eq!(crew.unit.state.hazards.chosen.as_deref(), Some(behind));
    crew.tap(&Act::Hazard(HazardAct::Choose(None)));
    assert_eq!(crew.lettered("CR: "), 0);
}

#[test]
fn the_others_are_told_less_of_while_one_is_picked_out() {
    let mut crew = on_page();
    crew.flier.send(Command::Set(Setting::Hazards({
        let mut setup = crew.flier.suite.settings.hazards;
        setup.traffic.altitude = AltitudeMode::Unrestricted;
        setup
    })));
    crew.pass(0.1);
    assert_eq!(crew.lettered("+50"), 1);
    crew.unit
        .state
        .hazards
        .act(HazardAct::Choose(Some("AB1".to_owned())));
    crew.look();
    assert_eq!([crew.lettered("+50"), crew.lettered("+10")], [0, 1]);
}

#[test]
fn the_box_says_how_the_receiver_is_and_which_heights_are_shown() {
    let mut crew = on_page();
    assert_eq!(
        [crew.lettered("ADS: OPER"), crew.lettered("ALT: NORM")],
        [1, 1]
    );
    assert_eq!(
        crew.lettered("AB3"),
        0,
        "five thousand feet above is left out"
    );
    crew.key(Key::Menu);
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Choices(c)) if c.title == "Alt Mode"));
    crew.tap_on(|act| {
        matches!(act, Act::SendClose(Command::Set(Setting::Hazards(setup)))
            if setup.traffic.altitude == AltitudeMode::Above)
    });
    crew.key(Key::Back);
    assert_eq!([crew.lettered("ALT: ABV"), crew.lettered("AB3")], [1, 1]);
    for (fault, word) in [
        (standby as fn(&mut Sensed), "ADS: STBY"),
        (without_place, "ADS: UNAVL"),
        (failed, "ADS: FAIL"),
    ] {
        crew.flier.fault = fault;
        crew.pass(0.2);
        assert_eq!(crew.lettered(word), 1, "{word}");
        assert_eq!(crew.flier.suite.sensed.traffic, None);
    }
}

fn state(sensed: &mut Sensed, state: ReceiverState) {
    four(sensed);
    sensed.data_link.state = state;
}

fn standby(sensed: &mut Sensed) {
    state(sensed, ReceiverState::Standby);
}

fn without_place(sensed: &mut Sensed) {
    state(sensed, ReceiverState::Unavailable);
}

fn failed(sensed: &mut Sensed) {
    sensed.data_link = DataLink::default();
}

#[test]
fn a_page_taken_out_is_passed_over_and_its_filters_are_off() {
    let mut crew = on_page();
    crew.key(Key::Menu);
    crew.tap_on(|act| {
        matches!(act, Act::Send(Command::Set(Setting::Hazards(setup))) if !setup.traffic.page)
    });
    crew.key(Key::Back);
    // In sight it can still be put back; left, it is gone.
    assert_eq!(crew.unit.state.page, Page::Traffic);
    crew.unit.state.show(Page::Terrain);
    crew.look();
    crew.page_knob(1);
    assert_eq!(crew.unit.state.page, Page::Info);
    crew.unit.state.tabs.insert(Tabs::MapSetup, 6);
    crew.open(Popup::Setup(Setup::Map));
    crew.tap_on(
        |act| matches!(act, Act::Send(Command::Set(Setting::Hazards(setup))) if setup.traffic.page),
    );
    crew.key(Key::Back);
    crew.page_knob(-1);
    assert_eq!(crew.unit.state.page, Page::Traffic);
}

#[test]
fn the_map_shows_symbols_labels_and_names_up_to_ranges_of_their_own() {
    let mut crew = among(four);
    let shown = |crew: &Crew| [crew.lettered("+10"), crew.lettered("AB1")];
    assert_eq!(shown(&crew), [1, 1], "at three miles all can be read");
    set_map(&mut crew, |map| map.traffic.idents = Shown::UpTo(2));
    assert_eq!(shown(&crew), [1, 0]);
    set_map(&mut crew, |map| map.traffic.labels = Shown::Off);
    assert_eq!(shown(&crew), [0, 0]);
    let with = crew.scene_bytes();
    set_map(&mut crew, |map| map.traffic.symbols = Shown::UpTo(2));
    assert!(crew.scene_bytes() < with, "nor the symbols");
}

#[test]
fn what_taxies_is_on_the_map_only_when_the_aircraft_is_near_the_ground() {
    let mut crew = among(four);
    set_map(&mut crew, |map| map.traffic.labels = Shown::Off);
    assert_eq!(crew.lettered("AB4"), 0);
    crew.flier.suite.flight.above_ground_ft = Some(1_400.0);
    crew.look();
    assert_eq!(crew.lettered("AB4"), 1);
    crew.unit.state.show(Page::Traffic);
    crew.flier.suite.flight.above_ground_ft = Some(5_000.0);
    crew.look();
    assert_eq!(crew.lettered("AB4"), 1, "always on its own page");
}

#[test]
fn the_signs_say_what_is_received() {
    let mut crew = among(|sensed| {
        four(sensed);
        sensed.data_link.uplink = false;
    });
    assert_eq!(
        crew.flier.suite.sensed.traffic_service(),
        TrafficService::AirToAir
    );
    let limited = crew.scene_bytes();
    crew.flier.fault = |sensed| {
        four(sensed);
        sensed.data_link.uplink = true;
    };
    crew.pass(0.1);
    assert_eq!(
        crew.flier.suite.sensed.traffic_service(),
        TrafficService::Full
    );
    assert_ne!(
        crew.scene_bytes(),
        limited,
        "the cross over the dish is gone"
    );
}

#[test]
fn the_page_names_the_aircraft_until_the_names_are_switched_off() {
    let mut crew = on_page();
    assert_eq!(crew.lettered("AB1"), 1);
    crew.key(Key::Menu);
    crew.tap_on(|act| {
        matches!(act, Act::Send(Command::Set(Setting::Hazards(setup))) if !setup.traffic.idents)
    });
    crew.key(Key::Back);
    assert_eq!([crew.lettered("AB1"), crew.lettered("+10")], [0, 1]);
}

#[test]
fn alerts_that_were_switched_off_are_on_again_at_power_up() {
    let mut crew = on_page();
    crew.key(Key::Menu);
    crew.tap_on(|act| {
        matches!(act, Act::Send(Command::Set(Setting::Hazards(setup))) if !setup.traffic.alerts)
    });
    let suite = &crew.flier.suite;
    assert!(!suite.settings.hazards.traffic.alerts);
    let after = sim3x_avionics::Suite::new(suite.aircraft.clone());
    assert!(after.settings.hazards.traffic.alerts);
}

#[test]
fn an_aircraft_touched_on_the_map_tells_how_far_and_how_high_it_is() {
    let mut crew = among(four);
    let at = crew.flier.suite.hazards.traffic[0].traffic.at;
    let map = crew.unit.projection.unwrap();
    crew.finger(&[map.project(at.lat_deg, at.lon_deg)]);
    assert!(crew.lettered("+1000FT") + crew.lettered("-1100FT") > 0);
    assert!(crew.lettered("4.0NM") + crew.lettered("4.1NM") > 0);
}

#[test]
fn the_maps_menu_switches_the_traffic_and_the_terrain() {
    let mut crew = among(four);
    assert_eq!(crew.lettered("AB1"), 1);
    crew.key(Key::Menu);
    crew.tap_on(
        |act| matches!(act, Act::Send(Command::Set(Setting::Map(map))) if !map.layers.traffic),
    );
    crew.tap_on(
        |act| matches!(act, Act::Send(Command::Set(Setting::Map(map))) if map.layers.terrain),
    );
    crew.key(Key::Back);
    assert_eq!(crew.lettered("AB1"), 0);
    assert!(crew.flier.suite.settings.map.layers.terrain);
}
