use super::{LegKind, PlanCommand, PointOrigin};
use crate::command::Command;
use crate::demo::{Flier, point};
use crate::navdata::{FixRole, PointKind, ProcedureKind};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

fn insert(flier: &mut Flier, ident: &str, course: f64, nm: f64) {
    let point = point(ident, PointKind::Fix, course, nm);
    flier.send(Command::Plan(PlanCommand::Insert(
        usize::MAX,
        Box::new(point),
    )));
}

fn idents(flier: &Flier) -> Vec<String> {
    let points = flier.suite.fms.plan.points.iter();
    points.map(|p| p.point.ident.clone()).collect()
}

/// A plan along the parallel of the airport, flown toward the east.
fn eastbound() -> Flier {
    let mut flier = Flier::at(270.0, 34.0, 90.0);
    for (ident, nm) in [("ALPHA", 35.0), ("BRAVO", 30.0), ("CHARL", 20.0)] {
        insert(&mut flier, ident, 270.0, nm);
    }
    flier.fly(0.1);
    flier
}

#[test]
fn a_leg_gives_way_to_the_next() {
    let mut flier = eastbound();
    assert_eq!(flier.suite.fms.active_index(), Some(1));
    assert!(flier.fly_until(200.0, |f| f.suite.fms.active_index() == Some(2)));
    let guidance = flier.suite.fms.guidance;
    let distance = guidance.map(|g| g.distance_nm).unwrap();
    assert!((distance - 10.0).abs() < 0.5, "{distance}");
}

#[test]
fn the_active_leg_survives_an_edit() {
    let mut flier = eastbound();
    flier.send(Command::Plan(PlanCommand::Insert(
        0,
        Box::new(point("FIRST", PointKind::Fix, 270.0, 50.0)),
    )));
    assert_eq!(idents(&flier), ["FIRST", "ALPHA", "BRAVO", "CHARL"]);
    assert_eq!(flier.suite.fms.active_index(), Some(2));
    flier.send(Command::Plan(PlanCommand::Remove(1)));
    assert_eq!(flier.suite.fms.active_index(), Some(1));
}

#[test]
fn direct_to_a_plan_point_rejoins_the_plan_there() {
    let mut flier = eastbound();
    let charl = flier.suite.fms.plan.points[2].point.clone();
    flier.send(Command::Plan(PlanCommand::DirectTo(Box::new(charl), None)));
    let leg = flier.suite.fms.leg.clone().unwrap();
    assert_eq!(leg.kind, LegKind::DirectToPlan(2));
    flier.send(Command::Plan(PlanCommand::CancelDirect));
    let leg = flier.suite.fms.leg.clone().unwrap();
    assert_eq!(leg.kind, LegKind::Plan(2));
}

#[test]
fn direct_to_on_a_course_starts_on_that_course() {
    let mut flier = eastbound();
    let target = point("KTST", PointKind::Airport, 0.0, 0.0);
    let direct = PlanCommand::DirectTo(Box::new(target), Some(131.0));
    flier.send(Command::Plan(direct));
    flier.fly(0.1);
    let guidance = flier.suite.fms.guidance.unwrap();
    // 131 magnetic with eleven degrees of west variation is 120 true.
    assert!((guidance.course_deg - 120.0).abs() < 0.5, "{guidance:?}");
    assert!(guidance.across_nm.abs() > 5.0);
}

#[test]
fn an_airway_brings_its_points() {
    let mut flier = eastbound();
    let airway = |exit: &str| {
        Command::Plan(PlanCommand::InsertAirway {
            index: 2,
            route: "V1".to_owned(),
            exit: exit.to_owned(),
        })
    };
    flier.send(airway("NOWHERE"));
    assert_eq!(
        flier.suite.alerts.messages[0].text,
        "Airway does not join those waypoints"
    );
    flier.send(airway("TSV"));
    assert_eq!(idents(&flier), ["ALPHA", "BRAVO", "CHARL", "BRAVO", "TSV"]);
    let origin = &flier.suite.fms.plan.points[4].origin;
    assert_eq!(*origin, PointOrigin::Airway("V1".to_owned()));
}

#[test]
fn an_approach_is_loaded_replaced_and_removed() {
    let mut flier = eastbound();
    let load = |key: &str, transition: Option<&str>| {
        Command::Plan(PlanCommand::Load {
            airport: "KTST".to_owned(),
            key: key.to_owned(),
            transition: transition.map(str::to_owned),
            activate: false,
        })
    };
    flier.send(load("I09", Some("ALPHA")));
    assert_eq!(flier.suite.fms.plan.points.len(), 8);
    assert!(flier.suite.fms.final_path.is_some());
    flier.send(load("R09", None));
    assert_eq!(flier.suite.fms.plan.points.len(), 7);
    let title = flier.suite.fms.approach().map(|loaded| loaded.key.clone());
    assert_eq!(title.as_deref(), Some("R09"));
    flier.send(Command::Plan(PlanCommand::VectorsToFinal));
    let to = flier.suite.fms.leg.clone().unwrap().to;
    assert_eq!(to.role, FixRole::Final);
    let remove = PlanCommand::RemoveProcedure(ProcedureKind::Approach);
    flier.send(Command::Plan(remove));
    assert_eq!(idents(&flier), ["ALPHA", "BRAVO", "CHARL"]);
}

#[test]
fn a_held_course_stops_the_sequence() {
    let mut flier = eastbound();
    flier.send(Command::Plan(PlanCommand::Obs(Some(101.0))));
    flier.fly(300.0);
    assert_eq!(flier.suite.fms.active_index(), Some(1));
    assert_eq!(flier.suite.fms.phase_label(), "OBS");
    assert!(!flier.suite.fms.guidance.unwrap().to);
    flier.send(Command::Plan(PlanCommand::Obs(None)));
    flier.fly(1.0);
    assert_eq!(flier.suite.fms.active_index(), Some(2));
}

#[test]
fn plans_are_stored_and_recalled() {
    let mut flier = eastbound();
    flier.send(Command::Plan(PlanCommand::Store(Some("HOME".to_owned()))));
    flier.send(Command::Plan(PlanCommand::Clear));
    assert!(flier.suite.fms.leg.is_none());
    flier.send(Command::Plan(PlanCommand::Recall(0)));
    assert_eq!(idents(&flier), ["ALPHA", "BRAVO", "CHARL"]);
    assert_eq!(flier.suite.fms.stored[0].title(), "HOME");
    flier.send(Command::Plan(PlanCommand::Invert));
    assert_eq!(idents(&flier), ["CHARL", "BRAVO", "ALPHA"]);
}

#[test]
fn distances_add_up_along_the_plan() {
    let flier = eastbound();
    let along = flier.suite.fms.cumulative(100.0);
    let last = along.last().unwrap();
    assert!((last.0 - 14.0).abs() < 0.2, "{last:?}");
    assert!((last.1.unwrap() - last.0 * 36.0).abs() < 1.0);
}
