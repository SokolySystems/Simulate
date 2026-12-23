//! A flight without a window, for a tablet to be linked to by hand.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sim_core::ControlInputs;
use sim_scenario::SimTimeScale;
use sim3x_avionics::command::{Command, Select};
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::suite::afcs::AfcsKey;
use sim3x_avionics::suite::fms::{FlightPlan, PlanCommand, PlanPoint};
use sim3x_navdata::{Parts, Sim3xNavDb};

use super::super::link::GlassLink;
use super::glass_flight;
use crate::app::panel_data;
use crate::flight::Flight;

const STEP: Duration = Duration::from_millis(20);
const CRUISE: ControlInputs = ControlInputs {
    pitch: 0.0,
    roll: 0.0,
    yaw: 0.0,
    throttle: 0.95,
};

#[test]
#[ignore = "flies in real time for $SIMULATE_GLASS_FLIGHT_S seconds for a tablet to show"]
fn a_flight_for_a_tablet() {
    let seconds = std::env::var("SIMULATE_GLASS_FLIGHT_S")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(60);
    let mut flight = glass_flight();
    let mut parts = flight.with_ground(Parts::default());
    let terrain = parts.terrain.take();
    parts = Parts::find(&panel_data());
    parts.terrain = terrain;
    flight.load_glass_database(Arc::new(Sim3xNavDb::from_parts_that_read(parts)));
    let mut link = GlassLink::default();
    let began = Instant::now();
    let mut next = began;
    let mut steps = 0_u32;
    while began.elapsed() < Duration::from_secs(seconds) {
        flight
            .advance_by(STEP.as_secs_f64(), CRUISE, SimTimeScale::RealTime)
            .unwrap();
        if steps == 50 {
            fly_up_the_bay(&mut flight);
        }
        link.step(&mut flight);
        steps = steps.wrapping_add(1);
        next += STEP;
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

fn fly_up_the_bay(flight: &mut Flight) {
    let database = flight.glass_database();
    let here = flight.glass().and_then(|suite| suite.sensed.gps).unwrap();
    let points = ["KDOV", "ENO", "KILG", "KPHL"].iter().filter_map(|ident| {
        let known = NavDb::named(database.as_ref(), ident, here.at);
        known.into_iter().next().map(PlanPoint::new)
    });
    let plan = FlightPlan {
        name: None,
        points: points.collect(),
        procedures: Vec::new(),
    };
    for command in [
        Command::Plan(PlanCommand::Replace(Box::new(plan))),
        Command::Select(Select::Altitude(4_500.0)),
        Command::Afcs(AfcsKey::Autopilot),
        Command::Afcs(AfcsKey::Nav),
    ] {
        flight.command_glass(command).unwrap();
    }
}
