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
fn the_attitude_comes_once_its_reference_has_found_its_level() {
    let mut flown = Flown::at(FIELD, 0.0);
    flown.deck = Installation::new(Suite::new(c172s("N12345")), 0.0);
    flown.fly(6.0);
    let sensed = &flown.deck.suite.sensed;
    assert!(sensed.attitude.is_none() && sensed.air.is_some());
    assert!((sensed.aligning.unwrap() - 0.2).abs() < 0.01);
    flown.fly(26.0);
    let sensed = &flown.deck.suite.sensed;
    assert!(sensed.attitude.is_some() && sensed.aligning.is_none());
}

#[test]
fn the_sky_holds_enough_satellites_everywhere_all_day() {
    for latitude in [-60.0, 0.0, 39.0, 70.0] {
        for hour in 0..24 {
            let antenna = Geodetic::from_degrees(latitude, -75.0, 0.0);
            let sky = satellites::in_view(antenna, START_UNIX_S + f64::from(hour) * 3_600.0);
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
        fix: true,
        specific_force_m_s2: None,
        indicated_m_s: None,
        static_pa: None,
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
