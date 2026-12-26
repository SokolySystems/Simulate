use std::sync::Arc;

use sim_apollo::CockpitInstrumentSnapshot;
use sim_core::{
    ControlInputs, RateAdapter, RealTimeClock, SensorExposureEvent, SimInstant, SpectatorRig,
    TICKS_PER_SECOND, TickSpan, VehicleState,
};
use sim_scenario::{AirportPatternRun, PatternLeg, ScenarioProfile, ScenarioWorld, SimTimeScale};
use sim_spacetime::{SimEpoch, TimeScaleCatalog};
use tracing::debug;
use web_time::Instant;

use crate::error::AppSimError;
use crate::livery_session::LiverySession;
use crate::sensor_bus::{OnboardSensorBus, SensorRealism};
use crate::vehicles::FreeFlightVehicle;
use crate::weather_rig::WeatherRig;
use crate::world_surface::WorldSurfaceHandle;

mod aircraft_systems;
mod airport_spawn;
mod avionics_bay;
mod display;
mod estimate;
mod free_world;
#[cfg(test)]
mod gauge_hud_tests;
#[cfg(test)]
mod jwst_tests;
mod liveries;
mod manual;
mod mode;
mod npc;
#[cfg(test)]
mod outside_view_tests;
mod pacing;
mod page;
mod panel_gauges;
mod plant_block;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod presentation_tests;
mod radio_sets;
mod readouts;
mod rewind;
#[cfg(test)]
mod sensor_tests;
mod sensors;
#[cfg(test)]
mod space_tests;
mod space_ux;
mod space_world;
#[cfg(test)]
mod spawn_tests;
mod stepping;
#[cfg(test)]
mod tests;
mod views;
mod weather;
mod weather_radar;

use free_world::SolarSystem;
pub use free_world::SolarSystemError;
pub use manual::SpawnMode;
use mode::{FreeSpawn, Mode};
pub use pacing::{PacingMonitor, PacingSession, PacingStats};
use panel_gauges::PanelGauges;
pub use plant_block::{SystemsError, X500Command};
use radio_sets::RadioSets;
pub use readouts::ChainReadout;
use rewind::{RewindHistory, seconds};
use sensors::ScenarioSensorClock;
pub use space_ux::{SpaceHudChrome, SpaceLinkStatus, SpaceReferenceFrame};
pub use weather_radar::{StormRadarControls, StormRadars};

/// Longest wall-clock gap simulated after a stall (`500 ms`), long enough that a transient
/// tile-compile frame loses no simulated time, short enough that a backgrounded tab does not
/// fast-forward the aircraft into the ground.
const MAX_CATCH_UP_HZ: u64 = 2;
const _: () = assert!(TICKS_PER_SECOND.is_multiple_of(MAX_CATCH_UP_HZ));
const MAX_CATCH_UP: TickSpan = TickSpan::from_ticks(TICKS_PER_SECOND / MAX_CATCH_UP_HZ);

/// The simulated vehicle, the clocks that pace it against real time and [`SimTimeScale`],
/// its rewind history, the `30 Hz` optical sensor exposures, and the pacing monitor.
///
/// Free flight runs inside a [`sim_core::SimSession`] (stamped inputs, fixed steps, sensor
/// channel); scripted scenarios step their own run and stamp exposures with a
/// [`RateAdapter`] at each step's exact end.
pub struct Flight {
    mode: Mode,
    preferred_vehicle: FreeFlightVehicle,
    free_spawn: FreeSpawn,
    steps: RateAdapter,
    clock: RealTimeClock,
    last_frame: Option<Instant>,
    finish_logged: bool,
    prev_vehicle: VehicleState,
    /// Steadies the window's outside views.
    spectator: SpectatorRig,
    history: RewindHistory,
    pacing: PacingMonitor,
    discontinuity: u32,
    last_submitted: Option<ControlInputs>,
    scenario_sensor: ScenarioSensorClock,
    exposures: Vec<SensorExposureEvent>,
    exposures_emitted: u64,
    surface: WorldSurfaceHandle,
    sensors: OnboardSensorBus,
    gauges: PanelGauges,
    time_scales: Arc<TimeScaleCatalog>,
    solar: Arc<SolarSystem>,
    epoch: SimEpoch,
    model_origins: crate::vehicles::ModelOrigins,
    liveries: LiverySession,
    npc_fleet: crate::npc_fleet::NpcFleet,
    weather: WeatherRig,
    /// The sets aboard that hear the world by radio.
    radio: RadioSets,
    /// A link's page whose flight the C172 mission draws, when the app runs inside one.
    page: Option<crate::vehicles::PageFeed>,
    /// The avionics installed in the aircraft, and who may install them.
    bay: avionics_bay::AvionicsBay,
    /// Who builds the systems of aircraft, and the hands on the cockpit of the one flown.
    systems: aircraft_systems::SystemsCrew,
    /// Live payload gimbal articulation `[pan_rad, tilt_rad, roll_rad, zoom_factor]`.
    gimbal_articulation: [f64; 4],
}

impl Flight {
    /// Starts in interactive free flight on [`FreeFlightVehicle::default`] over a world
    /// surface of its own.
    pub fn new() -> Result<Self, AppSimError> {
        #[cfg(target_arch = "wasm32")]
        let surface = if matches!(
            crate::map_rig::ScenerySource::from_environment(),
            crate::map_rig::ScenerySource::RealWorld {}
        ) {
            WorldSurfaceHandle::new_bare_earth()
        } else {
            WorldSurfaceHandle::new()
        };
        #[cfg(not(target_arch = "wasm32"))]
        let surface = WorldSurfaceHandle::new();
        Self::with_surface(surface)
    }

    /// Starts in interactive free flight on [`FreeFlightVehicle::default`], with ground
    /// contact and spawn heights on `surface` (shared with the app's maps).
    pub fn with_surface(surface: WorldSurfaceHandle) -> Result<Self, AppSimError> {
        let preferred_vehicle = FreeFlightVehicle::default();
        let time_scales = Arc::new(TimeScaleCatalog::builtin()?);
        let solar = SolarSystem::load()?;
        let weather = WeatherRig::new();
        let mode = Mode::free_with_weather(
            preferred_vehicle,
            FreeSpawn::Delaware,
            &surface,
            &time_scales,
            &solar,
            None,
            None,
            &weather.shared(),
        )?;
        let epoch = mode.sim_epoch();
        let prev_vehicle = mode.vehicle();
        let mut liveries = LiverySession::new()?;
        let npc_fleet = crate::npc_fleet::NpcFleet::from_environment(&mut liveries);
        let mut flight = Self {
            steps: RateAdapter::new(mode.period()),
            mode,
            preferred_vehicle,
            free_spawn: FreeSpawn::Delaware,
            clock: RealTimeClock::new(MAX_CATCH_UP),
            last_frame: None,
            finish_logged: false,
            prev_vehicle,
            spectator: SpectatorRig::default(),
            history: RewindHistory::default(),
            pacing: PacingMonitor::default(),
            discontinuity: 0,
            last_submitted: None,
            scenario_sensor: ScenarioSensorClock::new(),
            exposures: Vec::new(),
            exposures_emitted: 0,
            surface,
            sensors: OnboardSensorBus::new(SensorRealism::default()),
            gauges: PanelGauges::default(),
            time_scales,
            solar,
            epoch,
            model_origins: crate::vehicles::ModelOrigins::default(),
            liveries,
            npc_fleet,
            weather,
            radio: RadioSets::default(),
            page: None,
            bay: avionics_bay::AvionicsBay::default(),
            systems: aircraft_systems::SystemsCrew::default(),
            gimbal_articulation: [0.0, 0.0, 0.0, 1.0],
        };
        flight.begin_flight()?;
        Ok(flight)
    }

    /// Starts `profile` from its beginning, or returns to free flight on `None`.
    pub fn select(&mut self, profile: Option<ScenarioProfile>) -> Result<(), AppSimError> {
        self.mode = match profile {
            Some(profile) => Mode::scenario(profile, &self.solar)?,
            None => self.free_mode(self.free_spawn)?,
        };
        self.begin_flight()
    }

    /// Switches to `vehicle` in interactive free flight.
    pub fn select_vehicle(&mut self, vehicle: FreeFlightVehicle) -> Result<(), AppSimError> {
        self.preferred_vehicle = vehicle;
        self.respawn_free(self.free_spawn)
    }

    /// Cycles to the next [`FreeFlightVehicle`] and enters free flight.
    #[cfg(test)]
    pub fn cycle_vehicle(&mut self) -> Result<FreeFlightVehicle, AppSimError> {
        let ext_count = u16::try_from(self.liveries.externals().len()).unwrap_or(u16::MAX);
        let next = self.preferred_vehicle.next_with_externals(ext_count);
        self.select_vehicle(next)?;
        Ok(next)
    }

    /// Restarts the active scenario, the spaceflight on its pad, or the free flight at
    /// its spawn, from the beginning.
    pub fn restart(&mut self) -> Result<(), AppSimError> {
        self.mode = match self.profile() {
            Some(profile) => Mode::scenario(profile, &self.solar)?,
            None if self.in_space() => self.space_mode()?,
            None => self.free_mode(self.free_spawn)?,
        };
        self.begin_flight()
    }

    /// Forgets the last frame's wall-clock instant, so the next frame simulates no time for the
    /// gap (a pause, a menu, a rewind, or a vehicle switch is not a stall to catch up on).
    pub fn note_wall_break(&mut self) {
        self.last_frame = None;
    }

    /// Generation of the flight's timeline, advanced with `wrapping_add(1)` whenever time
    /// jumps: a new flight, a restart, or a rewind.
    #[must_use]
    pub const fn discontinuity(&self) -> u32 {
        self.discontinuity
    }

    /// Rolling real-time pacing over the last two wall-clock seconds of unpaused frames.
    #[must_use]
    pub const fn pacing_stats(&self) -> PacingStats {
        self.pacing.stats()
    }

    /// Session-wide pacing totals.
    #[must_use]
    pub const fn pacing_session(&self) -> PacingSession {
        self.pacing.session()
    }

    /// Free-flight vehicle the next free flight uses (also while a scenario flies).
    #[must_use]
    pub const fn preferred_vehicle(&self) -> FreeFlightVehicle {
        self.preferred_vehicle
    }

    /// A new flight began: fresh clocks and history, one checkpoint at its start.
    fn begin_flight(&mut self) -> Result<(), AppSimError> {
        self.epoch = self.mode.sim_epoch();
        self.sync_scenario_npcs(self.profile())?;
        self.sensors = OnboardSensorBus::new(self.sensors.realism());
        self.sync_engine_bank();
        self.gauges = PanelGauges::for_flight(self)?;
        self.fit_radio_sets()?;
        self.power_up_avionics();
        self.forget_hands();
        self.history.clear();
        if self.page.is_none()
            && let Some(start) = self.capture_checkpoint()
        {
            self.history.push(start);
        }
        self.after_discontinuity();
        Ok(())
    }

    fn after_discontinuity(&mut self) {
        self.steps = RateAdapter::new(self.mode.period());
        self.clock = RealTimeClock::new(MAX_CATCH_UP);
        self.note_wall_break();
        self.finish_logged = false;
        self.prev_vehicle = self.vehicle_state();
        self.spectator.reset();
        self.discontinuity = self.discontinuity.wrapping_add(1);
        self.last_submitted = None;
        self.scenario_sensor.rephase();
        self.exposures.clear();
        let inputs = self.gauge_inputs();
        self.gauges.settle(&inputs);
        self.follow_heading();
    }

    /// Active scripted scenario profile, or `None` in free flight.
    #[must_use]
    pub fn profile(&self) -> Option<ScenarioProfile> {
        match &self.mode {
            Mode::Free { .. } | Mode::Space(_) => None,
            Mode::Scenario(run) => Some(run.profile()),
        }
    }

    /// Active [`PatternLeg`] when flying an airport traffic-pattern scenario.
    #[must_use]
    pub fn pattern_leg(&self) -> Option<PatternLeg> {
        match &self.mode {
            Mode::Free { .. } | Mode::Space(_) => None,
            Mode::Scenario(run) => run.pattern_run().map(AirportPatternRun::leg),
        }
    }

    /// Active [`FreeFlightVehicle`] when in free flight.
    #[must_use]
    pub fn free_vehicle(&self) -> Option<FreeFlightVehicle> {
        match &self.mode {
            Mode::Free { vehicle, .. } => Some(*vehicle),
            Mode::Scenario(_) | Mode::Space(_) => None,
        }
    }

    /// Central-body terrain world for the active flight.
    #[must_use]
    pub fn world(&self) -> ScenarioWorld {
        match &self.mode {
            Mode::Space(world) => world.world(),
            Mode::Free { .. } | Mode::Scenario(_) => self
                .profile()
                .map_or(ScenarioWorld::EarthGlobe, ScenarioProfile::world),
        }
    }

    /// Current simulation clock instant.
    #[must_use]
    pub fn now(&self) -> SimInstant {
        self.mode.now()
    }

    /// What each tick of this flight means in TDB, UTC and UT1. Dynamics,
    /// sky, air data and displays all read time from here.
    #[must_use]
    pub const fn sim_epoch(&self) -> &SimEpoch {
        &self.epoch
    }

    /// Current true `f64` ECEF [`VehicleState`].
    #[must_use]
    pub fn vehicle_state(&self) -> VehicleState {
        self.mode.vehicle()
    }

    /// Samples the wall clock once, before the pilot inputs are integrated.
    pub(crate) fn begin_frame(&mut self) -> f64 {
        let now = Instant::now();
        let elapsed_s = self
            .last_frame
            .map_or(0.0, |last| now.duration_since(last).as_secs_f64());
        self.last_frame = Some(now);
        elapsed_s
    }

    #[cfg(test)]
    pub(crate) fn advance_to_now(
        &mut self,
        controls: ControlInputs,
        time_scale: SimTimeScale,
    ) -> Result<f64, AppSimError> {
        let elapsed_s = self.begin_frame();
        self.advance_frame(elapsed_s, controls, time_scale)?;
        Ok(elapsed_s)
    }

    /// Latches this refresh's controls and records the unpaused flight cadence.
    pub(crate) fn advance_frame(
        &mut self,
        elapsed_s: f64,
        controls: ControlInputs,
        time_scale: SimTimeScale,
    ) -> Result<(), AppSimError> {
        let before_s = seconds(self.now());
        let epoch = self.discontinuity;
        if let Some(due_s) = self.page_due_s(elapsed_s) {
            self.advance_page_by_due(due_s, controls)?;
        } else {
            self.advance_by(elapsed_s, controls, time_scale)?;
        }
        if !matches!(time_scale, SimTimeScale::Paused) && epoch == self.discontinuity {
            self.pacing
                .record(elapsed_s, seconds(self.now()) - before_s);
        }
        Ok(())
    }

    /// Advances deterministically by `elapsed_s` wall-clock seconds under `time_scale`,
    /// latching `controls` through the session's stamped input queue in free flight and
    /// checkpointing for rewind every half simulated second.
    pub fn advance_by(
        &mut self,
        elapsed_s: f64,
        controls: ControlInputs,
        time_scale: SimTimeScale,
    ) -> Result<(), AppSimError> {
        let ticks = self
            .clock
            .advance(elapsed_s, self.governed_warp(time_scale.factor(), controls));
        let step_s = self.mode.period().as_seconds();
        if self.last_submitted != Some(controls) {
            self.submit_control_at(self.master_now(), controls);
        }
        let steps = self.step_mode(ticks, controls, step_s)?;
        self.after_steps(steps);
        Ok(())
    }

    fn after_steps(&mut self, steps: u64) {
        let dropped = sensors::trim_pending(&mut self.exposures);
        if dropped > 0 {
            debug!(
                dropped,
                "optical sensor exposures were not drained; oldest dropped"
            );
        }
        if steps > 0 {
            let inputs = self.gauge_inputs();
            if self.page.is_some() && steps > 8 {
                self.gauges.settle(&inputs);
            } else {
                let step_s = self.mode.period().as_seconds();
                for _ in 0..steps {
                    self.gauges.step(step_s, &inputs);
                }
            }
            self.follow_heading();
            self.commit_live_branch();
        }
        self.track_outside_views();
        if steps > 0
            && self.page.is_none()
            && self.history.due(self.now())
            && let Some(checkpoint) = self.capture_checkpoint()
        {
            self.history.push(checkpoint);
        }
    }

    /// Master-clock instant handed to the flight so far (at or after [`Self::now`]).
    fn master_now(&self) -> SimInstant {
        match &self.mode {
            Mode::Free { world, .. } => world.now(),
            Mode::Scenario(run) => run.now(),
            Mode::Space(world) => world.now(),
        }
    }

    /// Queues `controls` to take effect at the first free-flight physics step starting at
    /// or after `at` (clamped forward to the last queued instant), returning the instant
    /// used. Scripted scenarios fly their own controls and ignore it.
    pub fn submit_control_at(&mut self, at: SimInstant, controls: ControlInputs) -> SimInstant {
        self.last_submitted = Some(controls);
        match &mut self.mode {
            Mode::Free { world, .. } => world.submit_at(at, controls),
            Mode::Scenario(_) | Mode::Space(_) => at,
        }
    }

    /// Cockpit instrument snapshot as of the latest simulation step.
    #[must_use]
    pub fn cockpit(&self) -> CockpitInstrumentSnapshot {
        match &self.mode {
            Mode::Free { panel, .. } => panel.snapshot(),
            Mode::Scenario(run) => run.cockpit(),
            Mode::Space(world) => world.cockpit(),
        }
    }
}
