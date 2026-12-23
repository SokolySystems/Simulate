//! The windows over the pages.

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, Page, PointFor, Popup, Setup, Tool};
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
        Popup::FindFrequency(TunerId::Com(0)),
        Popup::FindFrequency(TunerId::Nav(0)),
        Popup::Messages,
        Popup::BarField(0),
        Popup::InfoField(0),
        Popup::SetupMenu,
        Popup::Direct,
        Popup::Vnav,
        Popup::PlanPoint(0),
        Popup::PlanPoint(9),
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
    ];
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
    windows.extend(
        [
            Tool::StoredPlans,
            Tool::UserPoints,
            Tool::TrackLog,
            Tool::FlightLog,
            Tool::WeightBalance,
            Tool::Databases,
        ]
        .map(Popup::Tool),
    );
    windows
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
    crew.tap(&Act::Open(Popup::PlanPoint(1)));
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
