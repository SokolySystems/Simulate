//! The glass flight deck on a whole flight.

use sim_core::ControlInputs;
use sim_scenario::SimTimeScale;
use sim3x_avionics::command::{Command, Select};
use sim3x_avionics::earth::{LatLon, wrap_180, wrap_360};
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::suite::afcs::{AfcsKey, Lateral};

use super::*;
use crate::flight::SpawnMode;

/// The Cessna 172 under `livery`, in the air.
fn cessna(livery: &str) -> Flight {
    let mut flight = Flight::new().unwrap();
    flight.select_livery("c172s", livery).unwrap();
    flight.restart().unwrap();
    flight
}

fn cruise() -> ControlInputs {
    ControlInputs {
        throttle: 0.72,
        ..ControlInputs::default()
    }
}

/// Flies `seconds` in frames of `frame_s`.
fn fly(flight: &mut Flight, seconds: f64, frame_s: f64) {
    for _ in 0..(seconds / frame_s).round() as u32 {
        flight
            .advance_by(frame_s, cruise(), SimTimeScale::RealTime)
            .unwrap();
    }
}

fn heading_deg(flight: &Flight) -> f64 {
    let attitude = flight.glass().unwrap().sensed.attitude;
    attitude.unwrap().heading_deg.unwrap()
}

/// Engages the autopilot on a heading `turn_deg` to the right of the present one, which it
/// returns.
fn engage_heading(flight: &mut Flight, turn_deg: f64) -> f64 {
    let selected = wrap_360(heading_deg(flight) + turn_deg);
    let select = Command::Select(Select::Heading(selected));
    flight.command_glass(select).unwrap();
    for key in [AfcsKey::Autopilot, AfcsKey::Heading, AfcsKey::Altitude] {
        flight.command_glass(Command::Afcs(key)).unwrap();
    }
    selected
}

#[test]
fn only_the_glass_tail_has_the_flight_deck() {
    let mut flight = cessna("n642sp");
    assert_eq!(
        flight
            .glass()
            .map(|suite| suite.aircraft.registration.as_str()),
        Some("N642SP")
    );
    flight.select_livery("c172s", "n172sp").unwrap();
    fly(&mut flight, 0.1, 0.1);
    assert!(flight.glass().is_none(), "the other tail flies with dials");
    flight.select_livery("c172s", "n642sp").unwrap();
    fly(&mut flight, 0.1, 0.1);
    assert!(flight.glass().is_some());
}

#[test]
fn the_displayed_flight_is_the_one_flown() {
    let mut flight = cessna("n642sp");
    fly(&mut flight, 5.0, 0.1);
    let suite = flight.glass().unwrap();
    let truth = flight.vehicle_state();
    let place = sim_geo::ecef_to_geodetic(truth.position_ecef);
    let at = LatLon::new(place.lat_rad.to_degrees(), place.lon_rad.to_degrees());
    let shown = suite.sensed.gps.unwrap();
    assert!(shown.at.distance_nm(at) < 0.02, "{:?} at {at:?}", shown.at);
    let geoid_m = sim_geo::egm96_undulation_m(place.lat_rad, place.lon_rad);
    let height_ft = (place.height_m - geoid_m) * sim3x_avionics::earth::FEET_PER_METRE;
    assert!((shown.altitude_ft - height_ft).abs() < 60.0);
    let air = suite.sensed.air.unwrap();
    assert!(air.ias_kt > 60.0, "{} knots", air.ias_kt);
    assert!(suite.sensed.engine.rpm.unwrap_or_default() > 1_000.0);
}

#[test]
fn the_autopilot_of_the_panel_flies_the_aircraft() {
    let mut flight = cessna("n642sp");
    fly(&mut flight, 2.0, 0.05);
    let selected = engage_heading(&mut flight, 60.0);
    fly(&mut flight, 60.0, 0.05);
    let suite = flight.glass().unwrap();
    assert!(suite.afcs.engaged, "the autopilot stayed on");
    assert_eq!(suite.afcs.lateral, Lateral::Heading);
    let off = wrap_180(heading_deg(&flight) - selected);
    assert!(off.abs() < 3.0, "{off} degrees off the selected heading");
}

#[test]
fn the_avionics_do_not_depend_on_the_length_of_a_frame() {
    let mut flight = cessna("n642sp");
    fly(&mut flight, 1.0, 0.25);
    engage_heading(&mut flight, 30.0);
    fly(&mut flight, 8.5, 0.25);
    let long_frames = (flight.glass().cloned(), flight.vehicle_state());
    // The same flight over again, as each one starts at the hour it is flown.
    let back_s = flight.rewind_by_seconds(8.0).unwrap();
    fly(&mut flight, back_s, 0.125);
    let short_frames = (flight.glass().cloned(), flight.vehicle_state());
    assert_eq!(short_frames, long_frames);
}

#[test]
fn rewinding_takes_the_avionics_and_the_servos_back() {
    let mut flight = cessna("n642sp");
    fly(&mut flight, 2.0, 0.25);
    engage_heading(&mut flight, 45.0);
    fly(&mut flight, 6.0, 0.25);
    let live = (flight.glass().cloned(), flight.vehicle_state());
    let back_s = flight.rewind_by_seconds(4.0).unwrap();
    let earlier = flight.glass().cloned();
    assert_ne!(earlier, live.0);
    assert!(earlier.unwrap().afcs.engaged);
    fly(&mut flight, back_s, 0.25);
    let again = (flight.glass().cloned(), flight.vehicle_state());
    assert_eq!(again, live, "the same flight, bit for bit");
}

#[test]
fn the_database_stands_on_the_ground_the_wheels_stand_on() {
    let mut flight = cessna("n642sp");
    let (_, dover) = sim_scenery::builtin_airport_database()
        .by_code("KDOV")
        .unwrap();
    flight
        .spawn_at_airport_record(dover, 0, SpawnMode::Threshold)
        .unwrap();
    fly(&mut flight, 1.0, 0.05);
    let shown = flight.glass().unwrap().sensed.gps.unwrap();
    let ground_ft = flight.glass_database().terrain_ft(shown.at).unwrap();
    let above_ft = shown.altitude_ft - ground_ft;
    assert!(
        (0.0..25.0).contains(&above_ft),
        "standing {above_ft} ft above the terrain model"
    );
}
