//! The windows over the pages.

use sim_glass::Knob;

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{
    Act, CardWindow, Entry, Page, PlanWindow, PointFor, Popup, RadioWindow, SavePart, Setup, Tool,
};
use crate::unit::level::Level;
use sim3x_avionics::command::{CheckCommand, Command, TunerId};
use sim3x_avionics::navdata::ProcedureKind;
use sim3x_avionics::suite::afcs::{AfcsKey, Lateral, Vertical};
use sim3x_avionics::suite::fms::{LegKind, PlanCommand};

fn all_windows() -> Vec<Popup> {
    let mut windows = vec![
        Popup::PfdOptions,
        Popup::MainMenu,
        Popup::PageMenu,
        Popup::SelectPage,
        Popup::ModeController,
        Popup::Timer,
        Popup::Audio,
        Popup::Radio(RadioWindow::Find(TunerId::Com(0))),
        Popup::Radio(RadioWindow::Find(TunerId::Nav(0))),
        Popup::Messages,
        Popup::BarField(0),
        Popup::InfoField(0),
        Popup::SetupMenu,
        Popup::Direct,
        Popup::Vnav,
        Popup::Plan(PlanWindow::Point(0)),
        Popup::Plan(PlanWindow::Point(9)),
        Popup::Plan(PlanWindow::Approach),
        Popup::Plan(PlanWindow::Options(0)),
        Popup::Plan(PlanWindow::Stored(0)),
        Popup::WindowMenu,
        Popup::Procedures {
            airport: "KTST".to_owned(),
            kind: ProcedureKind::Approach,
        },
        Popup::Procedure {
            airport: "KTST".to_owned(),
            key: "I09".to_owned(),
        },
        Popup::Checklist(0),
        Popup::LeanAssist,
        Popup::Find(PointFor::Look),
        crate::unit::popup::choose_radio("KTST  TWR", 118_300),
    ];
    let com = TunerId::Com(0);
    windows.extend(
        [
            RadioWindow::MoreRadios,
            RadioWindow::MoreIntercom,
            RadioWindow::Volume(Level::Com(0)),
            RadioWindow::Volume(Level::Intercom(2)),
            RadioWindow::Airport(com, "KTST".to_owned()),
            RadioWindow::Own(com),
        ]
        .map(Popup::Radio),
    );
    windows.extend(
        [
            Setup::DataBar,
            Setup::Display,
            Setup::Sound,
            Setup::Units,
            Setup::Time,
            Setup::Map,
            Setup::Position,
            Setup::Alarms,
            Setup::Airspace,
            Setup::Pfd,
            Setup::Transponder,
            Setup::Autopilot,
            Setup::Director,
            Setup::Navigation,
            Setup::Keyboard,
        ]
        .map(Popup::Setup),
    );
    windows.extend(all_tools().map(Popup::Tool));
    let card = [CardWindow::Plans, CardWindow::Points, CardWindow::Written];
    windows.extend(card.map(Popup::Card));
    windows
}

fn all_tools() -> [Tool; 11] {
    [
        Tool::StoredPlans,
        Tool::UserPoints,
        Tool::TrackLog,
        Tool::FlightLog,
        Tool::WeightBalance,
        Tool::Databases,
        Tool::More,
        Tool::CrewAlerts,
        Tool::FlowCalibration,
        Tool::SaveTrack(SavePart::Entire),
        Tool::SavedTrack(0),
    ]
}

#[test]
fn every_window_is_drawn_and_keeps_its_buttons_within_reach() {
    for split in [true, false] {
        let mut crew = Crew::aboard();
        crew.unit.state.split = split;
        for popup in all_windows() {
            crew.open(popup.clone());
            let focusable: Vec<Act> = crew.unit.focusable().map(|h| h.action.clone()).collect();
            for act in focusable {
                assert!(crew.offers(|other| *other == act), "{popup:?}: {act:?}");
            }
            // Nothing of the page beneath is reached beside the window.
            assert!(!crew.offers(|act| matches!(act, Act::Open(Popup::SelectPage))));
            crew.key(Key::Back);
            assert_eq!(crew.top(), None, "{popup:?}");
        }
    }
}

#[test]
fn the_autopilot_is_engaged_and_its_modes_chosen_from_the_bar() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Open(Popup::ModeController));
    crew.tap(&Act::Send(Command::Afcs(AfcsKey::Autopilot)));
    assert!(crew.flier.suite.afcs.engaged);
    crew.tap(&Act::Send(Command::Afcs(AfcsKey::Nav)));
    crew.tap(&Act::Send(Command::Afcs(AfcsKey::Altitude)));
    let afcs = &crew.flier.suite.afcs;
    assert_eq!(
        (afcs.lateral, afcs.vertical),
        (Lateral::Gps, Vertical::Altitude)
    );
    crew.pass(120.0);
    let across = crew.flier.suite.fms.guidance.unwrap().across_nm;
    assert!(across.abs() < 0.2, "{across}");
}

#[test]
fn an_approach_is_loaded_and_activated() {
    let mut crew = Crew::aboard();
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap_on(|act| matches!(act, Act::Instead(Popup::Procedures { .. })));
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Procedure { .. })));
    crew.tap_on(|act| match act {
        Act::All(acts) => acts.iter().any(|act| {
            matches!(
                act,
                Act::Send(Command::Plan(PlanCommand::Load { activate: true, .. }))
            )
        }),
        _ => false,
    });
    assert!(crew.flier.suite.fms.approach().is_some());
    assert_eq!(crew.top(), None);
}

#[test]
fn a_leg_is_activated_after_a_question() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Plan);
    crew.look();
    crew.tap(&Act::Open(Popup::Plan(PlanWindow::Point(1))));
    let leg = Act::Send(Command::Plan(PlanCommand::ActivateLeg(1)));
    crew.tap_on(|act| matches!(act, Act::Instead(Popup::Confirm { act, .. }) if **act == leg));
    crew.tap_on(|act| match act {
        Act::All(acts) => acts.contains(&leg),
        _ => false,
    });
    assert_eq!(crew.flier.suite.fms.active_index(), Some(1));
}

#[test]
fn direct_to_the_destination_and_back_to_the_plan() {
    let mut crew = Crew::aboard();
    crew.key(Key::DirectTo);
    crew.tap(&Act::Enter(Entry::Point(PointFor::Direct)));
    crew.enter("KTST");
    let direct = |act: &Act| match act {
        Act::All(acts) => acts
            .iter()
            .any(|act| matches!(act, Act::Send(Command::Plan(PlanCommand::DirectTo(..))))),
        Act::Send(Command::Plan(PlanCommand::DirectTo(..))) => true,
        _ => false,
    };
    crew.tap_on(direct);
    let leg = crew.flier.suite.fms.leg.clone().unwrap();
    assert_eq!(leg.to.point.ident, "KTST");
    assert!(!matches!(leg.kind, LegKind::Plan(_)));
}

#[test]
fn a_checklist_is_ticked() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Checklists);
    crew.look();
    crew.tap(&Act::Open(Popup::Checklist(0)));
    crew.tap(&Act::Send(Command::Check(CheckCommand::Item(0, 0, true))));
    assert!(crew.flier.suite.checked[0][0]);
}

#[test]
fn a_disconnected_autopilot_is_acknowledged_on_the_glass_and_by_back() {
    let mut crew = Crew::aboard();
    let acknowledge = Act::Send(Command::Afcs(AfcsKey::Acknowledge));
    assert!(!crew.offers(|act| *act == acknowledge));
    for by_key in [false, true] {
        crew.flier.send(Command::Afcs(AfcsKey::Autopilot));
        crew.pass(1.0);
        crew.flier.servos.available = false;
        crew.pass(8.0);
        assert!(crew.flier.suite.afcs.disconnect.is_some());
        if by_key {
            crew.key(Key::Back);
        } else {
            crew.tap(&acknowledge);
        }
        assert_eq!(crew.flier.suite.afcs.disconnect, None);
        assert!(crew.unit.state.split, "the key does nothing else");
        crew.flier.servos.available = true;
        crew.pass(1.0);
    }
}

#[test]
fn the_inner_knob_banks_while_the_window_is_open_in_roll() {
    let mut crew = Crew::aboard();
    crew.flier.send(Command::Afcs(AfcsKey::Autopilot));
    crew.pass(1.0);
    let heading = crew.flier.suite.selections.heading_deg;
    crew.open(Popup::ModeController);
    crew.turn(Knob::Left, true, 3);
    assert!(crew.flier.suite.afcs.reference.roll_deg > 2.0);
    assert_eq!(crew.flier.suite.selections.heading_deg, heading);
    crew.key(Key::Back);
    crew.turn(Knob::Left, true, 3);
    assert_ne!(crew.flier.suite.selections.heading_deg, heading);
}

#[test]
fn buttons_of_the_autopilot_that_would_do_nothing_are_dim() {
    let mut crew = Crew::aboard();
    crew.open(Popup::ModeController);
    let key = |key| Act::Send(Command::Afcs(key));
    let offers = |crew: &Crew, wanted: AfcsKey| crew.offers(|act| *act == key(wanted));
    assert!(offers(&crew, AfcsKey::Autopilot));
    assert!(!offers(&crew, AfcsKey::Wheel(1)), "nothing to adjust");
    assert!(
        !offers(&crew, AfcsKey::VerticalNav),
        "no descent is planned"
    );
    crew.tap(&key(AfcsKey::Director));
    assert!(offers(&crew, AfcsKey::Wheel(1)));
    crew.tap(&key(AfcsKey::Altitude));
    assert_eq!([crew.lettered("Higher"), crew.lettered("Lower")], [1, 1]);
    crew.tap(&key(AfcsKey::Airspeed));
    assert_eq!([crew.lettered("Slower"), crew.lettered("Faster")], [1, 1]);
}
