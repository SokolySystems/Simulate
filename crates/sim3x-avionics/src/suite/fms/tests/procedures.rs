//! Approaches in the plan.

use super::{eastbound, idents, insert_airport};
use crate::command::Command;
use crate::demo::Flier;
use crate::navdata::{FixRole, ProcedureKind};
use crate::refusal::{PlanRefusal, Refusal};
use crate::suite::fms::{LegKind, PlanCommand, PlanEdit, PlanSource};
use alloc::borrow::ToOwned;

fn load(key: &str, transition: Option<&str>, activate: bool) -> Command {
    Command::Plan(PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: key.to_owned(),
        transition: transition.map(str::to_owned),
        activate,
    })
}

fn edit(edit: PlanEdit) -> Command {
    Command::Plan(PlanCommand::Edit(edit))
}

/// The eastbound plan with the airport at its end.
fn arriving() -> Flier {
    let mut flier = eastbound();
    insert_airport(&mut flier);
    assert_eq!(idents(&flier), ["ALPHA", "BRAVO", "CHARL", "KTST"]);
    flier
}

#[test]
fn an_approach_is_loaded_replaced_and_removed() {
    let mut flier = eastbound();
    flier.send(load("I09", Some("ALPHA"), false));
    assert_eq!(flier.suite.fms.plan.points.len(), 8);
    assert!(flier.suite.fms.final_path.is_some());
    flier.send(load("R09", None, false));
    assert_eq!(flier.suite.fms.plan.points.len(), 7);
    let title = flier.suite.fms.approach().map(|loaded| loaded.key.clone());
    assert_eq!(title.as_deref(), Some("R09"));
    flier.send(Command::Plan(PlanCommand::VectorsToFinal));
    let to = flier.suite.fms.leg.clone().unwrap().to;
    assert_eq!(to.role, FixRole::Final);
    let remove = PlanCommand::Edit(PlanEdit::RemoveProcedure(ProcedureKind::Approach));
    flier.send(Command::Plan(remove));
    assert_eq!(idents(&flier), ["ALPHA", "BRAVO", "CHARL"]);
}

#[test]
fn an_approach_takes_the_place_of_the_destination() {
    let mut flier = arriving();
    flier.send(load("R09", None, false));
    let flown = ["ALPHA", "BRAVO", "CHARL", "INTER", "FINAL", "RW09", "MISSD"];
    assert_eq!(idents(&flier), flown);
    let plan = &flier.suite.fms.plan;
    assert_eq!(plan.destination().unwrap().ident, "KTST");
    assert_eq!(plan.title(), "ALPHA-KTST");
    let landing = flier.suite.fms.landing().unwrap();
    assert_eq!(flier.suite.fms.ahead()[landing].point.ident, "RW09");
    // Another approach takes the first one's place, and the airport comes back once.
    flier.send(load("I09", None, false));
    assert_eq!(idents(&flier), flown);
    let remove = PlanEdit::RemoveProcedure(ProcedureKind::Approach);
    flier.send(edit(remove));
    assert_eq!(idents(&flier), ["ALPHA", "BRAVO", "CHARL", "KTST"]);
}

#[test]
fn loading_leaves_the_leg_and_activating_flies_to_the_first_fix() {
    let mut flier = arriving();
    flier.send(load("R09", Some("ALPHA"), false));
    assert_eq!(flier.suite.fms.active_index(), Some(1));
    assert!(!flier.suite.fms.approach_active());
    flier.send(load("R09", Some("ALPHA"), true));
    let leg = flier.suite.fms.leg.clone().unwrap();
    assert_eq!(leg.kind, LegKind::DirectToPlan(3));
    assert_eq!(leg.to.role, FixRole::Initial);
    assert!(flier.suite.fms.approach_active());
}

#[test]
fn an_approach_without_a_transition_is_flown_from_vectors() {
    let mut flier = arriving();
    flier.send(load("R09", None, true));
    let fms = &flier.suite.fms;
    assert!(fms.on_vectors());
    let leg = fms.leg.clone().unwrap();
    assert_eq!(leg.to.point.ident, "FINAL");
    // The final course reaches back beyond the fix, and the needle shows it.
    assert!((fms.guidance.unwrap().course_deg - 90.0).abs() < 0.5);
    flier.send(Command::Plan(PlanCommand::ActivateApproach));
    let fms = &flier.suite.fms;
    assert!(!fms.on_vectors() && fms.approach_active());
    assert_eq!(fms.leg.clone().unwrap().to.point.ident, "INTER");
}

#[test]
fn loading_an_approach_ends_a_direct_to() {
    let mut flier = Flier::at(270.0, 34.0, 90.0);
    let field = crate::demo::point("KTST", crate::navdata::PointKind::Airport, 0.0, 0.0);
    let direct = PlanCommand::DirectTo(alloc::boxed::Box::new(field), None);
    flier.send(Command::Plan(direct));
    flier.send(load("R09", None, false));
    let leg = flier.suite.fms.leg.clone().unwrap();
    assert_eq!(leg.kind, LegKind::DirectToPlan(0));
    assert_eq!(leg.to.point.ident, "INTER");
}

#[test]
fn an_approach_stays_whole() {
    let mut flier = arriving();
    flier.send(load("R09", None, false));
    let whole = idents(&flier);
    let part = Err(Refusal::Plan(PlanRefusal::PartOfApproach));
    assert_eq!(flier.ask(edit(PlanEdit::Remove(4))), part);
    assert_eq!(flier.ask(edit(PlanEdit::Remove(5))), part);
    assert_eq!(flier.ask(edit(PlanEdit::Move(0, 4))), part);
    let turned = flier.ask(edit(PlanEdit::Invert));
    assert_eq!(turned, Err(Refusal::Plan(PlanRefusal::HasApproach)));
    assert_eq!(idents(&flier), whole);
}

#[test]
fn the_internal_receiver_flies_no_approach() {
    let mut flier = Flier::at(270.0, 10.0, 90.0);
    insert_airport(&mut flier);
    flier.send(load("R09", None, true));
    flier.fly(1.0);
    assert!(flier.suite.fms.glidepath.is_some());
    let source = |source| Command::Plan(PlanCommand::Source(source));
    flier.send(source(PlanSource::Internal));
    flier.fly(1.0);
    let fms = &flier.suite.fms;
    assert_eq!((fms.glidepath, fms.approach_guidance()), (None, None));
    assert!(fms.guidance.is_some(), "the points can still be flown over");
    let refused = Err(Refusal::Plan(PlanRefusal::NavigatorOnly));
    assert_eq!(flier.ask(load("I09", None, false)), refused);
    let vectors = Command::Plan(PlanCommand::VectorsToFinal);
    assert_eq!(flier.ask(vectors.clone()), refused);
    flier.send(source(PlanSource::Navigator));
    assert_eq!(flier.ask(vectors), Ok(()));
}
