//! What raises each message of the system, and what ends it.

use super::*;
use crate::command::{Setting, VnavCommand};
use crate::navdata::{Database, Edition, NavDb, NavPoint};
use crate::sensed::{Fault, FaultKind, Unit};
use crate::suite::fms::{FlightPlan, PlanEdit, StoredCommand};
use crate::suite::logs::LogCommand;
use crate::suite::logs::track::{TRACK_KEPT, TRACKS_SAVED, TrackCommand, TrackPart};
use crate::suite::receiver::{GpsCommand, GpsState};
use crate::suite::settings::{NextWaypointAlarm, RecordMode, TrackInterval};
use crate::suite::vnav::VnavProfile;
use alloc::boxed::Box;

/// Seconds at `now` for which `text` is among the messages, while the flight goes on.
fn held(flier: &Flier, text: &str) -> bool {
    told(&flier.suite, text)
}

fn insert(flier: &mut Flier, points: &[NavPoint]) {
    for (index, point) in points.iter().enumerate() {
        let insert = PlanCommand::Edit(PlanEdit::Insert(index, Box::new(point.clone())));
        flier.ask(Command::Plan(insert)).unwrap();
    }
    flier
        .ask(Command::Plan(PlanCommand::ActivateLeg(0)))
        .unwrap();
}

#[test]
fn lost_reception_is_told_until_it_is_back() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    assert!(!held(&flier, "Lost Satellite Reception"));
    flier.gps = false;
    flier.fly(1.0);
    assert!(held(&flier, "Lost Satellite Reception"));
    flier.send(Command::Alert(AlertCommand::SeeMessages));
    flier.fly(200.0);
    assert!(held(&flier, "Lost Satellite Reception"), "it still applies");
    flier.gps = true;
    flier.fly(0.1);
    assert!(!held(&flier, "Lost Satellite Reception"));
}

#[test]
fn a_receiver_that_never_had_a_place_has_not_lost_it() {
    let mut suite = Suite::new(c172s("N12345"));
    suite.step(Sensed::default(), STEP_S, &EmptyNavDb);
    assert!(!told(&suite, "Lost Satellite Reception"));
}

#[test]
fn a_message_about_what_is_over_goes_once_it_is_read() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let mut alarms = flier.suite.settings.alarms;
    alarms.fuel_tank_min = Some(1);
    flier.send(Command::Set(Setting::Alarms(alarms)));
    flier.fly(61.0);
    assert!(held(&flier, "Switch Fuel Tanks"));
    flier.send(Command::Alert(AlertCommand::SeeMessages));
    alarms.fuel_tank_min = None;
    flier.send(Command::Set(Setting::Alarms(alarms)));
    flier.fly(30.0);
    assert!(held(&flier, "Switch Fuel Tanks"));
    flier.fly(31.0);
    assert!(!held(&flier, "Switch Fuel Tanks"));
}

#[test]
fn the_next_track_and_a_steep_turn_are_told_until_they_are_flown() {
    let mut flier = Flier::at(270.0, 24.0, 90.0);
    let near = |ident, course, nm| point(ident, PointKind::Fix, course, nm);
    // From BRAVO back almost the way it came, to a point only half a mile away.
    let back = NavPoint {
        at: FIELD.moved(270.0, 20.0).moved(225.0, 0.5),
        ..near("BACK", 270.0, 20.0)
    };
    insert(&mut flier, &[near("BRAVO", 270.0, 20.0), back]);
    let mut alarms = flier.suite.settings.alarms;
    alarms.next_waypoint = NextWaypointAlarm::Distance(2.5);
    flier.send(Command::Set(Setting::Alarms(alarms)));
    flier.fly(1.0);
    assert!(!held(&flier, "Next DTK"));
    assert!(flier.fly_until(200.0, |f| held(f, "Next DTK 236°")));
    assert!(held(&flier, "Steep Turn Ahead"));
    let bravo = FIELD.moved(270.0, 20.0);
    assert!((2.4..=2.5).contains(&flier.at.distance_nm(bravo)));
    assert!(flier.fly_until(200.0, |f| !held(f, "Next DTK")));
    assert!(!held(&flier, "Steep Turn Ahead"));
    assert_eq!(
        flier.suite.fms.active_index(),
        Some(1),
        "the turn has begun"
    );
}

#[test]
fn the_arrival_is_told_near_the_destination() {
    let mut flier = Flier::at(270.0, 8.0, 90.0);
    insert(&mut flier, &[point("KTST", PointKind::Airport, 0.0, 0.0)]);
    let mut alarms = flier.suite.settings.alarms;
    alarms.arrival_nm = Some(5.0);
    flier.send(Command::Set(Setting::Alarms(alarms)));
    flier.fly(1.0);
    assert!(!held(&flier, "Arriving at"));
    assert!(flier.fly_until(200.0, |f| held(f, "Arriving at KTST")));
    assert!(flier.at.distance_nm(FIELD) > 4.9);
}

#[test]
fn the_descent_and_its_end_are_told_while_they_are_near() {
    let mut flier = Flier::at(270.0, 24.0, 90.0);
    insert(&mut flier, &[point("KTST", PointKind::Airport, 0.0, 0.0)]);
    let profile = VnavProfile {
        waypoint: "KTST".to_owned(),
        rate_fpm: 500.0,
        altitude_ft: 1_500.0,
        above_waypoint: false,
        before_nm: 5.0,
    };
    flier
        .ask(Command::Vnav(VnavCommand::Set(Some(profile))))
        .unwrap();
    flier
        .ask(Command::Vnav(VnavCommand::Messages(true)))
        .unwrap();
    let ahead = |f: &Flier| held(f, "Approaching VNAV Profile");
    assert!(flier.fly_until(600.0, ahead));
    flier.fly(30.0);
    assert!(ahead(&flier));
    // The aircraft flies on level, so the path comes down to it and passes.
    assert!(flier.fly_until(60.0, |f| !ahead(f)));
    let near = |f: &Flier| held(f, "Approaching Target Altitude");
    assert!(!near(&flier));
    flier.altitude_ft = 1_650.0;
    flier.fly(1.0);
    assert!(near(&flier));
    assert!(
        flier.fly_until(900.0, |f| !near(f)),
        "it goes past the target"
    );
}

#[test]
fn a_descent_to_a_waypoint_taken_out_of_the_plan_is_cancelled() {
    let mut flier = Flier::at(270.0, 24.0, 90.0);
    insert(&mut flier, &[point("KTST", PointKind::Airport, 0.0, 0.0)]);
    let profile = VnavProfile {
        waypoint: "KTST".to_owned(),
        rate_fpm: 500.0,
        altitude_ft: 1_500.0,
        above_waypoint: false,
        before_nm: 5.0,
    };
    flier
        .ask(Command::Vnav(VnavCommand::Set(Some(profile))))
        .unwrap();
    assert!(!held(&flier, "VNAV Cancelled"));
    flier.ask(Command::Plan(PlanCommand::Clear)).unwrap();
    assert_eq!(flier.suite.vnav.profile, None);
    assert!(held(&flier, "VNAV Cancelled"));
}

#[test]
fn a_fault_a_unit_reports_is_told_as_long_as_it_lasts() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| {
        let fault = |unit, kind| Fault { unit, kind };
        sensed.faults = vec![
            fault(Unit::Adahrs, FaultKind::Hardware),
            fault(Unit::EngineInterface, FaultKind::BackupInterface),
            fault(Unit::NavCom(2), FaultKind::Silent),
            fault(Unit::Display, FaultKind::AntennaShorted),
            fault(Unit::Adahrs, FaultKind::FieldModelOutOfDate),
        ];
    };
    flier.fly(0.1);
    let texts = [
        "ADAHRS1 hardware fault",
        "EIS using backup RS-232 interface",
        "Not receiving nav/comm 2 RS-232 data",
        "PFD1 GPS antenna shorted to ground",
        "AHRS IGRF data out of date",
    ];
    for text in texts {
        assert!(held(&flier, text), "{text}");
    }
    flier.fault = |_| {};
    flier.fly(0.1);
    assert!(texts.iter().all(|text| !held(&flier, text)));
}

/// A fault of each kind, and the words the guide has for it.
const FAULTS: [(Unit, FaultKind, &str); 22] = [
    (
        Unit::Magnetometer,
        FaultKind::Hardware,
        "MAG1 hardware fault",
    ),
    (
        Unit::Display,
        FaultKind::ConfigurationError,
        "Config module error",
    ),
    (
        Unit::Display,
        FaultKind::ConfigurationMissing,
        "Config module missing",
    ),
    (
        Unit::RollServo,
        FaultKind::BackupInterface,
        "Roll servo using backup RS-232 interface",
    ),
    (
        Unit::PitchServo,
        FaultKind::Temperature,
        "Pitch servo temperature out of spec",
    ),
    (
        Unit::AudioPanel,
        FaultKind::PowerSupply,
        "Audio panel power supply fault",
    ),
    (
        Unit::Adahrs,
        FaultKind::NetworkConflict,
        "Network communication error",
    ),
    (
        Unit::Adahrs,
        FaultKind::NetworkAddress,
        "ADAHRS1 Network address changed",
    ),
    (
        Unit::Adahrs,
        FaultKind::NotCalibrated,
        "AHRS not calibrated",
    ),
    (
        Unit::Adahrs,
        FaultKind::MagnetometerNotCalibrated,
        "AHRS magnetometer not calibrated",
    ),
    (
        Unit::Adahrs,
        FaultKind::MagneticAnomaly,
        "AHRS magnetic anomaly - check mag installation",
    ),
    (
        Unit::Adahrs,
        FaultKind::FieldModelInvalid,
        "AHRS magnetic field model invalid",
    ),
    (
        Unit::Adahrs,
        FaultKind::FieldModelOutOfDate,
        "AHRS IGRF data out of date",
    ),
    (
        Unit::Display,
        FaultKind::AudioDatabaseMissing,
        "PFD1 audio database missing",
    ),
    (
        Unit::Display,
        FaultKind::AudioDatabaseIncompatible,
        "PFD1 audio database incompatible",
    ),
    (Unit::Display, FaultKind::DatabaseError, "Database Error"),
    (
        Unit::Display,
        FaultKind::AntennaOpen,
        "PFD1 GPS antenna not connected",
    ),
    (
        Unit::Display,
        FaultKind::AntennaShorted,
        "PFD1 GPS antenna shorted to ground",
    ),
    (
        Unit::Display,
        FaultKind::ReceiverService,
        "PFD1 GPS receiver needs service",
    ),
    (
        Unit::Transponder,
        FaultKind::Silent,
        "Not receiving XPDR TIS-A RS-232 data",
    ),
    (
        Unit::NavCom(1),
        FaultKind::Silent,
        "Not receiving nav/comm 1 RS-232 data",
    ),
    (
        Unit::NavCom(2),
        FaultKind::CourseMismatch,
        "VHF nav/comm communication error",
    ),
];

#[test]
fn every_fault_is_told_in_the_words_of_the_guide_while_it_lasts() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let quiet = |flier: &Flier| FAULTS.iter().all(|(.., text)| !held(flier, text));
    flier.fly(0.1);
    assert!(quiet(&flier));
    flier.fault = |sensed| {
        let faults = FAULTS.map(|(unit, kind, _)| Fault { unit, kind });
        sensed.faults = faults.to_vec();
    };
    flier.fly(0.1);
    for (unit, kind, text) in FAULTS {
        assert_eq!(Fault { unit, kind }.text(), text);
        assert!(held(&flier, text), "{text}");
    }
    flier.fault = |_| {};
    flier.fly(0.1);
    assert!(quiet(&flier));
}

#[test]
fn a_demonstration_says_so() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    assert!(!held(&flier, "Demo Mode"));
    flier.fault = |sensed| sensed.demonstration = true;
    flier.fly(0.1);
    assert!(held(&flier, "Demo Mode - Do not use for navigation"));
}

#[test]
fn a_database_that_is_not_there_is_told() {
    let mut suite = Suite::new(c172s("N12345"));
    suite.step(Sensed::default(), STEP_S, &EmptyNavDb);
    for database in ["navigation", "terrain", "obstacle"] {
        let text = alloc::format!("PFD1 {database} database missing");
        assert!(told(&suite, &text), "{text}");
    }
    // Without a database nothing can be said about the waypoints of a plan.
    assert!(!told(&suite, "waypoint was deleted"));
    assert_eq!(EmptyNavDb.missing().len(), 3);
    assert_eq!(Database::Terrain.name(), "terrain");
    assert_eq!(EmptyNavDb.editions(), Vec::<Edition>::new());
}

#[test]
fn a_waypoint_the_database_no_longer_has_is_told() {
    let mut flier = Flier::at(270.0, 40.0, 90.0);
    let bravo = point("BRAVO", PointKind::Fix, 270.0, 20.0);
    let gone = point("GONE", PointKind::Vor, 270.0, 10.0);
    insert(&mut flier, core::slice::from_ref(&bravo));
    let save = PlanCommand::Stored(StoredCommand::Save(None));
    flier.ask(Command::Plan(save)).unwrap();
    flier.fly(6.0);
    assert!(!held(&flier, "Aviation waypoint"));
    let plan = FlightPlan {
        points: flier.suite.fms.plan.points.clone(),
        ..FlightPlan::default()
    };
    let with = |place: NavPoint| {
        let mut plan = plan.clone();
        plan.points[0].point = place;
        plan
    };
    flier.suite.fms.stored = vec![with(gone.clone())];
    flier.fly(6.0);
    assert!(held(&flier, "Aviation waypoint was deleted"));
    assert!(!held(&flier, "Aviation waypoint has moved"));
    let moved = NavPoint {
        at: bravo.at.moved(0.0, 1.0),
        ..bravo
    };
    flier.suite.fms.stored = vec![with(moved)];
    flier.fly(6.0);
    assert!(!held(&flier, "Aviation waypoint was deleted"));
    assert!(held(&flier, "Aviation waypoint has moved"));
    assert!(!held(&flier, "Point no longer in navigation database"));
    flier.suite.fms.plan = with(gone);
    flier.fly(6.0);
    assert!(held(&flier, "Point no longer in navigation database"));
}

#[test]
fn a_full_memory_is_told_in_its_own_words() {
    let mut flier = Flier::at(270.0, 40.0, 90.0);
    insert(&mut flier, &[point("BRAVO", PointKind::Fix, 270.0, 20.0)]);
    let store = Command::Plan(PlanCommand::Stored(StoredCommand::Save(None)));
    assert!((0..2_000).any(|_| flier.ask(store.clone()).is_err()));
    assert!(held(&flier, "Route Memory Full"));
}

#[test]
fn a_name_that_is_taken_is_told() {
    let save = |name: &str| PlanCommand::Stored(StoredCommand::Save(Some(name.to_owned())));
    let name = |index: usize, name: &str| {
        let edit = PlanEdit::Name(Some(name.to_owned()));
        PlanCommand::Stored(StoredCommand::Edit(index, edit))
    };
    for taken in [save("HOME"), name(1, "HOME")] {
        let mut flier = Flier::at(270.0, 40.0, 90.0);
        for command in [save("HOME"), save("AWAY"), name(1, "AWAY")] {
            flier.ask(Command::Plan(command)).unwrap();
        }
        assert!(!held(&flier, "Route Already Exists"));
        flier.ask(Command::Plan(taken)).unwrap_err();
        assert!(held(&flier, "Route Already Exists"));
        assert_eq!(flier.suite.fms.stored.len(), 2);
    }
}

#[test]
fn what_the_track_log_cannot_do_is_told() {
    let mut flier = Flier::at(270.0, 40.0, 90.0);
    flier.fly(3.0);
    let track = |command| Command::Log(LogCommand::Track(command));
    let save = track(TrackCommand::Save(TrackPart::Entire));
    for _ in 0..TRACKS_SAVED {
        flier.ask(save.clone()).unwrap();
    }
    flier.ask(save).unwrap_err();
    assert!(held(&flier, "Track Memory Full"));
    let rename = TrackCommand::Rename(0, "Track 02".to_owned());
    flier.ask(track(rename)).unwrap_err();
    assert!(held(&flier, "Track Already Exists"));

    // Two places short of full, a second between them.
    let active = &mut flier.suite.logs.track.active;
    let last = active.points().last().unwrap();
    while active.len() < TRACK_KEPT - 2 {
        active.push(last);
    }
    let mut setup = flier.suite.settings.track;
    (setup.record, setup.interval) = (RecordMode::Fill, TrackInterval::Time(1));
    flier.ask(Command::Set(Setting::Track(setup))).unwrap();
    assert!(!held(&flier, "Track Log Full"));
    flier.fly(5.0);
    assert!(held(&flier, "Track Log Full"));
    flier.ask(track(TrackCommand::Clear)).unwrap();
    flier.fly(1.0);
    assert!(!held(&flier, "Track Log Full"));
}

#[test]
fn the_receiver_says_how_far_it_has_come() {
    let mut suite = Suite::new(c172s("N12345"));
    let step = |sensed: &Sensed, suite: &mut Suite| {
        suite.step(sensed.clone(), STEP_S, &EmptyNavDb);
        suite.receiver.state
    };
    let satellite = |prn, used| crate::sensed::Satellite {
        prn,
        elevation_deg: 40.0,
        signal: 0.7,
        used,
        ..crate::sensed::Satellite::default()
    };
    let mut sensed = Sensed::default();
    assert_eq!(step(&sensed, &mut suite), GpsState::Autolocate);
    let there = Command::Gps(GpsCommand::Location(FIELD));
    suite.command(there, &EmptyNavDb).unwrap();
    assert_eq!(step(&sensed, &mut suite), GpsState::Searching);
    sensed.satellites = (1..=3).map(|prn| satellite(prn, false)).collect();
    assert_eq!(step(&sensed, &mut suite), GpsState::Acquiring);
    let mut fix = crate::sensed::GpsFix {
        at: FIELD,
        accuracy_ft: 30.0,
        ..crate::sensed::GpsFix::default()
    };
    sensed.gps = Some(fix);
    sensed.satellites = (1..=3).map(|prn| satellite(prn, true)).collect();
    let flat = GpsState::Flat { corrected: false };
    assert_eq!(step(&sensed, &mut suite), flat);
    fix.augmented = true;
    sensed.gps = Some(fix);
    sensed.satellites.push(satellite(4, true));
    let full = GpsState::Full { corrected: true };
    assert_eq!(step(&sensed, &mut suite), full);
    assert_eq!(full.text(), "3D Differential");
    sensed.gps = None;
    assert_eq!(step(&sensed, &mut suite), GpsState::Lost);
    let anew = Command::Gps(GpsCommand::Automatic);
    suite.command(anew, &EmptyNavDb).unwrap();
    sensed.satellites.clear();
    assert_eq!(step(&sensed, &mut suite), GpsState::Autolocate);
    assert!(!told(&suite, "Lost Satellite Reception"));
}
