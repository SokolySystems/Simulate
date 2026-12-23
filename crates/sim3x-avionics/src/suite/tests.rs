mod instruments;
mod outcomes;
mod validity;

use super::Suite;
use super::alerts::{AlertLevel, MinimumsStage, Sound};
use super::engine::EngineCommand;
use super::fms::PlanCommand;
use super::hazards::{HazardKind, Threat};
use super::load::Balance;
use super::status::Reversion;
use super::timers::TimerCommand;
use crate::aircraft::{BandKind, c172s};
use crate::command::{AlertCommand, Command, NavCommand, RadioCommand, Select, TunerId};
use crate::demo::{FIELD, Flier, STEP_S, VOR_KHZ, point};
use crate::navdata::{Airspace, AirspaceClass, EmptyNavDb, Obstacle, PointKind};
use crate::sensed::{AirData, Attitude, EngineSensors, GpsFix, Sensed, Standby, Traffic};
use crate::suite::nav::{BearingSource, NavSource, ToFrom};
use alloc::borrow::ToOwned;
use alloc::vec;
use alloc::vec::Vec;

fn heard(suite: &Suite, sound: Sound) -> usize {
    let sounds = suite.alerts.sounds.iter();
    sounds.filter(|(_, played)| *played == sound).count()
}

fn told(suite: &Suite, text: &str) -> bool {
    suite.alerts.messages.iter().any(|m| m.text.contains(text))
}

#[test]
fn a_copy_crosses_a_wire_unchanged() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.send(Command::Plan(PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: "I09".to_owned(),
        transition: None,
        activate: false,
    }));
    flier.fly(2.0);
    let bytes = postcard::to_allocvec(&flier.suite).unwrap();
    let copy: Suite = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(copy, flier.suite);
    assert!(bytes.len() < 16 * 1024, "{} bytes", bytes.len());
}

#[test]
fn nothing_is_shown_without_sensors() {
    let mut suite = Suite::new(c172s("N12345"));
    for _ in 0..100 {
        suite.step(Sensed::default(), STEP_S, &EmptyNavDb);
    }
    assert_eq!(suite.flight.altitude_ft, None);
    assert_eq!(suite.status.air, Reversion::Failed);
    let texts: Vec<_> = suite.alerts.crew.iter().map(|a| a.text.as_str()).collect();
    assert_eq!(texts, ["AHRS FAIL", "ADC FAIL"]);
}

#[test]
fn the_standby_stands_in_and_is_compared() {
    let mut suite = Suite::new(c172s("N12345"));
    let air = |ias_kt| AirData {
        ias_kt,
        ..AirData::default()
    };
    let level = Attitude::default();
    let banked = Attitude {
        roll_deg: 12.0,
        ..level
    };
    let sensed = |primary: Option<Attitude>| Sensed {
        attitude: primary,
        air: Some(air(100.0)),
        gps: Some(GpsFix::default()),
        standby: Some(Standby {
            air: Some(air(85.0)),
            attitude: Some(banked),
        }),
        ..Sensed::default()
    };
    suite.step(sensed(Some(level)), STEP_S, &EmptyNavDb);
    assert_eq!(suite.status.miscompares, ["ATT", "IAS"]);
    suite.step(sensed(None), STEP_S, &EmptyNavDb);
    assert_eq!(suite.status.attitude, Reversion::Standby);
    assert_eq!(suite.sensed.attitude, Some(banked));
    assert!(suite.status.uncompared.iter().any(|name| name == "ATT"));
    let texts: Vec<_> = suite.alerts.crew.iter().map(|a| a.text.as_str()).collect();
    assert_eq!(texts, ["AHRS FAIL", "AHRS REVERT"]);
}

#[test]
fn a_radial_is_flown_from_and_to() {
    let mut flier = Flier::at(180.0, 25.0, 0.0);
    flier.send(Command::Radio(RadioCommand::Active(
        TunerId::Nav(1),
        VOR_KHZ,
    )));
    flier.send(Command::Nav(NavCommand::Source(NavSource::Vloc(1))));
    flier.send(Command::Nav(NavCommand::Bearing(0, BearingSource::Vloc(1))));
    flier.send(Command::Nav(NavCommand::Bearing(
        1,
        BearingSource::NearestAirport,
    )));
    flier.fly(0.1);
    flier.send(Command::Select(Select::CentreCourse));
    flier.fly(0.1);
    assert!((flier.suite.selections.course_deg[1] - 11.0).abs() < 1.1);
    let cdi = flier.suite.nav.cdi;
    assert_eq!(cdi.flag, Some(ToFrom::To));
    assert!(cdi.right.unwrap().abs() < 0.1);
    let [station, airport] = &flier.suite.nav.bearings;
    assert!((station.bearing_deg.unwrap() - 11.0).abs() < 1.0);
    assert_eq!(airport.ident, "KTST");
    flier.send(Command::Select(Select::TurnCourse(180)));
    flier.fly(0.1);
    assert_eq!(flier.suite.nav.cdi.flag, Some(ToFrom::From));
}

#[test]
fn the_altitude_alerter_sounds_on_the_way_and_on_leaving() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.send(Command::Select(Select::Altitude(4_500.0)));
    flier.fly(0.1);
    assert_eq!(heard(&flier.suite, Sound::Altitude), 0);
    for (altitude, tones) in [(3_600.0, 1), (4_350.0, 2), (4_500.0, 2), (4_750.0, 3)] {
        flier.altitude_ft = altitude;
        flier.fly(0.1);
        assert_eq!(heard(&flier.suite, Sound::Altitude), tones, "{altitude}");
    }
    assert!(flier.suite.alerts.altitude.deviated());
}

#[test]
fn minimums_are_called_once_going_down() {
    let mut flier = Flier::at(270.0, 5.0, 90.0);
    flier.send(Command::Select(Select::Minimums(Some(2_900.0))));
    flier.hands = Some([0.0, -4.0]);
    flier.fly(30.0);
    assert_eq!(flier.suite.alerts.minimums, MinimumsStage::Reached);
    assert_eq!(heard(&flier.suite, Sound::Minimums), 1);
}

#[test]
fn rising_ground_ahead_is_called() {
    let mut flier = Flier::at(90.0, 6.0, 90.0);
    flier.world.ridge_ft = 2_800.0;
    let warned = |f: &Flier| f.suite.hazards.terrain.is_some();
    assert!(flier.fly_until(200.0, warned));
    let alert = flier.suite.hazards.terrain.unwrap();
    assert_eq!(
        (alert.kind, alert.level),
        (HazardKind::Terrain, AlertLevel::Caution)
    );
    assert!(heard(&flier.suite, Sound::CautionTerrain) > 0);
    flier.altitude_ft = 2_850.0;
    flier.fly(60.0);
    let alert = flier.suite.hazards.terrain.unwrap();
    assert_eq!(alert.level, AlertLevel::Warning);
}

#[test]
fn an_obstacle_on_the_path_is_called() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.world.obstacles.push(Obstacle {
        at: FIELD.moved(270.0, 18.9),
        top_msl_ft: 2_950.0,
        height_ft: 1_000.0,
        lighted: true,
    });
    flier.fly(2.0);
    let alert = flier.suite.hazards.terrain.unwrap();
    assert_eq!(
        (alert.word(), alert.level),
        ("OBSTACLE", AlertLevel::Caution)
    );
}

#[test]
fn closing_traffic_is_an_alert_and_passing_traffic_is_not() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let ahead = Traffic {
        ident: "N1".to_owned(),
        at: flier.at.moved(90.0, 1.4),
        altitude_ft: Some(3_300.0),
        track_deg: Some(270.0),
        ground_speed_kt: 120.0,
        ..Traffic::default()
    };
    let passing = Traffic {
        ident: "N2".to_owned(),
        at: flier.at.moved(0.0, 3.0),
        track_deg: Some(0.0),
        ..ahead.clone()
    };
    let far = Traffic {
        ident: "N3".to_owned(),
        at: flier.at.moved(180.0, 15.0),
        ..ahead.clone()
    };
    flier.fly(0.05);
    let mut sensed = flier.suite.sensed.clone();
    sensed.traffic = Some(vec![far, passing, ahead]);
    flier.suite.step(sensed, STEP_S, &flier.world);
    let threats: Vec<_> = flier
        .suite
        .hazards
        .traffic
        .iter()
        .map(|t| (t.traffic.ident.as_str(), t.threat))
        .collect();
    assert_eq!(
        threats,
        [
            ("N1", Threat::Alert),
            ("N2", Threat::Near),
            ("N3", Threat::Other)
        ]
    );
    assert_eq!(flier.suite.hazards.traffic[0].clock(90.0), 12);
    assert_eq!(heard(&flier.suite, Sound::Traffic), 1);
}

#[test]
fn an_airspace_ahead_is_told_once_until_it_is_entered() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let corner = |course, nm| FIELD.moved(course, nm);
    flier.world.airspaces.push(Airspace {
        name: "TEST CLASS D".to_owned(),
        class: AirspaceClass::D,
        floor_ft: 0.0,
        ceiling_ft: 3_500.0,
        outline: vec![
            corner(225.0, 7.0),
            corner(315.0, 7.0),
            corner(45.0, 7.0),
            corner(135.0, 7.0),
        ],
    });
    flier.fly(60.0);
    assert!(told(&flier.suite, "Airspace Ahead, Within 10 Minutes"));
    let count = flier.suite.alerts.messages.len();
    flier.fly(60.0);
    assert_eq!(flier.suite.alerts.messages.len(), count);
    flier.at = FIELD.moved(270.0, 2.0);
    flier.fly(10.0);
    assert!(told(&flier.suite, "Inside Airspace: TEST CLASS D"));
}

#[test]
fn the_fuel_computer_counts_and_is_calibrated() {
    let mut suite = Suite::new(c172s("N12345"));
    let tabs = Command::Engine(EngineCommand::FuelTabs);
    suite.command(tabs, &EmptyNavDb).unwrap();
    let sensed = Sensed {
        engine: EngineSensors {
            rpm: Some(2_400.0),
            manifold_inhg: Some(24.0),
            fuel_flow_gph: Some(10.0),
            ..EngineSensors::default()
        },
        ..Sensed::default()
    };
    for _ in 0..3_600 {
        suite.step(sensed.clone(), 1.0, &EmptyNavDb);
    }
    assert!((suite.engine.fuel_used_gal - 10.0).abs() < 0.01);
    assert!((suite.engine.fuel_remaining_gal - 25.0).abs() < 0.01);
    let hours = suite.engine.endurance_h(&sensed.engine).unwrap();
    assert!((hours - 2.5).abs() < 0.01);
    assert!((0.6..0.8).contains(&suite.engine.power.unwrap()));
    let calibrate = Command::Engine(EngineCommand::CalibrateFlow(11.0));
    suite.command(calibrate, &EmptyNavDb).unwrap();
    let flow = suite.engine.flow_gph(&sensed.engine).unwrap();
    assert!((flow - 11.0).abs() < 0.01);
}

#[test]
fn lean_assist_finds_the_first_and_last_peak() {
    let mut suite = Suite::new(c172s("N12345"));
    let assist = Command::Engine(EngineCommand::LeanAssist(true));
    suite.command(assist, &EmptyNavDb).unwrap();
    // Each cylinder's temperature rises to its own peak as the fuel flow falls.
    let peaks = [9.6, 9.0, 8.5, 8.8];
    let mut flow = 13.0;
    while flow > 7.5 {
        let sensed = Sensed {
            engine: EngineSensors {
                fuel_flow_gph: Some(flow),
                egt_f: peaks.map(|peak: f64| Some(1_480.0 - (flow - peak).abs() * 45.0)),
                ..EngineSensors::default()
            },
            ..Sensed::default()
        };
        suite.step(sensed, 0.2, &EmptyNavDb);
        flow -= 0.02;
    }
    let lean = suite.engine.lean.unwrap();
    assert_eq!((lean.first, lean.last), (Some(0), Some(2)));
    let at_peak = lean.flow_at_peak_gph.unwrap();
    assert!((at_peak - 9.6).abs() < 0.25, "{at_peak}");
}

#[test]
fn gauges_and_the_envelope_judge() {
    let aircraft = c172s("N12345");
    let oil = &aircraft.engine.oil_pressure;
    assert_eq!(oil.judge(10.0), BandKind::Warning);
    assert_eq!(oil.judge(70.0), BandKind::Normal);
    assert_eq!(oil.judge(140.0), BandKind::Warning);
    let at = |weight_lb, arm_in| Balance { weight_lb, arm_in };
    assert!(aircraft.mass.allows(at(2_300.0, 42.0)));
    assert!(aircraft.mass.allows(at(2_550.0, 44.0)));
    assert!(!aircraft.mass.allows(at(2_560.0, 44.0)));
    assert!(!aircraft.mass.allows(at(2_400.0, 36.0)));
    let suite = Suite::new(aircraft);
    let loading = suite.load.balance(&suite.aircraft, 40.0);
    assert!((loading.now.weight_lb - 2_101.0).abs() < 0.1);
    assert!(suite.aircraft.mass.allows(loading.now));
}

#[test]
fn a_flight_is_logged() {
    let mut flier = Flier::at(270.0, 5.0, 90.0);
    flier.fly(120.0);
    assert!(flier.suite.timers.flying);
    assert!(flier.suite.timers.track.len() > 20);
    let mut sensed = flier.suite.sensed.clone();
    sensed.on_ground = true;
    sensed.gps = sensed.gps.map(|fix| crate::sensed::GpsFix {
        ground_speed_kt: 5.0,
        at: FIELD,
        ..fix
    });
    for _ in 0..30 {
        flier.suite.step(sensed.clone(), 1.0, &flier.world);
    }
    let flight = &flier.suite.timers.flights[0];
    assert_eq!((flight.from.as_str(), flight.to.as_str()), ("KTST", "KTST"));
    assert!((flight.lasted_s - 121.0).abs() < 3.0, "{}", flight.lasted_s);
    flier.send(Command::Timer(TimerCommand::DeleteFlight(0)));
    assert!(flier.suite.timers.flights.is_empty());
}

#[test]
fn messages_and_alerts_are_acknowledged() {
    let mut flier = Flier::at(270.0, 5.0, 90.0);
    flier.gps = false;
    flier.fly(1.0);
    assert!(told(&flier.suite, "Lost Satellite Reception"));
    flier.send(Command::Alert(AlertCommand::SeeMessages));
    assert!(flier.suite.alerts.messages.iter().all(|m| m.seen));
}

#[test]
fn the_glide_reaches_further_downwind() {
    let mut flier = Flier::at(270.0, 5.0, 90.0);
    flier.wind = [25.0, 0.0];
    flier.fly(60.0);
    let ring = &flier.suite.glide.ring;
    let reach = |index: usize| ring[index].distance_nm(flier.at);
    assert!(reach(0) > reach(18) + 1.0, "{} {}", reach(0), reach(18));
    let best = flier.suite.glide.best.as_ref().unwrap();
    assert_eq!(
        best.ident,
        point("KTST", PointKind::Airport, 0.0, 0.0).ident
    );
}
