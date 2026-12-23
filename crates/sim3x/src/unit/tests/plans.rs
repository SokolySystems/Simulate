//! Flight plans, procedures and going direct.

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, KeyCap, Page, PointFor, Popup, Tabs, TextFor};
use crate::unit::style::compass;
use sim3x_avionics::command::Command;
use sim3x_avionics::navdata::ProcedureKind;
use sim3x_avionics::suite::fms::{PlanCommand, PlanSource};
use sim3x_avionics::suite::settings::{DataField, PlanField};

/// Whether `act`, or one of the several it stands for, asks the plan for `wanted`.
fn asks(act: &Act, wanted: impl Fn(&PlanCommand) -> bool + Copy) -> bool {
    match act {
        Act::Send(Command::Plan(command)) | Act::SendClose(Command::Plan(command)) => {
            wanted(command)
        }
        Act::All(acts) => acts.iter().any(|act| asks(act, wanted)),
        _ => false,
    }
}

/// Opens the window of an approach to the field.
fn approach(crew: &mut Crew) {
    crew.open(Popup::Procedures {
        airport: "KTST".to_owned(),
        kind: ProcedureKind::Approach,
    });
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Procedure { key, .. }) if key == "R09"));
}

#[test]
fn every_course_of_the_plan_reads_as_the_needle_does() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Plan);
    crew.pass(0.5);
    // What the column of courses letters, beyond what the page letters without it.
    let courses = |crew: &mut Crew, wanted: &str| {
        let mut count = |columns| {
            crew.unit.state.tabs.insert(Tabs::Plan, columns);
            crew.look();
            crew.lettered(wanted)
        };
        count(0) - count(1 + 8)
    };
    let suite = &crew.flier.suite;
    let needle = compass(suite.nav.cdi.course_deg);
    let guidance = suite.fms.guidance.unwrap();
    assert_ne!(needle, compass(guidance.course_deg));
    // The next leg, from the bridge to the field, is as magnetic as the first.
    let points = &suite.fms.plan.points;
    let next = points[0].point.at.course_deg(points[1].point.at);
    let next = compass(next - suite.flight.variation_deg);
    assert_eq!(courses(&mut crew, &needle), 1);
    assert_eq!(courses(&mut crew, &next), 1);
    let suite = &crew.flier.suite;
    let track = crate::unit::fields::value(suite, DataField::Plan(PlanField::DesiredTrack));
    assert_eq!((track.text, track.unit), (format!("{needle}°"), "M"));
}

#[test]
fn vectors_chosen_in_the_approach_window_are_flown() {
    let mut crew = Crew::aboard();
    approach(&mut crew);
    crew.tap_on(|act| {
        asks(act, |c| {
            matches!(c, PlanCommand::Load { activate: true, .. })
        })
    });
    let fms = &crew.flier.suite.fms;
    assert!(fms.on_vectors());
    assert_eq!(fms.leg.as_ref().unwrap().to.point.ident, "FINAL");
}

#[test]
fn an_approach_stands_in_the_place_of_its_airport_and_gives_it_back() {
    let mut crew = Crew::aboard();
    approach(&mut crew);
    crew.tap_on(|act| {
        asks(act, |c| {
            matches!(
                c,
                PlanCommand::Load {
                    activate: false,
                    ..
                }
            )
        })
    });
    let idents = |crew: &Crew| {
        let points = &crew.flier.suite.fms.plan.points;
        let idents: Vec<_> = points.iter().map(|p| p.point.ident.clone()).collect();
        idents.join(" ")
    };
    assert_eq!(idents(&crew), "VPBRG INTER FINAL RW09 MISSD");
    // The procedures offered next are still those of the field.
    crew.unit.state.show(Page::Plan);
    crew.key(Key::Menu);
    crew.tap_on(
        |act| matches!(act, Act::Instead(Popup::Procedures { airport, .. }) if airport == "KTST"),
    );
    crew.tap_on(|act| {
        asks(act, |c| {
            matches!(c, PlanCommand::Edit(edit) if matches!(
                edit,
                sim3x_avionics::suite::fms::PlanEdit::RemoveProcedure(_)
            ))
        })
    });
    assert_eq!(idents(&crew), "VPBRG KTST");
}

#[test]
fn the_displays_own_receiver_says_so_on_the_compass_and_loads_no_approach() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Plan);
    crew.look();
    let told = |crew: &Crew| ["INT", "VFR"].map(|word| crew.lettered(word));
    let [int, vfr] = told(&crew);
    let internal = PlanCommand::Source(PlanSource::Internal);
    crew.tap(&Act::Send(Command::Plan(internal)));
    assert_eq!(told(&crew), [int + 1, vfr + 1]);
    approach(&mut crew);
    let loads = |act: &Act| asks(act, |c| matches!(c, PlanCommand::Load { .. }));
    assert!(!crew.offers(loads));
    crew.unit.state.show(Page::Plan);
    crew.look();
    let external = PlanCommand::Source(PlanSource::Navigator);
    crew.tap(&Act::Send(Command::Plan(external)));
    assert_eq!(told(&crew), [int, vfr]);
}

#[test]
fn stop_navigation_takes_the_plan_away() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Plan);
    crew.key(Key::Menu);
    crew.tap(&Act::SendClose(Command::Plan(PlanCommand::Clear)));
    let fms = &crew.flier.suite.fms;
    assert!(fms.plan.points.is_empty() && fms.leg.is_none());
}

#[test]
fn a_waypoint_found_by_name_is_entered_where_it_was_looked_for() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Plan);
    crew.look();
    let end = PointFor::Insert(2);
    crew.tap(&Act::Enter(Entry::Point(end)));
    crew.tap(&Act::Open(Popup::Find(end)));
    crew.tap(&Act::Tab(Tabs::Find, 4));
    crew.tap(&Act::Enter(Entry::Text(TextFor::SearchName(end))));
    crew.enter("DUNMORE");
    crew.tap_on(|act| matches!(act, Act::Take(PointFor::Insert(2), _)));
    let last = crew.flier.suite.fms.plan.points.last().unwrap();
    assert_eq!(last.point.ident, "KDUN");
    assert_eq!((crew.top(), crew.unit.state.page), (None, Page::Plan));
}

#[test]
fn a_course_is_held_through_the_waypoint_from_the_menu_of_the_plan() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Plan);
    let hold = Act::All(vec![Act::Close, Act::Enter(Entry::Obs)]);
    crew.key(Key::Menu);
    assert_eq!(crew.lettered("Set OBS and Hold"), 1);
    crew.tap(&hold);
    // The course to the waypoint is offered, and entered by the pilot.
    crew.tap_on(|act| matches!(act, Act::Fill(_)));
    assert_eq!(crew.flier.suite.fms.obs_deg, None);
    crew.tap(&Act::Key(KeyCap::Enter));
    let suite = &crew.flier.suite;
    let bearing = suite.fms.guidance.unwrap().bearing_deg - suite.flight.variation_deg;
    let held = suite.fms.obs_deg.unwrap();
    assert!((held - bearing.rem_euclid(360.0)).abs() < 1.0);
    crew.key(Key::Menu);
    assert_eq!(crew.lettered("OBS Course"), 1);
    crew.tap(&hold);
    crew.enter("095");
    assert_eq!(crew.flier.suite.fms.obs_deg, Some(95.0));
    assert_eq!(crew.top(), None);
    crew.key(Key::Menu);
    crew.tap(&hold);
    crew.tap(&Act::SendClose(Command::Plan(PlanCommand::Obs(None))));
    assert_eq!(crew.flier.suite.fms.obs_deg, None);
    // Without a waypoint to fly to there is no course to hold.
    crew.flier.send(Command::Plan(PlanCommand::Clear));
    crew.pass(0.5);
    crew.key(Key::Menu);
    assert_eq!(crew.lettered("Set OBS and Hold"), 0);
}
