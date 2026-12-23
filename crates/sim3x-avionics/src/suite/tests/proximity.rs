//! Proximity waypoints.

use super::*;
use crate::refusal::{LogRefusal, Refusal};
use crate::suite::fms::UserCommand;
use crate::suite::proximity::{PROXIMITY_KEPT, ProximityCommand};
use alloc::boxed::Box;

fn around(ident: &str, course_deg: f64, nm: f64) -> Command {
    let place = point(ident, PointKind::Fix, course_deg, nm);
    Command::Proximity(ProximityCommand::Add(Box::new(place)))
}

fn radius(index: usize, nm: f64) -> Command {
    Command::Proximity(ProximityCommand::Radius(index, nm))
}

fn alarms(flier: &mut Flier, on: bool) {
    let mut alarms = flier.suite.settings.alarms;
    alarms.proximity = on;
    flier.send(Command::Set(crate::command::Setting::Alarms(alarms)));
}

#[test]
fn entering_a_circle_alarms_and_leaving_it_does_not() {
    let mut flier = Flier::at(270.0, 5.0, 90.0);
    alarms(&mut flier, true);
    flier.ask(around("TOWER", 270.0, 2.0)).unwrap();
    flier.ask(radius(0, 1.0)).unwrap();
    flier.fly(1.0);
    assert!(!told(&flier.suite, "Proximity Alarm"));
    let chimes = heard(&flier.suite, Sound::Chime);
    let inside = |f: &Flier| told(&f.suite, "Proximity Alarm TOWER");
    assert!(flier.fly_until(120.0, inside));
    let entered = flier.at.distance_nm(FIELD.moved(270.0, 2.0));
    assert!((0.98..=1.0).contains(&entered), "{entered}");
    assert_eq!(heard(&flier.suite, Sound::Chime), chimes + 1);
    assert!(flier.fly_until(120.0, |f| !inside(f)));
    let left = flier.at.distance_nm(FIELD.moved(270.0, 2.0));
    assert!((1.0..=1.02).contains(&left), "{left}");
    flier.fly(5.0);
    assert_eq!(heard(&flier.suite, Sound::Chime), chimes + 1);
}

#[test]
fn a_circle_without_its_alarm_is_silent() {
    let mut flier = Flier::at(270.0, 2.0, 90.0);
    alarms(&mut flier, false);
    flier.ask(around("TOWER", 270.0, 2.0)).unwrap();
    flier.fly(1.0);
    assert!(!told(&flier.suite, "Proximity Alarm"));
    assert_eq!(flier.suite.proximity.points.len(), 1);
}

#[test]
fn circles_that_overlap_are_told_while_they_do() {
    let mut flier = Flier::at(270.0, 30.0, 90.0);
    flier.ask(around("ONE", 0.0, 0.0)).unwrap();
    flier.ask(around("TWO", 0.0, 5.0)).unwrap();
    flier.fly(0.1);
    assert!(!told(&flier.suite, "Proximity Waypoints Overlap"));
    flier.ask(radius(1, 4.5)).unwrap();
    flier.fly(0.1);
    assert!(told(&flier.suite, "Proximity Waypoints Overlap"));
    flier.ask(radius(1, 3.5)).unwrap();
    flier.fly(0.1);
    assert!(!told(&flier.suite, "Proximity Waypoints Overlap"));
}

#[test]
fn a_full_memory_is_told() {
    let mut flier = Flier::at(270.0, 30.0, 90.0);
    for _ in 0..PROXIMITY_KEPT {
        flier.ask(around("SPOT", 0.0, 50.0)).unwrap();
    }
    let refused = flier.ask(around("SPOT", 0.0, 50.0));
    let full = Refusal::Log(LogRefusal::ProximityMemoryFull);
    assert_eq!(refused, Err(full));
    assert!(told(&flier.suite, "Proximity Alarm Memory Full"));
    assert_eq!(flier.ask(radius(0, 0.0)), Err(Refusal::ValueOutOfRange));
    assert_eq!(flier.ask(radius(40, 1.0)), Err(Refusal::NoSuchItem));
    let remove = Command::Proximity(ProximityCommand::Remove(0));
    flier.ask(remove).unwrap();
    assert_eq!(flier.suite.proximity.points.len(), PROXIMITY_KEPT - 1);
}

#[test]
fn a_waypoint_taken_out_of_memory_loses_its_circle() {
    let mut flier = Flier::at(270.0, 30.0, 90.0);
    let place = Box::new(point("USR001", PointKind::User, 10.0, 10.0));
    flier
        .ask(Command::Plan(PlanCommand::User(UserCommand::Store(
            place.clone(),
        ))))
        .unwrap();
    flier
        .ask(Command::Proximity(ProximityCommand::Add(place)))
        .unwrap();
    flier.fly(0.1);
    assert_eq!(flier.suite.proximity.points.len(), 1);
    let delete = UserCommand::Delete("USR001".to_owned());
    flier.ask(Command::Plan(PlanCommand::User(delete))).unwrap();
    flier.fly(0.1);
    assert!(flier.suite.proximity.points.is_empty());
}

#[test]
fn a_circle_goes_with_the_waypoint_that_is_moved() {
    let mut flier = Flier::at(270.0, 30.0, 90.0);
    alarms(&mut flier, true);
    let place = |nm| Box::new(point("USR001", PointKind::User, 270.0, nm));
    let user = |command| Command::Plan(PlanCommand::User(command));
    flier.ask(user(UserCommand::Store(place(80.0)))).unwrap();
    let add = ProximityCommand::Add(place(80.0));
    flier.ask(Command::Proximity(add)).unwrap();
    flier.ask(radius(0, 5.0)).unwrap();
    flier.fly(1.0);
    assert!(!told(&flier.suite, "Proximity Alarm"));
    let moved = UserCommand::Change("USR001".to_owned(), place(28.0));
    flier.ask(user(moved)).unwrap();
    flier.fly(1.0);
    let kept = &flier.suite.proximity.points[0];
    assert_eq!((kept.point.at, kept.radius_nm), (place(28.0).at, 5.0));
    assert!(told(&flier.suite, "Proximity Alarm USR001"));
}
