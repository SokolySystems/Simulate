//! The glass panel of N642SP in flight, over the outside view and alone, on the real maps
//! and the navigation data of this disk.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sim_core::ControlInputs;
use sim_glass::TouchPhase;
use sim_scenario::SimTimeScale;
use sim3x::command::{Command, Select};
use sim3x::face::Worked;
use sim3x::suite::afcs::AfcsKey;
use sim3x::suite::fms::{FlightPlan, PlanCommand, PlanPoint};
use sim3x_navdata::{Parts, Sim3xNavDb};

use super::VerifyHarness;
use crate::error::AppSimError;
use crate::sky_rig::SkyFrame;
use crate::vehicles::FreeFlightVehicle;

/// The panel is shown in this window.
const WINDOW: [u32; 2] = [1_920, 1_200];
/// The pilot sets the power and leaves the rest to the autopilot.
const CRUISE: ControlInputs = ControlInputs {
    pitch: 0.0,
    roll: 0.0,
    yaw: 0.0,
    throttle: 0.95,
};
/// Tiles come over the network; the shots wait no longer than this for them.
const PATIENCE: Duration = Duration::from_secs(25);

impl VerifyHarness {
    /// Flies for `seconds` with the controls held.
    pub(super) fn fly(&mut self, seconds: f64, controls: ControlInputs) -> Result<(), AppSimError> {
        for _ in 0..(seconds / 0.05).round() as u32 {
            self.flight
                .advance_by(0.05, controls, SimTimeScale::RealTime)?;
        }
        Ok(())
    }

    fn shoot_glass(&mut self, frames: usize, out: &std::path::Path) -> Result<(), AppSimError> {
        let body = self.flight.world().body();
        let sun = self.flight.world().sun_direction_ecef();
        self.settle_and_draw_flight_with_sky(&SkyFrame::fixed_sun(body, sun), frames, out)?;
        let failure = self.rig.glass_shown().map(|panel| panel.failure());
        assert_eq!(failure, Some(None), "the panel is shown and was drawn");
        Ok(())
    }

    /// Touches the display's screen where a finger at `at` of its 1280×768 would.
    fn tap(&mut self, at: [f32; 2]) {
        let Some((suite, database)) = self.flight.glass_in_use() else {
            return;
        };
        let Some(panel) = self.rig.glass_panel_mut() else {
            return;
        };
        let at_px = panel.window_px_of(at);
        let mut commands = Vec::new();
        for phase in [TouchPhase::Down, TouchPhase::Up] {
            if let Some(Worked::Display(input)) = panel.finger(1, phase, at_px) {
                commands.extend(panel.handle(&input, suite, database));
            }
        }
        for command in commands {
            self.flight.command_glass(command);
        }
    }
}

#[test]
#[ignore = "writes 1920x1200 shots of the glass panel in flight into $SIMULATE_VERIFY_OUT"]
fn render_the_glass_panel() -> Result<(), AppSimError> {
    let Some(dir) = std::env::var_os("SIMULATE_VERIFY_OUT").map(PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir).map_err(|e| AppSimError::Screenshot {
        detail: e.to_string(),
    })?;
    let Some(mut h) = VerifyHarness::with_size(WINDOW)? else {
        return Ok(());
    };
    h.flight.select_vehicle(FreeFlightVehicle::JsbsimC172)?;
    h.flight.select_livery("c172s", "n642sp")?;
    let mut parts = h.flight.with_ground(Parts::default());
    let terrain = parts.terrain.take();
    parts = Parts::find(&crate::app::navdata_directories());
    parts.terrain = terrain;
    h.flight
        .load_glass_database(Arc::new(Sim3xNavDb::from_parts_that_read(parts)));
    h.fly(1.0, CRUISE)?;
    enter_flight(&mut h);
    h.fly(5.0, CRUISE)?;
    h.flight.command_glass(Command::Afcs(AfcsKey::Nav));
    let began = Instant::now();
    let below = dir.join("glass_1_below.png");
    h.shoot_glass(60, &below)?;
    while began.elapsed() < PATIENCE && h.rig.glass_shown().is_some_and(|p| !p.settled()) {
        h.shoot_glass(20, &below)?;
    }
    if let Some(panel) = h.rig.glass_panel_mut() {
        panel.next_size();
    }
    h.fly(20.0, CRUISE)?;
    h.shoot_glass(60, &dir.join("glass_2_whole.png"))?;
    // The button beside the engine strip that opens the pages.
    h.tap([1_180.0, 740.0]);
    h.shoot_glass(40, &dir.join("glass_3_tapped.png"))?;
    h.gpu.check_device()?;
    Ok(())
}

/// A route up the bay, flown by the autopilot.
fn enter_flight(h: &mut VerifyHarness) {
    let database = h.flight.glass_database();
    let here = h.flight.glass().and_then(|suite| suite.sensed.gps);
    let Some(here) = here.map(|gps| gps.at) else {
        return;
    };
    let points = ["KDOV", "ENO", "KILG", "KPHL"].iter().filter_map(|ident| {
        let known = sim3x::navdata::NavDb::named(database.as_ref(), ident, here);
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
    ] {
        h.flight.command_glass(command);
    }
}
