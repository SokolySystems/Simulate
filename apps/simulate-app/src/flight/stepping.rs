//! One frame's worth of fixed steps, for whichever kind of flight is flying.

use sim_core::{ControlInputs, TickSpan};
use tracing::info;

use super::Flight;
use super::mode::{self, Mode};
use super::radio_sets::Around;
use crate::error::AppSimError;

/// The fastest a flight runs while flight dynamics, not orbital propagation, carry it.
const FLOWN_WARP_LIMIT: f64 = 4.0;

impl Flight {
    /// `factor`, governed by [`Flight::space_warp_status`] when a spaceflight is flying,
    /// and held to [`FLOWN_WARP_LIMIT`] whenever flight dynamics carry the vehicle.
    pub(super) fn governed_warp(&self, factor: f64, controls: ControlInputs) -> f64 {
        if factor <= 0.0 {
            return 0.0;
        }
        match &self.mode {
            Mode::Space(world) if world.coasting(controls) => self
                .space_warp_status(factor, controls)
                .map_or(factor, |status| status.achieved_warp),
            Mode::Space(_) => self
                .space_warp_status(factor, controls)
                .map_or(factor, |status| status.achieved_warp)
                .min(FLOWN_WARP_LIMIT),
            Mode::Free { .. } | Mode::Scenario(_) => factor.min(FLOWN_WARP_LIMIT),
        }
    }

    /// Advances the flight by `ticks` of master-clock time in whole steps of `step_s`
    /// seconds and returns how many ran.
    pub(super) fn step_mode(
        &mut self,
        ticks: TickSpan,
        controls: ControlInputs,
        step_s: f64,
    ) -> Result<u64, AppSimError> {
        let steps = match &mut self.mode {
            Mode::Free { .. } => self.step_free(ticks, step_s)?,
            Mode::Scenario(run) => {
                let steps = self.steps.steps_for(ticks);
                for _ in 0..steps {
                    self.prev_vehicle = run.vehicle();
                    run.step()?;
                    self.sensors.step(step_s);
                    self.scenario_sensor.on_step(
                        run.period(),
                        run.now(),
                        run.vehicle(),
                        &mut self.exposures,
                    );
                }
                if run.finished() && !self.finish_logged {
                    self.finish_logged = true;
                    info!(scenario = run.profile().title(), "scenario complete");
                }
                steps
            }
            Mode::Space(world) if world.coasting(controls) => {
                world.pump_plans();
                world.coast(ticks)?;
                self.prev_vehicle = world.vehicle();
                0
            }
            Mode::Space(world) => {
                world.pump_plans();
                let steps = self.steps.steps_for(ticks);
                for _ in 0..steps {
                    self.prev_vehicle = world.vehicle();
                    world.step(controls)?;
                    self.sensors.step(step_s);
                    self.scenario_sensor.on_step(
                        mode::space_period(),
                        world.now(),
                        world.vehicle(),
                        &mut self.exposures,
                    );
                }
                steps
            }
        };
        Ok(steps)
    }

    /// Advances free flight by `ticks`, with the avionics installed in the aircraft stepping
    /// between its own steps, and returns how many of those ran.
    fn step_free(&mut self, ticks: TickSpan, step_s: f64) -> Result<u64, AppSimError> {
        self.sync_engine_bank();
        let steps = self.step_equipped(ticks, step_s)?;
        if steps > 0 {
            self.step_weather_after_physics(steps as f64 * step_s);
        }
        Ok(steps)
    }

    /// Advances the free-flight world alone, and its sensors with it.
    pub(super) fn step_world(&mut self, ticks: TickSpan, step_s: f64) -> Result<u64, AppSimError> {
        let Mode::Free { world, panel, .. } = &mut self.mode else {
            return Ok(0);
        };
        let steps = world.advance(ticks)?;
        let exposures = world.take_exposures();
        let around = Around::new(&self.weather, &self.surface);
        around.listen(&mut self.radio, &exposures, &self.epoch)?;
        // A page's navigation camera renders its frames apart from the maps, and
        // nothing else in a page reads an optical exposure; handed on, they would
        // only draw the maps' hidden sensor slot.
        if self.page.is_none() {
            self.exposures.extend(exposures);
            for _ in 0..steps {
                self.sensors.step(step_s);
            }
        }
        if let Some(session) = world.session() {
            let block = session.block();
            mode::observe(panel, block.plant(), session.physics_time());
            let icing = block.latest_icing();
            self.weather.set_latest_icing(icing);
            self.sensors
                .set_icing_blockage(icing.pitot_blockage, icing.static_blockage);
        }
        Ok(steps)
    }
}
