//! Plans and waypoints in memory.

use super::{eastbound, idents};
use crate::command::Command;
use crate::demo::{Flier, point};
use crate::navdata::PointKind;
use crate::refusal::{PlanRefusal, Refusal};
use crate::suite::fms::{PlanCommand, PlanEdit, StoredCommand, UserCommand};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;

fn stored(command: StoredCommand) -> Command {
    Command::Plan(PlanCommand::Stored(command))
}

fn user(command: UserCommand) -> Command {
    Command::Plan(PlanCommand::User(command))
}

#[test]
fn plans_are_stored_and_recalled() {
    let mut flier = eastbound();
    flier.send(Command::Plan(PlanCommand::Stored(StoredCommand::Save(
        Some("HOME".to_owned()),
    ))));
    flier.send(Command::Plan(PlanCommand::Clear));
    assert!(flier.suite.fms.leg.is_none());
    flier.send(Command::Plan(PlanCommand::Stored(StoredCommand::Activate(
        0,
    ))));
    assert_eq!(idents(&flier), ["ALPHA", "BRAVO", "CHARL"]);
    assert_eq!(flier.suite.fms.stored[0].title(), "HOME");
    flier.send(Command::Plan(PlanCommand::Edit(PlanEdit::Invert)));
    assert_eq!(idents(&flier), ["CHARL", "BRAVO", "ALPHA"]);
}

#[test]
fn a_stored_plan_is_made_and_changed_without_the_active_one() {
    let mut flier = eastbound();
    let active = flier.suite.fms.plan.clone();
    flier.send(stored(StoredCommand::New));
    for (index, ident) in ["KTST", "TSV", "KFAR"].into_iter().enumerate() {
        let entered = Box::new(point(ident, PointKind::Airport, 90.0, 10.0 * index as f64));
        let insert = PlanEdit::Insert(usize::MAX, entered);
        flier.send(stored(StoredCommand::Edit(0, insert)));
    }
    flier.send(stored(StoredCommand::Copy(0)));
    flier.send(stored(StoredCommand::Edit(1, PlanEdit::Invert)));
    flier.send(stored(StoredCommand::Edit(1, PlanEdit::Remove(1))));
    flier.send(stored(StoredCommand::Edit(1, PlanEdit::Speed(Some(120.0)))));
    let titles = flier.suite.fms.stored.iter().map(|plan| plan.title());
    assert!(titles.eq(["KTST-KFAR", "KFAR-KTST"]));
    assert_eq!(flier.suite.fms.stored[0].points.len(), 3);
    assert_eq!(flier.suite.fms.stored[1].speed_kt, Some(120.0));
    assert_eq!(flier.suite.fms.plan, active);
    flier.send(stored(StoredCommand::DeleteAll));
    assert!(flier.suite.fms.stored.is_empty());
}

#[test]
fn the_memory_and_a_plan_have_their_limits() {
    let mut flier = eastbound();
    for _ in 0..50 {
        assert_eq!(flier.ask(stored(StoredCommand::Save(None))), Ok(()));
    }
    let more = flier.ask(stored(StoredCommand::New));
    assert_eq!(more, Err(Refusal::MemoryFull));
    let mut plan = flier.suite.fms.plan.clone();
    let turns = plan.points.clone();
    plan.points = turns.iter().cycle().take(300).cloned().collect();
    let full = PlanCommand::Replace(Box::new(plan));
    assert_eq!(flier.ask(Command::Plan(full)), Ok(()));
    let insert = PlanEdit::Insert(0, Box::new(point("MORE", PointKind::Fix, 0.0, 5.0)));
    let more = flier.ask(Command::Plan(PlanCommand::Edit(insert)));
    assert_eq!(more, Err(Refusal::Plan(PlanRefusal::PlanFull)));
}

#[test]
fn three_thousand_waypoints_are_kept_each_with_a_name_of_its_own() {
    let mut flier = eastbound();
    let mut store = || {
        let name = flier.suite.fms.free_name();
        let place = Box::new(point(&name, PointKind::User, 0.0, 5.0));
        flier.ask(user(UserCommand::Store(place)))
    };
    assert!((0..3_000).all(|_| store() == Ok(())));
    assert_eq!(store(), Err(Refusal::MemoryFull));
    let kept = &flier.suite.fms.user_points;
    assert_eq!(kept.len(), 3_000);
    assert_eq!(kept.last().unwrap().ident, "USR3000");
}

#[test]
fn two_stored_plans_are_not_given_one_name() {
    let mut flier = eastbound();
    let named = |name: &str| Some(name.to_owned());
    flier.send(stored(StoredCommand::Save(named("HOME"))));
    let again = flier.ask(stored(StoredCommand::Save(named("HOME"))));
    assert_eq!(again, Err(PlanRefusal::PlanExists.into()));
    assert_eq!(again.unwrap_err().message(), Some("Route Already Exists"));
    flier.send(stored(StoredCommand::New));
    let name = |index, name| stored(StoredCommand::Edit(index, PlanEdit::Name(named(name))));
    assert!(flier.ask(name(1, "HOME")).is_err());
    assert_eq!(flier.suite.fms.stored[1].name, None);
    // A plan may be given the name it has.
    flier.send(name(0, "HOME"));
    flier.send(name(1, "WORK"));
    assert_eq!(flier.suite.fms.stored[1].name, named("WORK"));
}

#[test]
fn stopping_navigation_takes_the_plan_away() {
    let mut flier = eastbound();
    let far = Box::new(point("KFAR", PointKind::Airport, 0.0, 60.0));
    flier.send(Command::Plan(PlanCommand::DirectTo(far, None)));
    flier.send(Command::Plan(PlanCommand::Clear));
    let fms = &flier.suite.fms;
    assert!(fms.plan.points.is_empty() && fms.leg.is_none());
    flier.fly(1.0);
    assert_eq!(flier.suite.fms.guidance, None);
}

fn farm(flier: &mut Flier) {
    let farm = Box::new(point("FARM", PointKind::Fix, 270.0, 12.0));
    flier.send(user(UserCommand::Store(farm.clone())));
    let mut kept = farm;
    kept.kind = PointKind::User;
    let insert = PlanEdit::Insert(usize::MAX, kept);
    flier.send(Command::Plan(PlanCommand::Edit(insert)));
}

#[test]
fn a_changed_waypoint_is_changed_wherever_it_is_used() {
    let mut flier = eastbound();
    farm(&mut flier);
    let mut barn = flier.suite.fms.user_points[0].clone();
    assert_eq!(barn.kind, PointKind::User);
    barn.ident = "BARN".to_owned();
    barn.elevation_ft = Some(320.0);
    let change = UserCommand::Change("FARM".to_owned(), Box::new(barn.clone()));
    flier.send(user(change));
    let fms = &flier.suite.fms;
    assert_eq!(fms.user_points, [barn.clone()]);
    assert_eq!(idents(&flier), ["ALPHA", "BRAVO", "CHARL", "BARN"]);
    let fms = &flier.suite.fms;
    assert_eq!(fms.free_name(), "USR001");
    let other = Box::new(point("SHED", PointKind::User, 0.0, 3.0));
    flier.send(user(UserCommand::Store(other)));
    let taken = flier.ask(user(UserCommand::Change("SHED".to_owned(), Box::new(barn))));
    assert_eq!(taken, Err(Refusal::Plan(PlanRefusal::WaypointExists)));
    flier.send(user(UserCommand::Delete("BARN".to_owned())));
    assert_eq!(flier.suite.fms.user_points.len(), 1);
}
