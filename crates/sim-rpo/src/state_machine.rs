//! Autonomous rendezvous and docking (`RPO`) safety-corridor state machine,
//! Approach Ellipsoid (`AE`), Keep-Out Sphere (`KOS`), and Collision Avoidance Maneuver (`CAM`) gates.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::error::RpoError;

/// Operational phase of the autonomous rendezvous and docking state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RpoPhase {
    /// Far-field transit inside the `4000 x 2000 x 2000 m` Approach Ellipsoid (`AE`) toward `S1`.
    ApproachEllipsoidTransit,
    /// Stationkeeping hold on the `-V-bar` approach axis at `S1` prior to `KOS` entry.
    VbarHoldS1,
    /// Controlled Keep-Out Sphere (`KOS`, `200 m`) entry and mid-range closing (`S2`).
    KosEntryClosingS2,
    /// Holding closing advance to null lateral corridor overshoot or attitude/roll misalignment.
    CorridorAlignmentCorrection,
    /// Co-rotating standoff hold syncing angular rate, attitude, and lateral port offset.
    SpinRateSync,
    /// Safe zero-closure stationkeeping hold during an active sensor blackout window.
    SensorBlackoutHold,
    /// Narrow-cone (`4 deg`) final approach (`S3`) ramping down closing rate toward capture.
    FinalApproachS3,
    /// Terminal soft-capture phase (`<= 2 m`) regulating `[0.01524, 0.04572] m/s` axial contact.
    TerminalSoftCapture,
    /// All 6 contact envelope axes satisfied; latches and zero-rates propulsion.
    HardDockComplete,
    /// Post-capture rigid-stack RCS detumble damping angular rates below `0.02 deg/s`.
    PostCaptureDetumble,
    /// Collision Avoidance Maneuver (`CAM`) executing outbound escape delta-V away from `KOS`.
    AbortCam,
}

/// High-level mission mode commanding the RPO state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RpoControlMode {
    /// Autonomous progression from `AE` transit through `HardDockComplete`.
    Autonomous,
    /// Autonomous nadir `-R-bar` port-centerline approach through `HardDockComplete`.
    RbarAutonomousDock,
    /// Autonomous co-rotating approach and spin-rate sync against an uncontrolled target.
    UncontrolledSpinSyncDock,
    /// Hold station safely with zero relative velocity drift during a sensor blackout.
    SensorBlackoutHold,
    /// Hold station at the `S1` V-bar standoff range without entering final approach.
    HoldAtVbar,
    /// Ground/onboard abort override forcing immediate [`RpoPhase::AbortCam`].
    CommandedAbortCam,
}

/// Geometric safety boundaries, closing-rate schedule, plume deadband, and `CAM` triggers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpoSafetyConfig {
    /// Full `[V-bar, H-bar, R-bar]` dimensions of the Approach Ellipsoid (`m`, default `[4000, 2000, 2000]`).
    pub ae_dimensions_m: [f64; 3],
    /// Keep-Out Sphere (`KOS`) radius centered on target (`m`, default `200.0`).
    pub kos_radius_m: f64,
    /// Stationkeeping range along approach axis at `S1` (`m`, default `250.0`).
    pub vbar_hold_range_m: f64,
    /// Final approach `S3` entry range (`m`, default `40.0`).
    pub final_approach_range_m: f64,
    /// Terminal soft-capture range (`m`, default `2.0`).
    pub terminal_capture_range_m: f64,
    /// Outer `KOS` entry corridor cone half-angle (`deg`, default `10.0`).
    pub outer_corridor_half_angle_deg: f64,
    /// Inner `S3` final approach corridor cone half-angle (`deg`, default `4.0`).
    pub inner_corridor_half_angle_deg: f64,
    /// Minimum lateral corridor radius floor near the port face (`m`, default `0.06`).
    pub corridor_lateral_floor_m: f64,
    /// Far-field closing speed (`m/s`, `range > 100 m`, default `0.16`, strictly `< 0.20`).
    pub closing_rate_far_m_s: f64,
    /// Mid-range `KOS` entry closing speed (`m/s`, `40 m < range <= 100 m`, default `0.10`).
    pub closing_rate_mid_m_s: f64,
    /// Near final-approach closing speed (`m/s`, `range <= 40 m`, default `0.05`).
    pub closing_rate_near_m_s: f64,
    /// Terminal contact closing speed (`m/s`, inside `terminal_capture_range_m`, default `0.030`).
    pub closing_rate_terminal_m_s: f64,
    /// Range below which plume-impingement braking deadband activates (`m`, default `15.0`).
    pub plume_impingement_range_m: f64,
    /// Axial velocity error deadband inside plume-impingement zone (`m/s`, default `0.003`).
    pub plume_braking_deadband_m_s: f64,
    /// Maximum safe closing speed inside `KOS` beyond `plume_impingement_range_m` (`m/s`, default `0.20`).
    pub cam_max_closing_speed_far_m_s: f64,
    /// Maximum safe closing speed inside `plume_impingement_range_m` (`m/s`, default `0.12`).
    pub cam_max_closing_speed_near_m_s: f64,
    /// Cone half-angle threshold (`deg`, default `12.0`) triggering `CAM` when lateral exceeds grace.
    pub cam_max_cone_half_angle_deg: f64,
    /// Lateral offset grace (`m`, default `3.5`) before cone exceedance triggers `CAM`.
    pub cam_lateral_grace_m: f64,
    /// Target outbound escape speed during `AbortCam` (`m/s`, default `0.50`).
    pub cam_escape_speed_m_s: f64,
    /// Maximum uncontrolled target spin/tumble rate eligible for sync (`deg/s`, default `3.5`).
    pub max_sync_target_rate_deg_s: f64,
    /// Co-rotating standoff range during `SpinRateSync` (`m`, default `8.0`).
    pub spin_sync_standoff_m: f64,
    /// Angular rate sync tolerance (`deg/s`, default `0.12`).
    pub spin_sync_rate_tol_deg_s: f64,
    /// Attitude/roll alignment tolerance to exit `SpinRateSync` (`deg`, default `1.5`).
    pub spin_sync_att_tol_deg: f64,
    /// Lateral port offset tolerance to exit `SpinRateSync` (`m`, default `0.25`).
    pub spin_sync_lat_tol_m: f64,
}

impl Default for RpoSafetyConfig {
    fn default() -> Self {
        Self {
            ae_dimensions_m: [4_000.0, 2_000.0, 2_000.0],
            kos_radius_m: 200.0,
            vbar_hold_range_m: 250.0,
            final_approach_range_m: 40.0,
            terminal_capture_range_m: 2.0,
            outer_corridor_half_angle_deg: 10.0,
            inner_corridor_half_angle_deg: 4.0,
            corridor_lateral_floor_m: 0.06,
            closing_rate_far_m_s: 0.16,
            closing_rate_mid_m_s: 0.10,
            closing_rate_near_m_s: 0.05,
            closing_rate_terminal_m_s: 0.030,
            plume_impingement_range_m: 15.0,
            plume_braking_deadband_m_s: 0.003,
            cam_max_closing_speed_far_m_s: 0.20,
            cam_max_closing_speed_near_m_s: 0.12,
            cam_max_cone_half_angle_deg: 12.0,
            cam_lateral_grace_m: 3.5,
            cam_escape_speed_m_s: 0.50,
            max_sync_target_rate_deg_s: 3.5,
            spin_sync_standoff_m: 8.0,
            spin_sync_rate_tol_deg_s: 0.12,
            spin_sync_att_tol_deg: 1.5,
            spin_sync_lat_tol_m: 0.25,
        }
    }
}

impl RpoSafetyConfig {
    /// Validates that all safety boundaries and schedules are finite and positive.
    pub fn validate(&self) -> Result<(), RpoError> {
        let [ax, ay, az] = self.ae_dimensions_m;
        if !ax.is_finite()
            || !ay.is_finite()
            || !az.is_finite()
            || ax <= 0.0
            || ay <= 0.0
            || az <= 0.0
        {
            return Err(RpoError::InvalidSafetyConfig {
                detail: "AE dimensions must be finite and positive".to_owned(),
            });
        }
        if !self.kos_radius_m.is_finite()
            || self.kos_radius_m <= 0.0
            || !self.final_approach_range_m.is_finite()
            || self.final_approach_range_m <= self.terminal_capture_range_m
            || self.terminal_capture_range_m <= 0.0
        {
            return Err(RpoError::InvalidSafetyConfig {
                detail: "KOS/S3/terminal range ordering is invalid".to_owned(),
            });
        }
        let speeds = [
            self.closing_rate_far_m_s,
            self.closing_rate_mid_m_s,
            self.closing_rate_near_m_s,
            self.closing_rate_terminal_m_s,
            self.cam_max_closing_speed_far_m_s,
            self.cam_max_closing_speed_near_m_s,
            self.cam_escape_speed_m_s,
        ];
        if speeds.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err(RpoError::InvalidSafetyConfig {
                detail: "closing or CAM escape speed must be finite and positive".to_owned(),
            });
        }
        if self.closing_rate_far_m_s >= 0.20
            || self.closing_rate_mid_m_s >= 0.20
            || self.closing_rate_near_m_s >= 0.20
            || self.closing_rate_terminal_m_s >= 0.20
            || self.cam_max_closing_speed_far_m_s > 0.20
            || self.cam_max_closing_speed_near_m_s > self.cam_max_closing_speed_far_m_s
        {
            return Err(RpoError::InvalidSafetyConfig {
                detail: "approach closing rates must be < 0.20 m/s and CAM ceiling <= 0.20 m/s"
                    .to_owned(),
            });
        }
        let sync_params = [
            self.max_sync_target_rate_deg_s,
            self.spin_sync_standoff_m,
            self.spin_sync_rate_tol_deg_s,
            self.spin_sync_att_tol_deg,
            self.spin_sync_lat_tol_m,
        ];
        if sync_params.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err(RpoError::InvalidSafetyConfig {
                detail: "spin-sync safety tolerances must be finite and positive".to_owned(),
            });
        }
        Ok(())
    }

    /// Returns `true` when `pos_lvlh_m` lies inside the `AE` ellipsoid.
    #[must_use]
    pub fn is_inside_approach_ellipsoid(&self, pos_lvlh_m: DVec3) -> bool {
        let [dx, dy, dz] = self.ae_dimensions_m;
        let rx = 0.5 * dx.max(1.0);
        let ry = 0.5 * dy.max(1.0);
        let rz = 0.5 * dz.max(1.0);
        let q = (pos_lvlh_m.x / rx) * (pos_lvlh_m.x / rx)
            + (pos_lvlh_m.y / ry) * (pos_lvlh_m.y / ry)
            + (pos_lvlh_m.z / rz) * (pos_lvlh_m.z / rz);
        q <= 1.0
    }

    /// Returns the piecewise scheduled target closing speed (`m/s`) at `axial_range_m`.
    #[must_use]
    pub fn scheduled_closing_speed_m_s(&self, axial_range_m: f64) -> f64 {
        let r = axial_range_m.max(0.0);
        let raw = if r <= self.terminal_capture_range_m {
            self.closing_rate_terminal_m_s
        } else if r <= self.final_approach_range_m {
            let span = (self.final_approach_range_m - self.terminal_capture_range_m).max(1.0);
            let frac = ((r - self.terminal_capture_range_m) / span).clamp(0.0, 1.0);
            self.closing_rate_terminal_m_s
                + frac * (self.closing_rate_near_m_s - self.closing_rate_terminal_m_s)
        } else if r <= 100.0 {
            self.closing_rate_mid_m_s
        } else {
            self.closing_rate_far_m_s
        };
        raw.min(0.195)
    }

    /// Returns the active corridor cone half-angle limit (`deg`) at `axial_range_m`.
    #[must_use]
    pub fn corridor_cone_limit_deg(&self, axial_range_m: f64) -> f64 {
        if axial_range_m <= self.final_approach_range_m {
            self.inner_corridor_half_angle_deg
        } else {
            self.outer_corridor_half_angle_deg
        }
    }
}

/// Snapshot of geometric/kinematic metrics evaluated by the RPO state machine.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PhaseTransitionInput {
    pub(crate) current_phase: RpoPhase,
    pub(crate) mode: RpoControlMode,
    pub(crate) axial_range_m: f64,
    pub(crate) lateral_offset_m: f64,
    pub(crate) corridor_angle_deg: f64,
    pub(crate) closing_speed_m_s: f64,
    pub(crate) attitude_error_deg: f64,
    pub(crate) roll_error_deg: f64,
    pub(crate) target_spin_rate_deg_s: f64,
    pub(crate) rate_sync_error_deg_s: f64,
    pub(crate) contact_passed: bool,
}

/// Evaluates deterministic next-phase transition and whether a `CAM` anomaly occurred.
#[must_use]
pub(crate) fn evaluate_phase_transition(
    input: &PhaseTransitionInput,
    cfg: &RpoSafetyConfig,
) -> (RpoPhase, bool) {
    if input.mode == RpoControlMode::CommandedAbortCam || input.current_phase == RpoPhase::AbortCam
    {
        return (RpoPhase::AbortCam, true);
    }
    if matches!(
        input.current_phase,
        RpoPhase::HardDockComplete | RpoPhase::PostCaptureDetumble
    ) {
        return (input.current_phase, false);
    }
    if input.contact_passed {
        return (RpoPhase::HardDockComplete, false);
    }
    if input.mode == RpoControlMode::UncontrolledSpinSyncDock
        && input.target_spin_rate_deg_s > cfg.max_sync_target_rate_deg_s
    {
        return (RpoPhase::AbortCam, true);
    }
    if input.mode == RpoControlMode::SensorBlackoutHold {
        return evaluate_blackout_hold(input, cfg);
    }
    if kos_safety_violated(input, cfg, true) {
        return (RpoPhase::AbortCam, true);
    }

    let range = input.axial_range_m;
    if input.mode == RpoControlMode::HoldAtVbar {
        let phase = if range > cfg.vbar_hold_range_m + 15.0 {
            RpoPhase::ApproachEllipsoidTransit
        } else {
            RpoPhase::VbarHoldS1
        };
        return (phase, false);
    }
    if range > cfg.kos_radius_m + 10.0 {
        let phase = if range > cfg.vbar_hold_range_m + 10.0 {
            RpoPhase::ApproachEllipsoidTransit
        } else {
            RpoPhase::VbarHoldS1
        };
        return (phase, false);
    }
    if input.mode == RpoControlMode::UncontrolledSpinSyncDock && needs_spin_rate_sync(input, cfg) {
        return (RpoPhase::SpinRateSync, false);
    }
    if needs_corridor_correction(input, cfg) {
        return (RpoPhase::CorridorAlignmentCorrection, false);
    }

    let phase = if range <= cfg.terminal_capture_range_m {
        RpoPhase::TerminalSoftCapture
    } else if range <= cfg.final_approach_range_m {
        RpoPhase::FinalApproachS3
    } else {
        RpoPhase::KosEntryClosingS2
    };
    (phase, false)
}

fn evaluate_blackout_hold(input: &PhaseTransitionInput, cfg: &RpoSafetyConfig) -> (RpoPhase, bool) {
    if kos_safety_violated(input, cfg, false) {
        (RpoPhase::AbortCam, true)
    } else {
        (RpoPhase::SensorBlackoutHold, false)
    }
}

fn kos_safety_violated(
    input: &PhaseTransitionInput,
    cfg: &RpoSafetyConfig,
    check_cone: bool,
) -> bool {
    let range = input.axial_range_m;
    if range > cfg.kos_radius_m {
        return false;
    }
    let speed_limit = if range <= cfg.plume_impingement_range_m {
        cfg.cam_max_closing_speed_near_m_s
    } else {
        cfg.cam_max_closing_speed_far_m_s
    };
    let speed_exceeded = input.closing_speed_m_s >= speed_limit;
    let cone_exceeded = check_cone
        && input.lateral_offset_m > cfg.cam_lateral_grace_m
        && input.corridor_angle_deg > cfg.cam_max_cone_half_angle_deg;
    let port_overshoot = range < -0.10;
    speed_exceeded || cone_exceeded || port_overshoot
}

fn needs_spin_rate_sync(input: &PhaseTransitionInput, cfg: &RpoSafetyConfig) -> bool {
    let range = input.axial_range_m;
    if range > cfg.spin_sync_standoff_m + 5.0 || range <= 1.2 {
        return false;
    }
    let att = libm::hypot(input.attitude_error_deg, input.roll_error_deg);
    if input.current_phase == RpoPhase::SpinRateSync {
        input.rate_sync_error_deg_s > 0.5 * cfg.spin_sync_rate_tol_deg_s
            || att > 0.7 * cfg.spin_sync_att_tol_deg
            || input.lateral_offset_m > 0.7 * cfg.spin_sync_lat_tol_m
    } else {
        input.rate_sync_error_deg_s > cfg.spin_sync_rate_tol_deg_s
            || att > cfg.spin_sync_att_tol_deg
            || input.lateral_offset_m > cfg.spin_sync_lat_tol_m
    }
}

fn needs_corridor_correction(input: &PhaseTransitionInput, cfg: &RpoSafetyConfig) -> bool {
    let range = input.axial_range_m;
    let cone_deg = cfg.corridor_cone_limit_deg(range);
    let max_lat_enter = cfg
        .corridor_lateral_floor_m
        .max(range.max(0.0) * libm::tan(cone_deg.to_radians()));
    let max_lat_exit = 0.65 * max_lat_enter;
    let total_att = libm::hypot(input.attitude_error_deg, input.roll_error_deg);

    if input.current_phase == RpoPhase::CorridorAlignmentCorrection {
        input.lateral_offset_m > max_lat_exit || total_att > 2.5
    } else {
        input.lateral_offset_m > max_lat_enter || total_att > 5.0
    }
}
