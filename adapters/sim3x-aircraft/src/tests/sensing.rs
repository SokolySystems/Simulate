//! What the avionics make of the sensors, against where the aeroplane truly is.

use sim_core::{AirframeArticulation, EngineReadout};
use sim_geo::LocalFrame;

use super::*;
use crate::satellites;

#[test]
fn the_displays_show_the_flight_the_aeroplane_makes() {
    let mut flown = Flown::at(FIELD, 70.0);
    flown.fly(20.0);
    let suite = &flown.deck.suite;
    let state = flown.board.true_state();
    let frame = LocalFrame::at(&flown.position());
    let velocity = frame.ecef_to_ned_vector(state.velocity_ecef);
    let knots = velocity.x.hypot(velocity.y) * 3_600.0 / 1_852.0;
    let fix = suite.sensed.gps.unwrap();
    assert!((fix.ground_speed_kt - knots).abs() < 1.5);
    assert!((fix.altitude_ft - flown.height_ft()).abs() < 30.0);
    assert!(fix.at.distance_nm(flown.place()) < 0.01);
    let air = suite.sensed.air.unwrap();
    assert!((air.pressure_alt_ft - flown.height_ft()).abs() < 40.0);
    assert!((air.vs_fpm + velocity.z * FEET_PER_METRE * 60.0).abs() < 60.0);
    assert!((85.0..115.0).contains(&air.ias_kt), "{} kt", air.ias_kt);
    let aoa = air.aoa.unwrap();
    assert!((0.1..0.5).contains(&aoa), "cruise uses {aoa} of the lift");
    let attitude = suite.sensed.attitude.unwrap();
    assert!((attitude.normal_g - 1.0).abs() < 0.1);
    assert!(attitude.lateral_g.abs() < 0.05);
    let heading_true = attitude.heading_deg.unwrap() + sim3x_avionics::demo::VARIATION_DEG;
    let track = velocity.y.atan2(velocity.x).to_degrees();
    assert!(wrap_180(heading_true - track).abs() < 6.0);
    let engine = &suite.sensed.engine;
    assert!((1_800.0..2_800.0).contains(&engine.rpm.unwrap()));
    assert!(engine.fuel_flow_gph.unwrap() > 4.0);
    assert!(engine.fuel_left_gal.unwrap() > 5.0 && engine.fuel_right_gal.unwrap() > 5.0);
    assert!(!suite.sensed.on_ground);
}

#[test]
fn the_attitude_reference_aligns_itself_within_the_first_minute() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.deck = Installation::new(Suite::new(c172s("N12345")), 0.0);
    flown.fly(5.0);
    let suite = &flown.deck.suite;
    let done = suite.sensed.aligning.unwrap();
    assert!((0.1..0.4).contains(&done), "{done}");
    assert!(suite.sensed.attitude.is_none() && suite.sensed.air.is_some());
    let failed = |suite: &Suite| suite.alerts.crew.iter().any(|a| a.text == "AHRS FAIL");
    assert!(!failed(suite), "it has not failed");
    flown.fly(55.0);
    let suite = &flown.deck.suite;
    assert_eq!(suite.sensed.aligning, None);
    assert!(suite.sensed.attitude.is_some() && !failed(suite));
}

#[test]
fn the_fuel_computer_begins_with_the_tanks_and_then_keeps_its_own_count() {
    let mut flown = Flown::at(FIELD, 0.0);
    let engine = &flown.deck.suite.sensed.engine;
    let tanks = engine.fuel_left_gal.unwrap() + engine.fuel_right_gal.unwrap();
    let counted = flown.deck.suite.engine.fuel_remaining().unwrap();
    assert!((counted - tanks).abs() < 0.2, "{counted} {tanks}");
    // What was kept from the last flight stands, whatever the tanks say.
    let mut kept = flown.deck.suite.engine.log();
    kept.fuel_remaining_gal = Some(12.0);
    let mut suite = Suite::new(c172s("N12345"));
    suite.engine.restore(&kept);
    flown.deck = Installation::new(suite, WARM_S);
    flown.fly(5.0);
    let counted = flown.deck.suite.engine.fuel_remaining().unwrap();
    assert!((11.9..=12.0).contains(&counted), "{counted}");
}

#[test]
fn the_photocell_feels_the_day() {
    let flown = Flown::at(FIELD, 0.0);
    let lux = flown.deck.suite.sensed.cockpit_lux.unwrap();
    let place = flown.position();
    assert!((lux - crate::daylight::on_the_panel_lux(place, START_UNIX_S)).abs() < 0.1 * lux);
}

#[test]
fn the_sky_holds_enough_satellites_everywhere_all_day() {
    for latitude in [-60.0, 0.0, 39.0, 70.0] {
        for hour in 0..24 {
            let antenna = Geodetic::from_degrees(latitude, -75.0, 0.0);
            let sky = satellites::in_view(antenna, START_UNIX_S + f64::from(hour) * 3_600.0, true);
            let used = sky.iter().filter(|satellite| satellite.used).count();
            assert!(
                (5..=14).contains(&used),
                "{used} at {latitude} after {hour} h"
            );
        }
    }
}

#[test]
fn a_failed_static_port_takes_the_air_data_and_the_autopilot_away() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.engage_level();
    let airframe = AirframeArticulation::default();
    let readings = Readings {
        utc_s: START_UNIX_S,
        solution: Some(flown.board.true_state()),
        reference: true,
        fix: true,
        specific_force_m_s2: None,
        indicated_m_s: None,
        static_pa: None,
        standby: None,
        outside_air_k: None,
        airframe: &airframe,
        antenna: flown.position(),
        traffic: None,
        ground_weather: None,
        servos: flown.servos.report(&flown.board, flown.yoke),
    };
    let asked = flown.deck.step(readings, &flown.world, STEP_S);
    assert!(flown.deck.suite.sensed.air.is_none());
    assert_eq!(asked, ServoCommands::default());
}

#[test]
fn the_tanks_and_the_probes_are_read_in_the_displays_units() {
    let mut airframe = AirframeArticulation::default();
    airframe.gauges.fuel_tanks_lbs = [Some(120.0), Some(60.0), None, None];
    airframe.gauges.engines = [EngineReadout {
        rpm: 2_400.0,
        manifold_pressure_pa: 3_386.389 * 24.0,
        ..EngineReadout::default()
    }; 2];
    airframe.cockpit.trim_norm = [0.0, -0.25, 0.0];
    let engine = crate::engine::sense(&airframe);
    assert_eq!(engine.fuel_left_gal, Some(20.0));
    assert_eq!(engine.fuel_right_gal, Some(10.0));
    assert!((engine.manifold_inhg.unwrap() - 24.0).abs() < 1e-9);
    assert_eq!(engine.pitch_trim, Some(0.25));
}

#[test]
fn the_outer_marker_sounds_as_the_aeroplane_passes_over_it() {
    const OUTER: LatLon = LatLon::new(39.581_21, -75.613_89);
    const APPROACH_DEG: f64 = 5.0;
    let mut flown = Flown::at(OUTER.moved(APPROACH_DEG + 180.0, 1.5), APPROACH_DEG);
    let mut heard = Vec::new();
    flown.watch(60.0, |flown| {
        let marker = flown.deck.suite.sensed.marker;
        heard.push((marker, flown.place().distance_nm(OUTER)));
    });
    assert!(
        heard
            .iter()
            .all(|(marker, _)| marker.is_none_or(|m| m == 0))
    );
    let over = heard.iter().filter(|(marker, _)| marker.is_some());
    let seconds = over.clone().count() as f64 * STEP_S;
    assert!((3.0..20.0).contains(&seconds), "{seconds} s");
    assert!(over.clone().all(|(_, nm)| *nm < 0.35));
}
