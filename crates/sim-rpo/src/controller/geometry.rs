//! Controller configuration, telemetry output, and relative geometry helpers.

use glam::{DMat3, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use sim_orbital::{
    ContinuousPlantState, TdbEpoch, propagate_kepler_universal, quat_normalize_portable,
    quat_rotate_vec_portable,
};

use crate::{
    error::RpoError,
    lvlh::icrf_to_lvlh_relative,
    ports::{DockingPortMount, PortContactCheck},
    state_machine::{RpoControlMode, RpoPhase, RpoSafetyConfig},
};

const EARTH_DEFAULT_MU_M3_S2: f64 = 3.986_004_418e14;
const DEFAULT_RCS_EXHAUST_VEL_M_S: f64 = 3_000.0;

/// Target reference orbit and attitude state used when [`super::RpoDockingController`] runs as
/// a continuous [`sim_orbital::ContinuousControlLaw`] inside `DOP853`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TargetOrbitReference {
    /// Reference epoch matching `initial_state`.
    pub epoch0: TdbEpoch,
    /// Target state at `epoch0`.
    pub initial_state: ContinuousPlantState,
    /// Central-body gravitational parameter $\mu$ ($\text{m}^3/\text{s}^2$).
    pub mu_m3_s2: f64,
}

impl TargetOrbitReference {
    /// Propagates the target reference analytically to `epoch`.
    #[must_use]
    pub fn state_at(&self, epoch: TdbEpoch) -> ContinuousPlantState {
        let dt_s = epoch.signed_offset_seconds_from(self.epoch0);
        let (pos, vel) = propagate_kepler_universal(
            self.initial_state.pos_rel_icrf_m,
            self.initial_state.vel_rel_icrf_m_s,
            dt_s,
            self.mu_m3_s2,
        );
        let q0 = quat_normalize_portable(self.initial_state.q_body_to_icrf);
        let w = self.initial_state.omega_body_rad_s;
        let w_norm = libm::sqrt(w.length_squared());
        let q_next = if w_norm > 1.0e-12 && dt_s.abs() > 0.0 {
            let axis = w / w_norm;
            let (s, c) = libm::sincos(0.5 * w_norm * dt_s);
            let dq = DQuat::from_xyzw(axis.x * s, axis.y * s, axis.z * s, c);
            quat_normalize_portable(q0 * dq)
        } else {
            q0
        };
        ContinuousPlantState {
            pos_rel_icrf_m: pos,
            vel_rel_icrf_m_s: vel,
            q_body_to_icrf: q_next,
            ..self.initial_state
        }
    }
}

/// Telemetry emitted at every discrete RPO step or continuous evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpoStepTelemetry {
    /// Active RPO state-machine phase.
    pub phase: RpoPhase,
    /// Active command mode.
    pub mode: RpoControlMode,
    /// Chaser CG relative position in rotating `LVLH` `[+V-bar, +H-bar, -R-bar (zenith)]` (`m`).
    pub pos_lvlh_m: [f64; 3],
    /// Port centerline axial range along target outward normal (`m`).
    pub axial_range_m: f64,
    /// Lateral port-plane offset from corridor centerline (`m`).
    pub lateral_offset_m: f64,
    /// Corridor cone half-angle error (`deg`).
    pub corridor_angle_error_deg: f64,
    /// Active corridor cone half-angle limit (`deg`).
    pub corridor_cone_limit_deg: f64,
    /// Measured port closing speed (`m/s`, positive = closing).
    pub closing_speed_m_s: f64,
    /// Scheduled target closing speed (`m/s`).
    pub target_closing_speed_m_s: f64,
    /// Pitch/yaw axis pointing error (`deg`).
    pub attitude_error_deg: f64,
    /// Clocking roll error about docking axis (`deg`, signed).
    pub roll_error_deg: f64,
    /// Commanded RCS translational force in chaser body frame (`N`).
    pub rcs_force_body_n: [f64; 3],
    /// Commanded reaction-wheel torque in chaser body frame (`N*m`).
    pub rw_torque_body_nm: [f64; 3],
    /// Normalized jet cluster throttle intensities `[+X, -X, +Y, -Y, +Z, -Z]` in `[0, 1]`.
    pub jet_cluster_intensities: [f64; 6],
    /// Bitmask of firing jet clusters (bits `0..=5` for `+X, -X, +Y, -Y, +Z, -Z`).
    pub jet_cluster_mask: u8,
    /// `true` when plume-impingement braking deadband suppressed axial chatter near target.
    pub plume_deadband_active: bool,
    /// `true` if `AbortCam` has been triggered.
    pub cam_triggered: bool,
    /// Contact envelope check once within terminal capture range (`None` outside `1 m`).
    pub contact_check: Option<PortContactCheck>,
}

/// Output of [`super::RpoDockingController::evaluate_rpo_step`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RpoStepOutput {
    /// Updated phase after evaluating transitions and safety gates.
    pub next_phase: RpoPhase,
    /// Continuous plant wrench ready for `sim_orbital` / rigid-body propagation.
    pub wrench: sim_orbital::PlantStageWrench,
    /// Full guidance, corridor, actuator, and contact telemetry.
    pub telemetry: RpoStepTelemetry,
}

/// Actuator limits and tuning gains for [`super::RpoDockingController`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpoActuatorConfig {
    /// Per-axis maximum RCS translational force (`N`).
    pub max_rcs_force_n: f64,
    /// Reaction-wheel maximum torque norm (`N*m`).
    pub max_rw_torque_nm: f64,
    /// RCS effective exhaust velocity $I_{\text{sp}} g_0$ (`m/s`).
    pub rcs_exhaust_vel_m_s: f64,
    /// Gravitational parameter $\mu$ for tidal gravity-gradient feed-forward (`m^3/s^2`).
    pub mu_m3_s2: f64,
    /// Maximum commanded attitude slew rate (`rad/s`).
    pub max_slew_rate_rad_s: f64,
}

impl Default for RpoActuatorConfig {
    fn default() -> Self {
        Self {
            max_rcs_force_n: 400.0,
            max_rw_torque_nm: 500.0,
            rcs_exhaust_vel_m_s: DEFAULT_RCS_EXHAUST_VEL_M_S,
            mu_m3_s2: EARTH_DEFAULT_MU_M3_S2,
            max_slew_rate_rad_s: 0.06,
        }
    }
}

pub(super) struct RelativeGeometry {
    pub(super) pos_lvlh_m: DVec3,
    pub(super) axial_range_m: f64,
    pub(super) lateral_offset_m: f64,
    pub(super) corridor_angle_deg: f64,
    pub(super) closing_speed_m_s: f64,
    pub(super) v_rel_ax_m_s: f64,
    pub(super) v_rel_lat_icrf_m_s: DVec3,
    pub(super) d_lat_icrf_m: DVec3,
    pub(super) target_outward_icrf: DVec3,
    pub(super) target_clocking_icrf: DVec3,
}

pub(super) fn compute_relative_geometry(
    chaser_state: &ContinuousPlantState,
    chaser_mount: &DockingPortMount,
    target_state: &ContinuousPlantState,
    target_mount: &DockingPortMount,
    contact: &PortContactCheck,
) -> Result<RelativeGeometry, RpoError> {
    let lvlh = icrf_to_lvlh_relative(
        target_state.pos_rel_icrf_m,
        target_state.vel_rel_icrf_m_s,
        chaser_state.pos_rel_icrf_m,
        chaser_state.vel_rel_icrf_m_s,
    )?;
    let qc = quat_normalize_portable(chaser_state.q_body_to_icrf);
    let qt = quat_normalize_portable(target_state.q_body_to_icrf);
    let pc = chaser_state.pos_rel_icrf_m + quat_rotate_vec_portable(qc, chaser_mount.pos_body_m);
    let pt = target_state.pos_rel_icrf_m + quat_rotate_vec_portable(qt, target_mount.pos_body_m);
    let nt = unit_or(
        quat_rotate_vec_portable(qt, target_mount.outward_axis_body),
        DVec3::NEG_Y,
    );
    let ct_raw = quat_rotate_vec_portable(qt, target_mount.clocking_axis_body);
    let ct = unit_or(ct_raw - ct_raw.dot(nt) * nt, DVec3::Z);

    let delta_p = pc - pt;
    let axial_range_m = delta_p.dot(nt);
    let d_lat_icrf_m = delta_p - axial_range_m * nt;
    let lateral_offset_m = contact.radial_offset_m;
    let corridor_angle_deg = libm::atan2(lateral_offset_m, axial_range_m.max(0.05)).to_degrees();

    let vc = chaser_state.vel_rel_icrf_m_s
        + quat_rotate_vec_portable(
            qc,
            chaser_state.omega_body_rad_s.cross(chaser_mount.pos_body_m),
        );
    let vt = target_state.vel_rel_icrf_m_s
        + quat_rotate_vec_portable(
            qt,
            target_state.omega_body_rad_s.cross(target_mount.pos_body_m),
        );
    let v_rel = vc - vt;
    let v_rel_ax_m_s = v_rel.dot(nt);
    let v_rel_lat_icrf_m_s = v_rel - v_rel_ax_m_s * nt;

    Ok(RelativeGeometry {
        pos_lvlh_m: lvlh.pos_lvlh_m,
        axial_range_m,
        lateral_offset_m,
        corridor_angle_deg,
        closing_speed_m_s: -v_rel_ax_m_s,
        v_rel_ax_m_s,
        v_rel_lat_icrf_m_s,
        d_lat_icrf_m,
        target_outward_icrf: nt,
        target_clocking_icrf: ct,
    })
}

pub(super) fn desired_chaser_quat(chaser_mount: &DockingPortMount, nt: DVec3, ct: DVec3) -> DQuat {
    let b1 = unit_or(chaser_mount.outward_axis_body, DVec3::Y);
    let b2 = unit_or(
        chaser_mount.clocking_axis_body - chaser_mount.clocking_axis_body.dot(b1) * b1,
        DVec3::Z,
    );
    let b3 = b1.cross(b2);

    let i1 = -nt;
    let i2 = unit_or(ct - ct.dot(i1) * i1, DVec3::Z);
    let i3 = i1.cross(i2);

    let r_b = DMat3::from_cols(b1, b2, b3);
    let r_i = DMat3::from_cols(i1, i2, i3);
    quat_normalize_portable(DQuat::from_mat3(&(r_i * r_b.transpose())))
}

pub(super) fn tidal_gravity_gradient_ff(
    target_pos_m: DVec3,
    chaser_pos_m: DVec3,
    mu_m3_s2: f64,
) -> DVec3 {
    let r2 = target_pos_m.length_squared();
    if r2 <= 1.0 || mu_m3_s2 <= 0.0 {
        return DVec3::ZERO;
    }
    let r = libm::sqrt(r2);
    let r_hat = target_pos_m / r;
    let d = chaser_pos_m - target_pos_m;
    (mu_m3_s2 / (r2 * r)) * (d - 3.0 * d.dot(r_hat) * r_hat)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_telemetry(
    phase: RpoPhase,
    mode: RpoControlMode,
    safety: &RpoSafetyConfig,
    geom: &RelativeGeometry,
    contact: &PortContactCheck,
    v_close_des: f64,
    rcs_force_body_n: DVec3,
    rw_torque_body_nm: DVec3,
    max_rcs_force_n: f64,
    plume_deadband: bool,
    cam_triggered: bool,
) -> RpoStepTelemetry {
    let (intensities, mask) = allocate_jet_clusters(rcs_force_body_n, max_rcs_force_n);
    RpoStepTelemetry {
        phase,
        mode,
        pos_lvlh_m: geom.pos_lvlh_m.to_array(),
        axial_range_m: geom.axial_range_m,
        lateral_offset_m: geom.lateral_offset_m,
        corridor_angle_error_deg: geom.corridor_angle_deg,
        corridor_cone_limit_deg: safety.corridor_cone_limit_deg(geom.axial_range_m),
        closing_speed_m_s: geom.closing_speed_m_s,
        target_closing_speed_m_s: v_close_des,
        attitude_error_deg: contact.xy_rss_misalignment_deg,
        roll_error_deg: contact.z_twist_deg,
        rcs_force_body_n: rcs_force_body_n.to_array(),
        rw_torque_body_nm: rw_torque_body_nm.to_array(),
        jet_cluster_intensities: intensities,
        jet_cluster_mask: mask,
        plume_deadband_active: plume_deadband,
        cam_triggered,
        contact_check: None,
    }
}

fn allocate_jet_clusters(force_body_n: DVec3, max_force_n: f64) -> ([f64; 6], u8) {
    if max_force_n <= 0.0 {
        return ([0.0; 6], 0);
    }
    let inv = 1.0 / max_force_n;
    let raw = [
        (force_body_n.x * inv).clamp(0.0, 1.0),
        (-force_body_n.x * inv).clamp(0.0, 1.0),
        (force_body_n.y * inv).clamp(0.0, 1.0),
        (-force_body_n.y * inv).clamp(0.0, 1.0),
        (force_body_n.z * inv).clamp(0.0, 1.0),
        (-force_body_n.z * inv).clamp(0.0, 1.0),
    ];
    let mut mask = 0_u8;
    for (bit, &val) in raw.iter().enumerate() {
        if val > 1.0e-4 {
            mask |= 1_u8 << bit;
        }
    }
    (raw, mask)
}

fn unit_or(v: DVec3, fallback: DVec3) -> DVec3 {
    let n_sq = v.length_squared();
    if n_sq > 1.0e-18 && n_sq.is_finite() {
        v / libm::sqrt(n_sq)
    } else {
        fallback
    }
}
