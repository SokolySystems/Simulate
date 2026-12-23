//! Waypoints: finding one, what is known of it, and those the pilot stores.

use super::crew::Crew;
use crate::unit::act::{Act, Entry, Page, PointFor, PointWindow, Popup, Tabs};
use crate::unit::popup::choose_radio;
use sim3x_avionics::demo::point;
use sim3x_avionics::navdata::PointKind;

/// Types an identifier on the waypoint page.
fn look_up(crew: &mut Crew, ident: &str) {
    crew.unit.state.show(Page::Waypoint);
    crew.look();
    crew.tap(&Act::Enter(Entry::Point(PointFor::Look)));
    crew.enter(ident);
}

#[test]
fn the_pilot_says_which_of_two_waypoints_of_a_name_is_meant() {
    let mut crew = Crew::aboard();
    let mut other = point("TSV", PointKind::Ndb, 20.0, 80.0);
    other.khz = Some(365);
    crew.flier.world.more.push(other);
    look_up(&mut crew, "TSV");
    assert!(
        matches!(crew.top(), Some(Popup::Point(PointWindow::Found(found))) if found.points.len() == 2)
    );
    assert_eq!(crew.lettered("Duplicates Found"), 1);
    crew.tap_on(|act| matches!(act, Act::Take(PointFor::Look, p) if p.kind == PointKind::Ndb));
    let shown = crew.unit.state.subject(&crew.flier.suite).unwrap();
    assert_eq!((shown.kind, crew.top()), (PointKind::Ndb, None));
}

#[test]
fn a_beacon_is_tuned_in_kilohertz() {
    let mut crew = Crew::aboard();
    look_up(&mut crew, "FD");
    assert_eq!(crew.lettered("341 KHZ"), 1);
    assert_eq!(crew.lettered("MHZ"), 0);
    look_up(&mut crew, "ELM");
    assert_eq!(crew.lettered("116.20 MHZ"), 1);
}

#[test]
fn the_display_chooses_again_once_it_would_choose_what_the_pilot_did() {
    let mut crew = Crew::aboard();
    let ident = |crew: &Crew| {
        let shown = crew.unit.state.subject(&crew.flier.suite).unwrap();
        shown.ident.clone()
    };
    look_up(&mut crew, "KIVY");
    crew.pass(5.0);
    assert_eq!(ident(&crew), "KIVY");
    look_up(&mut crew, "KTST");
    let clear = sim3x_avionics::suite::fms::PlanCommand::Clear;
    crew.flier.send(sim3x_avionics::Command::Plan(clear));
    crew.pass(5.0);
    // With no plan the display chooses the nearest airport.
    let nearest = crew.flier.suite.nearest_airport.clone().unwrap().ident;
    assert_ne!(nearest, "KTST");
    assert_eq!(ident(&crew), nearest);
}

#[test]
fn the_lights_of_a_runway_are_tuned_with_a_touch() {
    let mut crew = Crew::aboard();
    look_up(&mut crew, "KABL");
    crew.tap(&Act::Tab(Tabs::Waypoint, 2));
    assert_eq!(crew.lettered("Hard Surface"), 1);
    crew.tap(&Act::Open(choose_radio("KABL Lights", 122_800)));
    let first = |act: &Act| {
        use sim3x_avionics::command::{Command, RadioCommand, TunerId};
        matches!(
            act,
            Act::SendClose(Command::Radio(RadioCommand::Standby(TunerId::Com(0), _)))
        )
    };
    crew.tap_on(first);
    assert_eq!(crew.flier.suite.radios.com[0].standby_khz, 122_800);
    // Those of a long runway burn all night, and a strip of grass has none.
    look_up(&mut crew, "KCOL");
    crew.tap(&Act::Tab(Tabs::Waypoint, 2));
    assert_eq!(
        (
            crew.lettered("Lights Freq"),
            crew.lettered("Full Time Lights")
        ),
        (0, 1)
    );
    look_up(&mut crew, "KHAL");
    crew.tap(&Act::Tab(Tabs::Waypoint, 2));
    assert_eq!(
        (crew.lettered("Turf Surface"), crew.lettered("No Lights")),
        (1, 1)
    );
}

#[test]
fn more_is_told_of_a_frequency_where_more_is_known() {
    let mut crew = Crew::aboard();
    look_up(&mut crew, "KCOL");
    crew.tap(&Act::Tab(Tabs::Waypoint, 1));
    assert_eq!(
        (crew.lettered("Tower  PT  *"), crew.lettered("ATIS  RX")),
        (1, 1)
    );
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Point(PointWindow::Frequency(..)))));
    assert_eq!(crew.lettered("0600-2200"), 1);
}

#[test]
fn the_radial_of_a_station_is_the_one_the_aircraft_is_on() {
    let mut crew = Crew::aboard();
    crew.flier.at = sim3x_avionics::demo::FIELD
        .moved(180.0, 10.0)
        .moved(90.0, 6.0);
    crew.pass(0.2);
    look_up(&mut crew, "TSV");
    // East of the station by true north, where the variation is eleven degrees west.
    assert_eq!(crew.lettered("Radial 101°M"), 1);
}
