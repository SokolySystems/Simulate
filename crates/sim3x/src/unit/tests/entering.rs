//! Keypads.

use super::crew::Crew;
use crate::unit::act::{Act, Entry, KeyCap, NumberFor, Page, PointFor, Popup};
use sim3x_avionics::command::{Command, RadioCommand, TunerId};

#[test]
fn a_frequency_is_typed_into_standby_and_swapped() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Frequency(TunerId::Com(0))));
    crew.enter("12345");
    assert_eq!(crew.flier.suite.radios.com[0].standby_khz, 123_450);
    crew.tap(&Act::Send(Command::Radio(RadioCommand::Swap(
        TunerId::Com(0),
    ))));
    assert_eq!(crew.flier.suite.radios.com[0].active_khz, 123_450);
}

#[test]
fn what_no_radio_can_tune_is_refused_and_can_be_mended() {
    let mut crew = Crew::aboard();
    let before = crew.flier.suite.radios.com[0].standby_khz;
    crew.tap(&Act::Enter(Entry::Frequency(TunerId::Com(0))));
    crew.enter("99");
    assert!(crew.unit.state.refused.is_some());
    assert!(matches!(crew.top(), Some(Popup::Pad(_))));
    crew.tap(&Act::Key(KeyCap::Backspace));
    crew.tap(&Act::Close);
    assert_eq!(crew.flier.suite.radios.com[0].standby_khz, before);
}

#[test]
fn a_code_is_squawked() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Code));
    crew.enter("4271");
    assert_eq!(crew.flier.suite.radios.transponder.code, 0o4271);
    crew.tap(&Act::Send(Command::Radio(RadioCommand::Ident)));
    assert_eq!(crew.top(), None);
}

#[test]
fn the_boxes_round_the_instruments_are_typed_into() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Heading));
    crew.enter("125");
    crew.tap(&Act::Enter(Entry::Altitude));
    crew.enter("4500");
    crew.tap(&Act::Enter(Entry::Baro));
    crew.enter("3012");
    let selections = &crew.flier.suite.selections;
    assert!((selections.heading_deg - 125.0).abs() < 0.01);
    assert!((selections.altitude_ft - 4_500.0).abs() < 0.01);
    assert!((selections.baro_inhg - 30.12).abs() < 1e-6);
}

#[test]
fn a_waypoint_is_added_to_the_plan_by_its_identifier() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Plan);
    crew.look();
    let end = crew.flier.suite.fms.plan.points.len();
    crew.tap(&Act::Enter(Entry::Point(PointFor::Insert(end))));
    crew.enter("KIVY");
    let last = crew.flier.suite.fms.plan.points.last().unwrap();
    assert_eq!(last.point.ident, "KIVY");
}

#[test]
fn an_unknown_identifier_is_refused() {
    let mut crew = Crew::aboard();
    let end = crew.flier.suite.fms.plan.points.len();
    crew.open(Popup::Pad(crate::unit::act::Pad::new(
        Entry::Point(PointFor::Insert(end)),
        &crew.flier.suite,
        crate::unit::planning::Worked::Active,
    )));
    crew.enter("QQQ");
    assert!(crew.unit.state.refused.is_some());
    assert_eq!(crew.flier.suite.fms.plan.points.len(), end);
}

#[test]
fn a_descent_is_planned_with_numbers() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Vnav);
    crew.tap(&Act::Enter(Entry::Number(NumberFor::VnavAltitude)));
    crew.enter("1500");
    let profile = crew.flier.suite.vnav.profile.clone().unwrap();
    assert!((profile.altitude_ft - 1_500.0).abs() < 0.01);
    assert_eq!(crew.top(), Some(&Popup::Vnav));
}
