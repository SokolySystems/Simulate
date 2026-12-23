//! A command is done whole or refused whole.

use super::*;
use crate::command::{CheckCommand, VnavCommand};
use crate::demo::LOCALIZER_KHZ;
use crate::refusal::Refusal;
use crate::suite::afcs::{AfcsKey, Lateral};
use crate::suite::engine::EngineCommand;
use crate::suite::fms::{FlightPlan, PlanEdit, StoredCommand};
use crate::suite::load::LoadCommand;
use crate::suite::vnav::VnavProfile;
use alloc::boxed::Box;

const KEYS: [AfcsKey; 20] = [
    AfcsKey::Autopilot,
    AfcsKey::Director,
    AfcsKey::Level,
    AfcsKey::Heading,
    AfcsKey::Track,
    AfcsKey::Nav,
    AfcsKey::Approach,
    AfcsKey::Altitude,
    AfcsKey::VerticalSpeed,
    AfcsKey::Airspeed,
    AfcsKey::VerticalNav,
    AfcsKey::Wheel(1),
    AfcsKey::Wheel(-1),
    AfcsKey::Bank(1),
    AfcsKey::Bank(-1),
    AfcsKey::YawDamper,
    AfcsKey::TakeoffGoAround,
    AfcsKey::Disconnect,
    AfcsKey::Protection,
    AfcsKey::Nav,
];

fn profile(rate_fpm: f64) -> VnavProfile {
    VnavProfile {
        waypoint: "KTST".to_owned(),
        rate_fpm,
        altitude_ft: 1_000.0,
        above_waypoint: false,
        before_nm: 3.0,
    }
}

/// Commands that are refused somewhere: for want of a signal, a plan, a unit or a number.
fn commands() -> Vec<Command> {
    let nowhere = Box::new(point("LOST", PointKind::User, 0.0, 1.0));
    let mut broken = nowhere.clone();
    broken.at.lat_deg = f64::NAN;
    let plans = [
        PlanCommand::Edit(PlanEdit::Remove(40)),
        PlanCommand::Edit(PlanEdit::Move(40, 0)),
        PlanCommand::Edit(PlanEdit::Limit(40, None)),
        PlanCommand::ActivateLeg(40),
        PlanCommand::ActivateApproach,
        PlanCommand::VectorsToFinal,
        PlanCommand::MissedApproach,
        PlanCommand::Stored(StoredCommand::Activate(3)),
        PlanCommand::Stored(StoredCommand::Delete(3)),
        PlanCommand::Stored(StoredCommand::Edit(3, PlanEdit::Name(None))),
        PlanCommand::DirectTo(nowhere.clone(), Some(f64::NAN)),
        PlanCommand::DirectTo(nowhere, None),
        PlanCommand::Edit(PlanEdit::Insert(0, broken)),
        PlanCommand::Load {
            airport: "KTST".to_owned(),
            key: "NONE".to_owned(),
            transition: None,
            activate: true,
        },
        PlanCommand::Edit(PlanEdit::InsertAirway {
            index: 0,
            route: "V1".to_owned(),
            exit: "NONE".to_owned(),
        }),
    ];
    let others = [
        Command::Select(Select::Altitude(f64::NAN)),
        Command::Select(Select::Baro(f64::INFINITY)),
        Command::Select(Select::Course(f64::NAN)),
        Command::Select(Select::TurnCourse(1)),
        Command::Select(Select::CentreCourse),
        Command::Select(Select::HeadingToCurrent),
        Command::Select(Select::AltitudeToCurrent),
        Command::Select(Select::BaroForField),
        Command::Nav(NavCommand::Source(NavSource::Vloc(7))),
        Command::Nav(NavCommand::Bearing(9, BearingSource::Gps)),
        Command::Radio(RadioCommand::Active(TunerId::Com(0), 140_000)),
        Command::Radio(RadioCommand::Swap(TunerId::Nav(7))),
        Command::Radio(RadioCommand::Code(0o17777)),
        Command::Radio(RadioCommand::Microphone(5)),
        Command::Vnav(VnavCommand::Capture),
        Command::Vnav(VnavCommand::Set(Some(profile(f64::NAN)))),
        Command::Check(CheckCommand::Item(90, 0, true)),
        Command::Load(LoadCommand::Station(90, 1.0)),
        Command::Engine(EngineCommand::FuelRemaining(f64::NAN)),
        Command::Engine(EngineCommand::CalibrateFlow(1.0)),
        Command::Engine(EngineCommand::AdjustFlow(4.0)),
    ];
    let keys = KEYS.map(Command::Afcs);
    plans
        .map(Command::Plan)
        .into_iter()
        .chain(others)
        .chain(keys)
        .collect()
}

/// The avionics in the conditions the commands are given in.
fn conditions() -> Vec<Flier> {
    let mut made = Vec::new();
    let level = || Flier::at(270.0, 20.0, 90.0);
    made.push(level());
    made.push(Flier::touring());
    let mut engaged = level();
    engaged.send(Command::Afcs(AfcsKey::Autopilot));
    engaged.send(Command::Afcs(AfcsKey::Altitude));
    engaged.fly(2.0);
    made.push(engaged);
    let mut inbound = level();
    let tune = RadioCommand::Active(TunerId::Nav(0), LOCALIZER_KHZ);
    inbound.send(Command::Radio(tune));
    inbound.send(Command::Nav(NavCommand::Source(NavSource::Vloc(0))));
    inbound.send(Command::Afcs(AfcsKey::Approach));
    inbound.fly(2.0);
    made.push(inbound);
    let faults: [fn(&mut Sensed); 4] = [
        |sensed| sensed.gps = None,
        |sensed| sensed.attitude = None,
        |sensed| sensed.air = None,
        |sensed| sensed.servos.available = false,
    ];
    for fault in faults {
        let mut failed = level();
        failed.fault = fault;
        failed.fly(1.0);
        made.push(failed);
    }
    let mut starting = level();
    starting.uptime_s = 1.0;
    starting.fly(1.0);
    made.push(starting);
    let mut dark = Flier::at(270.0, 20.0, 90.0);
    dark.suite = Suite::new(c172s("N12345"));
    made.push(dark);
    made
}

#[test]
fn a_refused_command_changes_nothing() {
    let mut refused = Vec::new();
    for flier in conditions() {
        for command in commands() {
            let mut suite = flier.suite.clone();
            let Err(refusal) = suite.command(command.clone(), &flier.world) else {
                continue;
            };
            refused.push(refusal);
            // The crew is told why, and that is all that has changed.
            if let Some(message) = refusal.message() {
                assert!(told(&suite, message), "{command:?} {refusal:?}");
            }
            suite.alerts = flier.suite.alerts.clone();
            assert_eq!(suite, flier.suite, "{command:?} {refusal:?}");
        }
    }
    for expected in [
        Refusal::AttitudeOrAirDataInvalid,
        Refusal::ServosUnavailable,
        Refusal::PreflightTest,
        Refusal::NoYawDamper,
        Refusal::KeyInhibited,
        Refusal::NoReference,
        Refusal::NoGuidance,
        Refusal::NoVerticalProfile,
        Refusal::NoSuchRadio,
        Refusal::FrequencyOutOfRange,
        Refusal::CodeOutOfRange,
        Refusal::NoPosition,
        Refusal::NoSuchWaypoint,
        Refusal::AirwayNotJoined,
        Refusal::NoSuchProcedure,
        Refusal::NoApproach,
        Refusal::NoMissedApproach,
        Refusal::NoSuchPlan,
        Refusal::ValueOutOfRange,
        Refusal::NothingMeasured,
        Refusal::NoSuchItem,
    ] {
        assert!(refused.contains(&expected), "nothing gave {expected:?}");
    }
}

#[test]
fn a_command_finds_what_the_one_before_it_changed() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.send(Command::Plan(PlanCommand::Clear));
    let nav = Command::Afcs(AfcsKey::Nav);
    assert_eq!(flier.ask(nav.clone()), Err(Refusal::NoGuidance));
    let mut plan = FlightPlan::default();
    for bearing in [270.0, 90.0] {
        plan.points.push(crate::suite::fms::PlanPoint::new(point(
            "PNT",
            PointKind::User,
            bearing,
            30.0,
        )));
    }
    let replace = PlanCommand::Replace(Box::new(plan));
    assert_eq!(flier.ask(Command::Plan(replace)), Ok(()));
    assert_eq!(flier.ask(nav), Ok(()));
    let afcs = &flier.suite.afcs;
    assert!(afcs.lateral == Lateral::Gps || afcs.lateral_armed == Some(Lateral::Gps));
}
