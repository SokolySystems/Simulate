//! [`FreeFlightPlant`] as a [`sim_core::Block`], so free flight runs inside a
//! [`sim_core::SimSession`] with stamped inputs, fixed steps, and sensor exposures.

use std::cell::{Cell, RefCell};

use glam::{DQuat, DVec3};
use sim_atmosphere::{AtmosphereField, AtmosphereSample, GeoidStandardAtmosphere};
use sim_avionics_bay::ServoDemand;
use sim_core::{
    AntiIceControls, Block, BlockError, ControlInputs, IcingBlock, IcingConfig, IcingEffects,
    IcingInput, IcingSeed, IcingSnapshot, RateAdapter, SystemControls, TickSpan, TurbulenceBlock,
    TurbulenceConfig, TurbulenceInput, TurbulenceSnapshot, VehicleState,
};
use sim_geo::{BodyEllipsoid, Geodetic, LocalFrame, UtcTime, ecef_to_geodetic};
use sim_rf::{RfScene, SceneryTerrain};
use tracing::error;

use crate::error::AppSimError;
use crate::vehicles::{FreeFlightPlant, PlantSnapshot};
use crate::weather_rig::SharedWeatherField;
use crate::world_surface::WorldSurfaceHandle;

mod conventional;
mod fitted;
#[cfg(test)]
mod tests;

pub use fitted::{Fitted, SystemsError};

const BLOCK_NAME: &str = "free-flight plant";

/// Bit-exact snapshot of [`PlantBlock`] across plant dynamics, turbulence, icing, and weather UTC.
#[derive(Debug, Clone)]
pub struct PlantBlockSnapshot {
    plant: PlantSnapshot,
    turbulence: Option<TurbulenceSnapshot>,
    icing: IcingSnapshot,
    utc: UtcTime,
    /// What installed avionics have asked of the servos, not yet done.
    servos: Option<(ServoDemand, TickSpan)>,
    /// The aircraft's systems, in one that has them.
    systems: Option<fitted::SavedSystems>,
    bank: Option<Box<conventional::Installation>>,
}

impl PlantBlockSnapshot {
    /// Wraps a bare [`PlantSnapshot`] for snapshot-mismatch testing.
    #[cfg(test)]
    pub(crate) fn from_plant(plant: PlantSnapshot) -> Self {
        Self {
            plant,
            turbulence: TurbulenceBlock::new(TurbulenceConfig::default())
                .ok()
                .map(|b| b.snapshot()),
            icing: IcingBlock::new(IcingConfig::default()).snapshot(),
            utc: UtcTime::from_unix_seconds(0.0),
            servos: None,
            systems: None,
            bank: None,
        }
    }
}

/// Sticks that nobody touches.
const HANDS_OFF: ControlInputs = ControlInputs {
    pitch: 0.0,
    roll: 0.0,
    yaw: 0.0,
    throttle: 0.5,
};

/// Queued flight-control command forwarded onto `AviateX500Rig` at the start of the next step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum X500Command {
    /// Toggle armed state on the Aviate X500 FC.
    ToggleArm,
    /// Explicitly arm or disarm the Aviate X500 FC.
    SetArmed(bool),
    /// Command bounded NED velocity (`m/s`) and yaw rate (`rad/s`).
    VelocityNed {
        /// Velocity `[vn, ve, vd]` in `m/s`.
        vel_ned_m_s: [f32; 3],
        /// Yaw angular rate in `rad/s`.
        yaw_rate_rad_s: f32,
    },
    /// Command safe position hold at the current position.
    PositionHold,
    /// Command automated takeoff to `alt_agl_m` metres AGL.
    Takeoff {
        /// Target climb height above ground (`m`).
        alt_agl_m: f32,
    },
    /// Command controlled landing descent.
    Land,
    /// Clear any active remote command and neutralize to local control / hold.
    ClearRemote,
}

/// A free-flight plant stepped by the session together with 4D weather, Dryden turbulence, and icing.
pub struct PlantBlock {
    plant: FreeFlightPlant,
    surface: WorldSurfaceHandle,
    weather: SharedWeatherField,
    turbulence: Option<TurbulenceBlock>,
    turb_rate: RateAdapter,
    icing: IcingBlock,
    icing_rate: RateAdapter,
    utc: UtcTime,
    latest_icing: Cell<IcingEffects>,
    pending_icing_seed: Cell<Option<IcingSeed>>,
    pending_system: Cell<Option<SystemControls>>,
    pending_x500: RefCell<Vec<X500Command>>,
    pending_gimbal: Cell<Option<[f64; 4]>>,
    pending_servos: Cell<Option<(ServoDemand, TickSpan)>>,
    page_target_cycle: Cell<Option<u64>>,
    fault: RefCell<Option<AppSimError>>,
    /// The aircraft's systems, in one that a maker equips with them.
    fitted: Option<Fitted>,
    bank: Option<Box<conventional::Installation>>,
}

impl PlantBlock {
    /// Wraps `plant` flying over `surface` in calm standard weather.
    #[cfg_attr(not(test), allow(dead_code, reason = "used by plant_block unit tests"))]
    pub fn new(plant: FreeFlightPlant, surface: WorldSurfaceHandle) -> Self {
        Self::new_with_weather(
            plant,
            surface,
            SharedWeatherField::default(),
            UtcTime::from_unix_seconds(0.0),
        )
    }

    /// Wraps `plant` over `surface` coupled to `weather` starting at `start_utc`.
    pub fn new_with_weather(
        plant: FreeFlightPlant,
        surface: WorldSurfaceHandle,
        weather: SharedWeatherField,
        start_utc: UtcTime,
    ) -> Self {
        let turb_period = plant.period().max(TickSpan::from_ticks(1));
        let turbulence = TurbulenceBlock::new(TurbulenceConfig {
            period: turb_period,
            ..TurbulenceConfig::default()
        })
        .ok();
        let icing = IcingBlock::new(IcingConfig::default());
        let turb_rate = RateAdapter::new(turbulence.as_ref().map_or(turb_period, Block::period));
        let icing_rate = RateAdapter::new(icing.period());
        Self {
            plant,
            surface,
            weather,
            turbulence,
            turb_rate,
            icing,
            icing_rate,
            utc: start_utc,
            latest_icing: Cell::new(IcingEffects::NONE),
            pending_icing_seed: Cell::new(None),
            pending_system: Cell::new(None),
            pending_x500: RefCell::new(Vec::new()),
            pending_gimbal: Cell::new(None),
            pending_servos: Cell::new(None),
            page_target_cycle: Cell::new(None),
            fault: RefCell::new(None),
            fitted: None,
            bank: None,
        }
    }

    /// Sets the first controller cycle in the upcoming advance that must sample `PageFeed`.
    pub fn set_page_target_cycle(&self, cycle: u64) {
        self.page_target_cycle.set(Some(cycle));
    }

    /// The wrapped plant.
    pub const fn plant(&self) -> &FreeFlightPlant {
        &self.plant
    }

    /// Latest cumulative airframe, prop, carburetor, pitot, and windshield icing effects.
    #[must_use]
    pub fn latest_icing(&self) -> IcingEffects {
        self.latest_icing.get()
    }

    /// Pre-seeds ice accretion and sensor blockages for the start of the next physics step.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "native CLI startup presets")
    )]
    pub fn queue_icing_seed(&self, seed: IcingSeed) {
        self.pending_icing_seed.set(Some(seed));
        let seeded = IcingBlock::with_seed(IcingConfig::default(), seed).output();
        self.latest_icing.set(seeded);
    }

    /// System controls as the next step will fly them: a pending change, else the plant's.
    pub fn system_controls(&self) -> Option<SystemControls> {
        let current = self.plant.system_controls()?;
        Some(self.pending_system.get().unwrap_or(current))
    }

    /// Queues `controls` for the start of the next step (JSBSim-backed plants only).
    pub fn queue_system_controls(&self, controls: SystemControls) {
        if self.plant.system_controls().is_some() {
            self.capture_clock_tap(controls.auxiliary.buttons);
            self.pending_system.set(Some(controls));
        }
    }

    /// Queues an [`X500Command`] to be enacted on `AviateX500Rig` at the next physics step.
    pub fn queue_x500_command(&self, command: X500Command) {
        if self.plant.x500().is_some()
            && let Ok(mut queue) = self.pending_x500.try_borrow_mut()
        {
            queue.push(command);
        }
    }

    /// Queues live payload gimbal state `[pan_rad, tilt_rad, roll_rad, zoom_factor]` for
    /// synchronization onto `AviateX500Rig` at the next physics step.
    pub fn queue_gimbal_state(&self, pan_rad: f64, tilt_rad: f64, roll_rad: f64, zoom_factor: f64) {
        if self.plant.x500().is_some() {
            self.pending_gimbal
                .set(Some([pan_rad, tilt_rad, roll_rad, zoom_factor]));
        }
    }

    /// Queues what installed avionics ask of the aircraft's servos from the start of the
    /// next step on, for the `span` until they ask again.
    pub fn queue_servos(&self, asked: ServoDemand, span: TickSpan) {
        if self.plant.autopilot_c172().is_some() {
            self.pending_servos.set(Some((asked, span)));
        }
    }

    /// Hands over the typed failure behind the last refused step or restore, if any.
    pub fn take_fault(&self) -> Option<AppSimError> {
        self.fault.try_borrow_mut().ok().and_then(|mut f| f.take())
    }

    fn refuse(&mut self, err: AppSimError) -> BlockError {
        let detail = error_chain(&err);
        *self.fault.get_mut() = Some(err);
        BlockError::InputOutOfRange {
            block: BLOCK_NAME,
            input: "step",
            detail,
        }
    }

    /// Carries the X500's radio link through one step, over the ground that lies between the
    /// drone and its operator.
    fn step_datalink(&mut self) -> Result<(), BlockError> {
        let Some(rig) = self.plant.x500_mut() else {
            return Ok(());
        };
        let air = self.weather.world();
        let outcome = rig.step_datalink(RfScene {
            air: air.as_ref(),
            surface: &SceneryTerrain(&*self.surface.read()),
            utc: self.utc,
        });
        outcome.map_err(|source| self.refuse(source.into()))
    }

    /// The aircraft's state and place, the air there, and its speed through that air, m/s.
    fn air_around(&self) -> (VehicleState, Geodetic, AtmosphereSample, f64) {
        let state = self.plant.state();
        let geo = ecef_to_geodetic(state.position_ecef);
        let sample = self.weather.sample(&geo, self.utc).unwrap_or_else(|_| {
            GeoidStandardAtmosphere::new()
                .sample(&geo, self.utc)
                .unwrap_or_else(|_| AtmosphereSample {
                    temperature_k: 288.15,
                    pressure_pa: 101_325.0,
                    density_kg_m3: 1.225,
                    speed_of_sound_m_s: 340.294,
                    wind_ned_m_s: DVec3::ZERO,
                    composition: sim_atmosphere::GasComposition::earth_dry_air(),
                    weather: sim_atmosphere::WeatherState::CLEAR,
                })
        });
        let wind_ecef = LocalFrame::at(&geo).ned_to_ecef() * sample.wind_ned_m_s;
        let tas_m_s = (state.velocity_ecef - wind_ecef).length();
        (state, geo, sample, tas_m_s)
    }

    fn step_environment(&mut self, input: &ControlInputs) -> Result<(), BlockError> {
        let (state, geo, sample, tas_m_s) = self.air_around();
        let protection = self.step_systems(input, &sample, tas_m_s)?;
        let agl_m = self
            .surface
            .ellipsoidal_ground_m(&geo)
            .map_or(geo.height_m.max(0.0), |g| (geo.height_m - g).max(0.0));
        let period = self.plant.period();
        let turb_ned_m_s = self.step_turbulence(period, &state, tas_m_s, agl_m, &sample);
        let icing = self.step_icing(period, &sample, tas_m_s, input.throttle, protection);
        self.latest_icing.set(icing);
        self.plant
            .apply_weather(&sample, turb_ned_m_s, &icing)
            .map_err(|err| self.refuse(err))
    }

    fn step_turbulence(
        &mut self,
        period: TickSpan,
        state: &VehicleState,
        tas_m_s: f64,
        agl_m: f64,
        sample: &AtmosphereSample,
    ) -> DVec3 {
        let Some(turb) = self.turbulence.as_mut() else {
            return DVec3::ZERO;
        };
        let steps = self.turb_rate.steps_for(period);
        for _ in 0..steps {
            if let Err(err) = turb.step(&TurbulenceInput {
                airspeed_m_s: tas_m_s,
                altitude_agl_m: agl_m,
                weather: sample.weather,
            }) {
                error!(?err, "turbulence step failed");
            }
        }
        if sample.weather.turbulence_edr <= 0.0 {
            return DVec3::ZERO;
        }
        let gust_ecef = state.attitude * turb.output().gust_body_m_s;
        let geo = BodyEllipsoid::WGS84.fixed_to_geodetic(state.position_ecef);
        LocalFrame::at(&geo).ned_to_ecef().transpose() * gust_ecef
    }

    /// What the weather keys and the plant's own switches keep free of ice.
    fn operator_anti_ice(&self) -> AntiIceControls {
        let mut anti_ice = self.weather.anti_ice();
        if let Some(sys) = self.plant.system_controls() {
            anti_ice.pitot_heat |= sys.pitot_heat;
            anti_ice.carb_heat |= sys.carb_heat;
            anti_ice.airframe_deice |= sys.deice_active;
            anti_ice.prop_deice |= sys.deice_active;
            anti_ice.windshield_heat |= sys.deice_active;
        }
        anti_ice
    }

    /// Steps the ice. In an aircraft with systems `protection`, what they keep free of it,
    /// is all the protection there is.
    fn step_icing(
        &mut self,
        period: TickSpan,
        sample: &AtmosphereSample,
        tas_m_s: f64,
        throttle: f64,
        protection: Option<AntiIceControls>,
    ) -> IcingEffects {
        let anti_ice = protection.unwrap_or_else(|| self.operator_anti_ice());
        let steps = self.icing_rate.steps_for(period);
        for _ in 0..steps {
            if let Err(err) = self.icing.step(&IcingInput {
                sample: *sample,
                true_airspeed_m_s: tas_m_s,
                throttle_norm: throttle,
                anti_ice,
            }) {
                error!(?err, "icing step failed");
            }
        }
        self.icing.output()
    }
}

impl Block for PlantBlock {
    type Input = ControlInputs;
    type Output = VehicleState;
    type Snapshot = PlantBlockSnapshot;

    fn period(&self) -> TickSpan {
        self.plant.period()
    }

    fn step(&mut self, input: &ControlInputs) -> Result<(), BlockError> {
        if let Some(detail) = self.fault.get_mut().as_ref().map(error_chain) {
            return Err(BlockError::InputOutOfRange {
                block: BLOCK_NAME,
                input: "restore",
                detail,
            });
        }
        if let Some(seed) = self.pending_icing_seed.take() {
            self.icing.apply_seed(seed);
            self.latest_icing.set(self.icing.output());
        }
        if let Some(system) = self.pending_system.take() {
            self.plant.set_system_controls(system);
        }
        if let Some((asked, span)) = self.pending_servos.take()
            && let Some(c172) = self.plant.autopilot_c172_mut()
        {
            c172.drive_servos(&asked, span.as_seconds());
        }
        if let Some([pan, tilt, roll, zoom]) = self.pending_gimbal.take()
            && let Some(rig) = self.plant.x500_mut()
        {
            rig.set_gimbal_state(pan, tilt, roll, zoom);
        }
        self.step_datalink()?;
        if let Some(rig) = self.plant.x500_mut() {
            let queued: Vec<X500Command> = self.pending_x500.borrow_mut().drain(..).collect();
            // What the operator sends over a lost link never arrives.
            let hears = rig.hears_operator();
            for cmd in queued.into_iter().filter(|_| hears) {
                match cmd {
                    X500Command::ToggleArm => rig.set_armed(!rig.is_armed()),
                    X500Command::SetArmed(armed) => rig.set_armed(armed),
                    X500Command::VelocityNed {
                        vel_ned_m_s,
                        yaw_rate_rad_s,
                    } => rig.set_remote_velocity_ned(Some(vel_ned_m_s), yaw_rate_rad_s),
                    X500Command::PositionHold => rig.command_position_hold(),
                    X500Command::Takeoff { alt_agl_m } => rig.command_takeoff(alt_agl_m),
                    X500Command::Land => rig.command_land(),
                    X500Command::ClearRemote => rig.clear_remote_command(),
                }
            }
        }
        if let Some(cycle) = self.page_target_cycle.take() {
            self.plant.set_page_target_cycle(cycle);
        }
        self.step_environment(input)?;
        let deaf = self.plant.x500().is_some_and(|rig| !rig.hears_operator());
        let input = if deaf { &HANDS_OFF } else { input };
        match self.plant.step(*input, &self.surface) {
            Ok(()) => {
                self.utc = self.utc.advanced_by(self.plant.period().as_seconds());
                self.systems_flown();
                self.step_bank();
                let _ = DQuat::IDENTITY;
                Ok(())
            }
            Err(err) => Err(self.refuse(err)),
        }
    }

    fn output(&self) -> VehicleState {
        self.plant.state()
    }

    fn snapshot(&self) -> PlantBlockSnapshot {
        PlantBlockSnapshot {
            plant: self.plant.snapshot(),
            turbulence: self.turbulence.as_ref().map(Block::snapshot),
            icing: self.icing.snapshot(),
            utc: self.utc,
            servos: self.pending_servos.get(),
            systems: self.saved_systems(),
            bank: self.bank.clone(),
        }
    }

    fn restore(&mut self, snapshot: &PlantBlockSnapshot) {
        self.pending_system.set(None);
        self.pending_x500.get_mut().clear();
        self.pending_gimbal.set(None);
        self.pending_servos.set(snapshot.servos);
        if let Err(err) = self.plant.restore(&snapshot.plant) {
            error!(error = %err, "free-flight plant refused a snapshot; it will not step");
            *self.fault.get_mut() = Some(err);
            return;
        }
        if let (Some(turb), Some(snap)) = (self.turbulence.as_mut(), &snapshot.turbulence) {
            turb.restore(snap);
        }
        self.icing.restore(&snapshot.icing);
        self.restore_systems(snapshot.systems.as_ref());
        self.bank.clone_from(&snapshot.bank);
        self.clear_clock_tap();
        self.utc = snapshot.utc;
        self.latest_icing.set(self.icing.output());
    }
}

fn error_chain(err: &AppSimError) -> String {
    let mut text = err.to_string();
    let mut source = std::error::Error::source(err);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}
