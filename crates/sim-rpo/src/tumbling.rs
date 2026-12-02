//! Torque-free rigid-body tumble propagation, forced-motion co-rotating frame
//! kinematics, sweeping-tumble escape guidance, and post-capture stack detumble.

use glam::{DMat3, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use sim_orbital::{
    ContinuousPlantState, MassPropertiesModel, clamp_vec_norm, propagate_kepler_universal,
    quat_normalize_portable, quat_omega_derivative, quat_rotate_vec_portable,
};

use crate::error::RpoError;

const EARTH_MU: f64 = 3.986_004_418e14;

/// Inputs for computing forced-motion co-rotating relative kinematics and feed-forward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForcedMotionInput {
    /// Chaser CG position in `ICRF` (`m`).
    pub chaser_pos_icrf_m: DVec3,
    /// Chaser CG velocity in `ICRF` (`m/s`).
    pub chaser_vel_icrf_m_s: DVec3,
    /// Chaser body-to-`ICRF` unit quaternion.
    pub chaser_q_body_to_icrf: DQuat,
    /// Chaser angular velocity in chaser body frame (`rad/s`).
    pub chaser_omega_body_rad_s: DVec3,
    /// Chaser docking port position in chaser body frame (`m`).
    pub chaser_port_body_m: DVec3,
    /// Target CG position in `ICRF` (`m`).
    pub target_pos_icrf_m: DVec3,
    /// Target CG velocity in `ICRF` (`m/s`).
    pub target_vel_icrf_m_s: DVec3,
    /// Target body-to-`ICRF` unit quaternion.
    pub target_q_body_to_icrf: DQuat,
    /// Target angular velocity in target body frame (`rad/s`).
    pub target_omega_body_rad_s: DVec3,
    /// Target angular acceleration in target body frame (`rad/s^2`).
    pub target_omega_dot_body_rad_s2: DVec3,
    /// Target docking port position in target body frame (`m`).
    pub target_port_body_m: DVec3,
}

/// Co-rotating relative port kinematics and rotating-frame feed-forward acceleration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForcedMotionOutput {
    /// Relative port offset `p_c - p_t` in `ICRF` (`m`).
    pub delta_p_icrf_m: DVec3,
    /// Co-rotating port relative velocity `(v_pc - v_pt) - omega_t x d` in `ICRF` (`m/s`).
    pub v_corot_icrf_m_s: DVec3,
    /// Target angular velocity in `ICRF` (`rad/s`).
    pub target_omega_icrf_rad_s: DVec3,
    /// Target angular acceleration in `ICRF` (`rad/s^2`).
    pub target_omega_dot_icrf_rad_s2: DVec3,
    /// Target port inertial acceleration relative to target CG in `ICRF` (`m/s^2`).
    pub target_port_accel_icrf_m_s2: DVec3,
    /// Centripetal + Coriolis + Euler feed-forward acceleration in `ICRF` (`m/s^2`).
    pub feedforward_accel_icrf_m_s2: DVec3,
}

/// Configuration for post-capture RCS detumble of a mated chaser+target rigid stack.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PostCaptureDetumbleConfig {
    /// Maximum detumble torque norm (`N*m`, default `250.0`).
    pub max_torque_nm: f64,
    /// Settling angular-rate threshold (`deg/s`, default `0.015`, strictly `< 0.02`).
    pub target_rate_deg_s: f64,
    /// Proportional angular-rate damping gain (`1/s`, default `0.30`).
    pub rate_gain_s_inv: f64,
    /// Effective RCS couple moment arm used for propellant bookkeeping (`m`, default `2.5`).
    pub rcs_moment_arm_m: f64,
    /// RCS effective exhaust velocity $I_{\text{sp}} g_0$ (`m/s`, default `3000.0`).
    pub rcs_exhaust_vel_m_s: f64,
    /// Fixed simulation step size (`s`, default `0.25`).
    pub dt_s: f64,
    /// Maximum detumble duration (`s`, default `300.0`).
    pub max_duration_s: f64,
}

impl Default for PostCaptureDetumbleConfig {
    fn default() -> Self {
        Self {
            max_torque_nm: 250.0,
            target_rate_deg_s: 0.015,
            rate_gain_s_inv: 0.30,
            rcs_moment_arm_m: 2.5,
            rcs_exhaust_vel_m_s: 3_000.0,
            dt_s: 0.25,
            max_duration_s: 300.0,
        }
    }
}

/// Time-series sample recorded during [`simulate_post_capture_detumble`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PostCaptureDetumbleSample {
    /// Elapsed detumble time since capture (`s`).
    pub t_s: f64,
    /// Mated stack body-to-`ICRF` quaternion `[x, y, z, w]`.
    pub q_body_to_icrf_xyzw: [f64; 4],
    /// Mated stack body angular rate (`rad/s`).
    pub omega_body_rad_s: [f64; 3],
    /// Mated stack angular rate magnitude (`deg/s`).
    pub omega_norm_deg_s: f64,
    /// Commanded detumble torque in body frame (`N*m`).
    pub torque_body_nm: [f64; 3],
    /// Commanded detumble torque magnitude (`N*m`).
    pub torque_norm_nm: f64,
}

/// Summary report returned by [`simulate_post_capture_detumble`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PostCaptureDetumbleReport {
    /// `true` when angular rate damped below `target_rate_deg_s` within `max_duration_s`.
    pub settled: bool,
    /// Peak commanded torque norm (`N*m`).
    pub peak_torque_nm: f64,
    /// Elapsed time to settle (`s`).
    pub settling_time_s: f64,
    /// Final mated angular rate magnitude (`deg/s`).
    pub final_omega_deg_s: f64,
    /// Propellant mass expended by detumble thrusters (`kg`).
    pub propellant_used_kg: f64,
    /// Final mated stack state after detumble.
    pub final_state: ContinuousPlantState,
    /// Chronological detumble telemetry samples.
    pub samples: Vec<PostCaptureDetumbleSample>,
}

/// Evaluates Euler's torque-free rigid-body angular acceleration
/// $\dot{\boldsymbol{\omega}} = \mathbf{I}^{-1}(-\boldsymbol{\omega} \times (\mathbf{I}\boldsymbol{\omega}))$.
pub fn torque_free_omega_dot(omega_body: DVec3, inertia_body: DMat3) -> Result<DVec3, RpoError> {
    if !omega_body.is_finite() || !mat3_finite(inertia_body) {
        return Err(RpoError::NonFiniteInput);
    }
    Ok(invert_inertia(inertia_body)? * (-omega_body.cross(inertia_body * omega_body)))
}

/// Propagates torque-free attitude and angular velocity over `dt_s` across `steps`
/// `RK4` substeps, returning `(q_end, omega_end, omega_dot_end)`.
///
/// When `inertia_body` is `None`, spins at constant `omega0` with `omega_dot = ZERO`.
pub fn propagate_torque_free_attitude_rk4(
    q0: DQuat,
    omega0: DVec3,
    inertia_body: Option<DMat3>,
    dt_s: f64,
    steps: u32,
) -> Result<(DQuat, DVec3, DVec3), RpoError> {
    if !q0.is_finite() || !omega0.is_finite() || !dt_s.is_finite() {
        return Err(RpoError::NonFiniteInput);
    }
    let q_init = quat_normalize_portable(q0);
    let Some(i_mat) = inertia_body else {
        let wn = libm::sqrt(omega0.length_squared());
        if wn <= 1.0e-12 || dt_s.abs() == 0.0 {
            return Ok((q_init, omega0, DVec3::ZERO));
        }
        let ((s, c), a) = (libm::sincos(0.5 * wn * dt_s), omega0 / wn);
        return Ok((
            quat_normalize_portable(q_init * DQuat::from_xyzw(a.x * s, a.y * s, a.z * s, c)),
            omega0,
            DVec3::ZERO,
        ));
    };
    if !mat3_finite(i_mat) {
        return Err(RpoError::NonFiniteInput);
    }
    let inv_i = invert_inertia(i_mat)?;
    if steps == 0 || dt_s == 0.0 {
        return Ok((q_init, omega0, inv_i * (-omega0.cross(i_mat * omega0))));
    }
    let (h, p) = (
        dt_s / f64::from(steps),
        (i_mat, inv_i, DVec3::ZERO, DVec3::ZERO),
    );
    let (mut q, mut w) = (q_init, omega0);
    for _ in 0..steps {
        (q, w) = rk4_step(q, w, &p, h);
    }
    Ok((q, w, inv_i * (-w.cross(i_mat * w))))
}

/// Computes forced-motion co-rotating port kinematics and rotating-frame feed-forward acceleration.
#[must_use]
pub fn compute_forced_motion_kinematics(input: &ForcedMotionInput) -> ForcedMotionOutput {
    let (qc, qt) = (
        quat_normalize_portable(input.chaser_q_body_to_icrf),
        quat_normalize_portable(input.target_q_body_to_icrf),
    );
    let (r_pc, r_pt) = (
        quat_rotate_vec_portable(qc, input.chaser_port_body_m),
        quat_rotate_vec_portable(qt, input.target_port_body_m),
    );
    let d = (input.chaser_pos_icrf_m + r_pc) - (input.target_pos_icrf_m + r_pt);
    let (w_c, w_t, w_dt) = (
        quat_rotate_vec_portable(qc, input.chaser_omega_body_rad_s),
        quat_rotate_vec_portable(qt, input.target_omega_body_rad_s),
        quat_rotate_vec_portable(qt, input.target_omega_dot_body_rad_s2),
    );
    let v_corot = (input.chaser_vel_icrf_m_s + w_c.cross(r_pc)
        - (input.target_vel_icrf_m_s + w_t.cross(r_pt)))
        - w_t.cross(d);
    let a_pt = w_dt.cross(r_pt) + w_t.cross(w_t.cross(r_pt));
    let a_ff = a_pt + w_dt.cross(d) + w_t.cross(w_t.cross(d)) + 2.0 * w_t.cross(v_corot)
        - w_c.cross(w_c.cross(r_pc));
    ForcedMotionOutput {
        delta_p_icrf_m: d,
        v_corot_icrf_m_s: v_corot,
        target_omega_icrf_rad_s: w_t,
        target_omega_dot_icrf_rad_s2: w_dt,
        target_port_accel_icrf_m_s2: a_pt,
        feedforward_accel_icrf_m_s2: a_ff,
    }
}

/// Computes a unit `AbortCam` escape direction combining the target outward port normal
/// and a radial-tangent clear-of-sweep component for an excessively tumbling target.
#[must_use]
pub fn sweeping_tumble_escape_direction(
    delta_p_icrf: DVec3,
    target_outward_icrf: DVec3,
    omega_t_icrf: DVec3,
) -> DVec3 {
    let n_out = unit_or(target_outward_icrf, DVec3::X);
    let base = unit_or(0.6 * unit_or(delta_p_icrf, n_out) + 0.4 * n_out, n_out);
    let raw = omega_t_icrf.cross(delta_p_icrf);
    let sweep = if raw.length_squared() > 1.0e-18 {
        raw
    } else {
        omega_t_icrf.cross(n_out)
    };
    let perp = sweep - sweep.dot(base) * base;
    if perp.length_squared() > 1.0e-18 && omega_t_icrf.length_squared() > 1.0e-18 {
        unit_or(0.85 * base + 0.45 * unit_or(perp, DVec3::ZERO), base)
    } else {
        base
    }
}

/// Computes bounded body-frame detumble torque with Euler gyroscopic cancellation.
pub fn compute_post_capture_detumble_torque(
    omega_body_rad_s: DVec3,
    h_rw_body_nms: DVec3,
    inertia_body: DMat3,
    cfg: &PostCaptureDetumbleConfig,
) -> Result<DVec3, RpoError> {
    if !omega_body_rad_s.is_finite() || !h_rw_body_nms.is_finite() || !mat3_finite(inertia_body) {
        return Err(RpoError::NonFiniteInput);
    }
    let (mt, kg) = (cfg.max_torque_nm, cfg.rate_gain_s_inv);
    if !mt.is_finite() || !kg.is_finite() || mt < 0.0 || kg < 0.0 {
        return Err(RpoError::InvalidSafetyConfig {
            detail: "detumble torque/gain must be finite and >= 0".into(),
        });
    }
    let gyro = omega_body_rad_s.cross(inertia_body * omega_body_rad_s + h_rw_body_nms);
    Ok(clamp_vec_norm(
        gyro - inertia_body * (kg * omega_body_rad_s),
        mt,
    ))
}

/// Simulates closed-loop RCS detumble of a mated rigid stack from initial spin down below
/// `cfg.target_rate_deg_s` (`< 0.02 deg/s` by default).
pub fn simulate_post_capture_detumble(
    initial_state: &ContinuousPlantState,
    merged_mass: &MassPropertiesModel,
    cfg: &PostCaptureDetumbleConfig,
) -> Result<PostCaptureDetumbleReport, RpoError> {
    let bad = |v: f64| !v.is_finite() || v <= 0.0;
    if bad(cfg.max_torque_nm)
        || bad(cfg.target_rate_deg_s)
        || bad(cfg.rate_gain_s_inv)
        || bad(cfg.rcs_moment_arm_m)
        || bad(cfg.rcs_exhaust_vel_m_s)
        || bad(cfg.dt_s)
        || bad(cfg.max_duration_s)
    {
        return Err(RpoError::InvalidSafetyConfig {
            detail: "detumble parameters must be finite and > 0".into(),
        });
    }
    let i_mat = merged_mass.inertia_tensor(initial_state.propellant_mass_kg);
    let inv_i = invert_inertia(i_mat)?;
    let (mut st, mut t_s, mut peak_nm, mut prop_kg) = (*initial_state, 0.0, 0.0_f64, 0.0_f64);
    let max_steps = libm::ceil(cfg.max_duration_s / cfg.dt_s).max(1.0) as u32;
    let mut samples = Vec::with_capacity((max_steps as usize).min(2048));
    let mut settled = false;

    for step in 0..=max_steps {
        let w = st.omega_body_rad_s;
        let w_deg = libm::sqrt(w.length_squared()).to_degrees();
        let done = w_deg < cfg.target_rate_deg_s;
        let tau = if done {
            DVec3::ZERO
        } else {
            compute_post_capture_detumble_torque(w, st.h_rw_body_nms, i_mat, cfg)?
        };
        let tau_nm = libm::sqrt(tau.length_squared());
        peak_nm = peak_nm.max(tau_nm);
        samples.push(PostCaptureDetumbleSample {
            t_s,
            q_body_to_icrf_xyzw: st.q_body_to_icrf.to_array(),
            omega_body_rad_s: w.to_array(),
            omega_norm_deg_s: w_deg,
            torque_body_nm: tau.to_array(),
            torque_norm_nm: tau_nm,
        });
        if done {
            settled = true;
            break;
        }
        if step == max_steps {
            break;
        }
        let sp = (i_mat, inv_i, st.h_rw_body_nms, tau);
        (st.q_body_to_icrf, st.omega_body_rad_s) = rk4_step(st.q_body_to_icrf, w, &sp, cfg.dt_s);
        prop_kg += (tau_nm / cfg.rcs_moment_arm_m) / cfg.rcs_exhaust_vel_m_s * cfg.dt_s;
        t_s += cfg.dt_s;
    }
    (st.pos_rel_icrf_m, st.vel_rel_icrf_m_s) =
        propagate_kepler_universal(st.pos_rel_icrf_m, st.vel_rel_icrf_m_s, t_s, EARTH_MU);
    Ok(PostCaptureDetumbleReport {
        settled,
        peak_torque_nm: peak_nm,
        settling_time_s: t_s,
        final_omega_deg_s: libm::sqrt(st.omega_body_rad_s.length_squared()).to_degrees(),
        propellant_used_kg: prop_kg,
        final_state: st,
        samples,
    })
}

fn rk4_step(q0: DQuat, w0: DVec3, p: &(DMat3, DMat3, DVec3, DVec3), dt: f64) -> (DQuat, DVec3) {
    let (im, ii, hr, tau) = *p;
    let qn = quat_normalize_portable(q0);
    let rhs = |q: DQuat, w: DVec3| {
        (
            quat_omega_derivative(q, w),
            ii * (tau - w.cross(im * w + hr)),
        )
    };
    let (k1q, k1w) = rhs(qn, w0);
    let (k2q, k2w) = rhs(qn + k1q * (0.5 * dt), w0 + k1w * (0.5 * dt));
    let (k3q, k3w) = rhs(qn + k2q * (0.5 * dt), w0 + k2w * (0.5 * dt));
    let (k4q, k4w) = rhs(qn + k3q * dt, w0 + k3w * dt);
    let d6 = dt / 6.0;
    let q_end = quat_normalize_portable(qn + (k1q + k2q * 2.0 + k3q * 2.0 + k4q) * d6);
    (q_end, w0 + (k1w + k2w * 2.0 + k3w * 2.0 + k4w) * d6)
}

fn invert_inertia(inertia: DMat3) -> Result<DMat3, RpoError> {
    let det = inertia.determinant();
    let inv = inertia.inverse();
    if !det.is_finite() || det.abs() <= 1.0e-9 || !mat3_finite(inv) {
        return Err(RpoError::InvalidSafetyConfig {
            detail: "inertia tensor singular or non-finite".into(),
        });
    }
    Ok(inv)
}

fn mat3_finite(m: DMat3) -> bool {
    m.x_axis.is_finite() && m.y_axis.is_finite() && m.z_axis.is_finite()
}
fn unit_or(v: DVec3, fb: DVec3) -> DVec3 {
    let n2 = v.length_squared();
    if n2 > 1.0e-18 && n2.is_finite() {
        v / libm::sqrt(n2)
    } else {
        fb
    }
}
