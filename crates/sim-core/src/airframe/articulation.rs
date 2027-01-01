use std::f64::consts::{PI, TAU};

use super::{AirframeLights, CockpitControls, DEFAULT_BLADE_ANGLE_DEG, PropellerShaft};
use crate::instrument_panel::{EngineGauges, InstrumentNeedles, MAX_ENGINES};
use crate::{ControlInputs, VehicleState};

/// Maximum airframe doors whose opening state an airframe reports.
pub const MAX_DOORS: usize = 8;

/// Optical appearance of a spinning aircraft propeller for a given camera exposure time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PropellerVisualState {
    /// Instantaneous hub rotation angle around body `+X` (radians in `[0, 2π)`).
    pub phase_rad: f32,
    /// Blade pitch angle relative to the plane of rotation (degrees).
    pub blade_angle_deg: f32,
    /// Opacity `[0, 1]` of the discrete solid 3D blades (`1.0` stopped/cranking, `0.0` at cruise RPM).
    pub blade_opacity: f32,
    /// Peak opacity `[0, 1]` of the motion-blurred translucent propeller disc (`0.0` stopped).
    pub disc_opacity: f32,
    /// Azimuthal sector swept by one blade during `shutter_exposure_s` (radians).
    pub shutter_blur_angle_rad: f32,
    /// Number of propeller blades (`2` on Cessna 172 McCauley fixed-pitch prop).
    pub blade_count: u32,
}

/// Complete engine, propeller, control-surface, and landing-gear articulation state of an airframe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirframeArticulation {
    /// Whether the primary engine is running under its own combustion.
    pub engine_running: bool,
    /// Whether the electric starter motor is engaged.
    pub starter_engaged: bool,
    /// Crankshaft speed in revolutions per minute.
    pub engine_rpm: f64,
    /// Propeller shaft speed in revolutions per minute.
    pub propeller_rpm: f64,
    /// Direction of propeller rotation viewed from the cockpit (`+1.0` clockwise, `-1.0` CCW).
    pub propeller_sense: f64,
    /// Propeller blade geometric pitch at the reference station (degrees).
    pub propeller_blade_angle_deg: f64,
    /// Deterministically integrated propeller shaft angle in `[0, 2π)` radians.
    pub propeller_phase_rad: f64,
    /// The starboard/right propeller of a twin (mirrors the first on a single).
    pub propeller_right: PropellerShaft,
    /// Additional propeller shafts `[engine_2, engine_3]` on 3- and 4-engine aircraft.
    pub propeller_extra: [PropellerShaft; 2],
    /// Whether each propeller is feathered edge-on into the airstream `[left, right]`.
    pub propeller_feathered: [bool; 2],
    /// Feathering flags `[engine_2, engine_3]` on 3- and 4-engine aircraft.
    pub propeller_feathered_extra: [bool; 2],
    /// Left and right hydraulic coolant-radiator exit flap openings `[left, right]` in `0..=1`.
    pub coolant_flap_norm: [f64; 2],
    /// Left and right electric oil-cooler shutter openings `[left, right]` in `0..=1`.
    pub oil_shutter_norm: [f64; 2],
    /// Three-axis aerodynamic trim tab deflections `[aileron_trim, elevator_trim, rudder_trim]` in radians.
    pub trim_tab_rad: [f64; 3],
    /// Optional measured pitch trim wheel rotation in radians, positive about aircraft right.
    /// This is the spindle reading, before any slack in the cables.
    pub pitch_trim_wheel_rad: Option<f64>,
    /// Optional pitch trim pointer, -1 at NOSE UP and +1 at NOSE DOWN.
    pub pitch_trim_indicator_norm: Option<f64>,
    /// Net propeller axial thrust in newtons.
    pub propeller_thrust_n: f64,
    /// Each engine's and fuel tank's readings, as the cockpit gauges sense them.
    pub gauges: EngineGauges,
    /// Instrument panel needles, drawn on airframes that model their panel.
    pub instrument_needles: InstrumentNeedles,
    /// Elastic engine-mount angular deflection `[roll, pitch, yaw]` in body radians.
    pub engine_vibration_rad: [f64; 3],
    /// Deployed trailing-edge flap deflection in degrees (`0..=40`).
    pub flap_deg: f64,
    /// Independent left and right trailing-edge angles, in degrees, when the
    /// fitted transmission reports them. The aerodynamic model may use a mean.
    pub flap_panel_deg: Option<[f64; 2]>,
    /// Angle at the mechanical follow-up indicator in degrees, when supplied.
    pub flap_indicator_deg: Option<f64>,
    /// Left aileron hinge deflection in radians.
    pub left_aileron_rad: f64,
    /// Right aileron hinge deflection in radians.
    pub right_aileron_rad: f64,
    /// Elevator hinge deflection in radians.
    pub elevator_rad: f64,
    /// Rudder hinge deflection in radians.
    pub rudder_rad: f64,
    /// Steerable nosewheel yaw deflection in radians.
    pub nosewheel_steer_rad: f64,
    /// Weight-on-wheels flags `[nose, left_main, right_main]`.
    pub gear_wow: [bool; 3],
    /// Normalized landing-gear deployment (`1.0` fully extended, `0.0` fully retracted).
    pub gear_pos_norm: f64,
    /// Optional per-leg landing-gear extension `[nose, left_main, right_main]` in `0..=1`.
    /// When `None`, every leg follows [`Self::gear_pos_norm`].
    pub gear_leg_pos_norm: Option<[f64; 3]>,
    /// BOGEY compression `[nose, left_main, right_main]` in metres. On the
    /// 172S this includes tyre deflection as well as suspension travel.
    pub gear_compression_m: [f64; 3],
    /// Integrated rolling wheel angles `[nose, left_main, right_main]` in `[0, 2π)` radians.
    pub wheel_phase_rad: [f64; 3],
    /// Speed-brake / spoiler deployment, `0.0` stowed to `1.0` fully deployed.
    pub speed_brake_norm: f64,
    /// Movable horizontal stabilizer (tailplane) incidence angle in radians.
    pub tailplane_rad: f64,
    /// Thrust-reverser deployment per engine `[0..4]`, `0.0` stowed to `1.0` deployed.
    pub reverser_norm: [f64; MAX_ENGINES],
    /// Deterministically integrated turbine fan rotation phase per engine `[0..4]` in `[0, 2π)` radians.
    pub fan_phase_rad: [f64; MAX_ENGINES],
    /// Normalized door openings `[0..8]`, `0.0` shut to `1.0` fully open.
    pub doors_norm: [f64; MAX_DOORS],
    /// The anti-collision beacon and landing light.
    pub lights: AirframeLights,
    /// Discrete cockpit controls and independently supplied lamps.
    pub electrical: super::ElectricalPose,
    /// Current gross mass including remaining fuel and payload in kilograms (`0.0` if unknown).
    pub gross_mass_kg: f64,
    /// Where the pilot has set the cockpit's controls.
    pub cockpit: CockpitControls,
    /// Stabilized payload gimbal pan angle relative to the airframe nose (`+` right, radians).
    pub gimbal_pan_rad: f64,
    /// Stabilized payload gimbal tilt angle (`+` up, radians).
    pub gimbal_tilt_rad: f64,
    /// Stabilized payload gimbal roll angle (`+` right-wing down, radians).
    pub gimbal_roll_rad: f64,
    /// Optical payload zoom magnification factor (`>= 1.0`, default `1.0`).
    pub gimbal_zoom_factor: f64,
}

impl Default for AirframeArticulation {
    fn default() -> Self {
        Self {
            engine_running: false,
            starter_engaged: false,
            engine_rpm: 0.0,
            propeller_rpm: 0.0,
            propeller_sense: 1.0,
            propeller_blade_angle_deg: DEFAULT_BLADE_ANGLE_DEG,
            propeller_phase_rad: 0.0,
            propeller_right: PropellerShaft::default(),
            propeller_extra: [PropellerShaft::default(); 2],
            propeller_feathered: [false; 2],
            propeller_feathered_extra: [false; 2],
            coolant_flap_norm: [0.20; 2],
            oil_shutter_norm: [0.20; 2],
            trim_tab_rad: [0.0; 3],
            pitch_trim_wheel_rad: None,
            pitch_trim_indicator_norm: None,
            propeller_thrust_n: 0.0,
            gauges: EngineGauges::default(),
            instrument_needles: InstrumentNeedles::default(),
            engine_vibration_rad: [0.0; 3],
            flap_deg: 0.0,
            flap_panel_deg: None,
            flap_indicator_deg: None,
            left_aileron_rad: 0.0,
            right_aileron_rad: 0.0,
            elevator_rad: 0.0,
            rudder_rad: 0.0,
            nosewheel_steer_rad: 0.0,
            gear_wow: [false; 3],
            gear_pos_norm: 1.0,
            gear_leg_pos_norm: None,
            gear_compression_m: [0.0; 3],
            wheel_phase_rad: [0.0; 3],
            speed_brake_norm: 0.0,
            tailplane_rad: 0.0,
            reverser_norm: [0.0; MAX_ENGINES],
            fan_phase_rad: [0.0; MAX_ENGINES],
            doors_norm: [0.0; MAX_DOORS],
            lights: AirframeLights::default(),
            electrical: super::ElectricalPose::default(),
            gross_mass_kg: 0.0,
            cockpit: CockpitControls::default(),
            gimbal_pan_rad: 0.0,
            gimbal_tilt_rad: 0.0,
            gimbal_roll_rad: 0.0,
            gimbal_zoom_factor: 1.0,
        }
    }
}

/// Shaft speed from which a propeller is drawn as a blur, revolutions per minute: a blade then
/// sweeps some thirty degrees, twice its own width, within one displayed frame.
const BLUR_RPM: f64 = 330.0;

impl AirframeArticulation {
    /// Computes the optical blade vs. blurred-disc state for the primary (or port) propeller.
    #[must_use]
    pub fn propeller_visual(&self, shutter_exposure_s: f64) -> PropellerVisualState {
        self.propeller_visual_for_engine(0, shutter_exposure_s)
    }

    /// Extension of landing-gear leg `leg` (`0` nose, `1` left main, `2` right main),
    /// falling back to [`Self::gear_pos_norm`] when per-leg positions are absent.
    #[must_use]
    pub fn gear_leg_pos(&self, leg: usize) -> f64 {
        self.gear_leg_pos_norm
            .and_then(|legs| legs.get(leg).copied())
            .unwrap_or(self.gear_pos_norm)
    }

    /// Thrust-reverser deployment for `engine` (`0..4`), `0.0` beyond capacity.
    #[must_use]
    pub fn reverser_for(&self, engine: usize) -> f64 {
        self.reverser_norm.get(engine).copied().unwrap_or(0.0)
    }

    /// Integrated turbine fan rotation phase for `engine` (`0..4`) in radians, `0.0` beyond capacity.
    #[must_use]
    pub fn fan_phase_for(&self, engine: usize) -> f64 {
        self.fan_phase_rad.get(engine).copied().unwrap_or(0.0)
    }

    /// Normalized opening of airframe door `index` (`0..8`), `0.0` beyond capacity.
    #[must_use]
    pub fn door(&self, index: usize) -> f64 {
        self.doors_norm.get(index).copied().unwrap_or(0.0)
    }

    /// Propeller shaft state for `engine_index` (`0..4`), falling back to engine `0`.
    #[must_use]
    pub fn propeller_shaft(&self, engine_index: usize) -> PropellerShaft {
        let [s2, s3] = self.propeller_extra;
        match engine_index {
            1 => self.propeller_right,
            2 => s2,
            3 => s3,
            _ => PropellerShaft {
                rpm: self.propeller_rpm,
                sense: self.propeller_sense,
                blade_angle_deg: self.propeller_blade_angle_deg,
                phase_rad: self.propeller_phase_rad,
            },
        }
    }

    /// Whether `engine_index` (`0..4`) is fully feathered, `false` beyond capacity.
    #[must_use]
    pub fn propeller_is_feathered(&self, engine_index: usize) -> bool {
        let [f0, f1] = self.propeller_feathered;
        let [f2, f3] = self.propeller_feathered_extra;
        match engine_index {
            0 => f0,
            1 => f1,
            2 => f2,
            3 => f3,
            _ => false,
        }
    }

    /// Computes the optical blade vs. blurred-disc state for `engine_index` (`0..4`),
    /// handling stopped, running, and full-feathered states.
    #[must_use]
    pub fn propeller_visual_for_engine(
        &self,
        engine_index: usize,
        shutter_exposure_s: f64,
    ) -> PropellerVisualState {
        let shaft = self.propeller_shaft(engine_index);
        let feathered = self.propeller_is_feathered(engine_index);
        if feathered {
            return PropellerVisualState {
                phase_rad: shaft.phase_rad.rem_euclid(TAU) as f32,
                blade_angle_deg: shaft.blade_angle_deg as f32,
                blade_opacity: 1.0,
                disc_opacity: 0.0,
                shutter_blur_angle_rad: 0.06,
                blade_count: 3,
            };
        }
        let abs_rpm = shaft.rpm.abs();
        // Blades are solid metal: below this speed they are drawn as such, above it as the
        // blur they leave while the shutter is open. Fading one into the other would draw
        // them as glass, and turboprops idle on the ground at such speeds.
        let blurred = abs_rpm >= BLUR_RPM;
        let blur = ((abs_rpm * TAU / 60.0) * shutter_exposure_s.clamp(1.0 / 2_000.0, 1.0 / 24.0))
            .clamp(0.06, PI);
        PropellerVisualState {
            phase_rad: shaft.phase_rad.rem_euclid(TAU) as f32,
            blade_angle_deg: shaft.blade_angle_deg as f32,
            blade_opacity: if blurred { 0.0 } else { 1.0 },
            disc_opacity: if blurred { 0.34 } else { 0.0 },
            shutter_blur_angle_rad: blur as f32,
            blade_count: 2,
        }
    }

    /// Synthesizes physically consistent articulation for kinematic (non-JSBSim) flight profiles.
    #[must_use]
    pub fn from_kinematic(state: &VehicleState, controls: ControlInputs, elapsed_s: f64) -> Self {
        let speed_mps = state.velocity_ecef.length();
        let throttle = if controls.throttle.is_finite() {
            controls.throttle.clamp(0.0, 1.0)
        } else {
            0.65
        };
        let rpm = if speed_mps > 1.0 || throttle > 0.05 {
            750.0 + throttle * 1_850.0
        } else {
            0.0
        };
        let prop_phase = ((rpm * TAU / 60.0) * elapsed_s.max(0.0)).rem_euclid(TAU);
        let beacon_phase = (elapsed_s.max(0.0) * 1.2 * TAU).rem_euclid(TAU);
        let aileron = controls.roll.clamp(-1.0, 1.0) * 0.34;
        Self {
            engine_running: rpm > 100.0,
            propeller_rpm: rpm,
            engine_rpm: rpm,
            propeller_sense: -1.0,
            propeller_phase_rad: prop_phase,
            propeller_right: PropellerShaft {
                rpm,
                sense: 1.0,
                phase_rad: (TAU - prop_phase).rem_euclid(TAU),
                ..PropellerShaft::default()
            },
            propeller_extra: [
                PropellerShaft {
                    rpm,
                    sense: 1.0,
                    phase_rad: prop_phase,
                    ..PropellerShaft::default()
                },
                PropellerShaft {
                    rpm,
                    sense: 1.0,
                    phase_rad: prop_phase,
                    ..PropellerShaft::default()
                },
            ],
            propeller_thrust_n: throttle * 1_650.0,
            gauges: kinematic_gauges(rpm, 2.0 + throttle * 7.5),
            left_aileron_rad: aileron,
            right_aileron_rad: -aileron,
            elevator_rad: -controls.pitch.clamp(-1.0, 1.0) * 0.42,
            rudder_rad: -controls.yaw.clamp(-1.0, 1.0) * 0.28,
            lights: AirframeLights {
                beacon_phase_rad: beacon_phase,
                beacon_flash_norm: beacon_pulse(beacon_phase, rpm > 100.0),
                landing_light_norm: f64::from(u8::from(rpm > 100.0)),
            },
            cockpit: CockpitControls {
                pitch_norm: controls.clamped().pitch,
                roll_norm: controls.clamped().roll,
                yaw_norm: controls.clamped().yaw,
                throttle_norm: [throttle; 2],
                throttle_extra: [throttle; 2],
                ..CockpitControls::default()
            },
            ..Self::default()
        }
    }
}

/// Gauges of a kinematic profile's single engine turning at `rpm`.
fn kinematic_gauges(rpm: f64, fuel_flow_gph: f64) -> EngineGauges {
    let engine = crate::instrument_panel::EngineReadout {
        running: rpm > 100.0,
        rpm,
        fuel_flow_gph,
        ..Default::default()
    };
    EngineGauges {
        engines: [
            engine,
            crate::instrument_panel::EngineReadout {
                fuel_flow_gph: 0.0,
                ..engine
            },
            crate::instrument_panel::EngineReadout::default(),
            crate::instrument_panel::EngineReadout::default(),
        ],
        ..EngineGauges::default()
    }
}

/// Brightness of the rotating beacon at `phase_rad`, dark without power.
pub(crate) fn beacon_pulse(phase_rad: f64, powered: bool) -> f64 {
    if !powered {
        return 0.0;
    }
    (0.12 + 0.88 * (phase_rad.cos() * 0.5 + 0.5).powi(8)).clamp(0.0, 1.0)
}
