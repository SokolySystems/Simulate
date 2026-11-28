//! Pure-Rust `libm` orbital geometry, `APAS-95` gate metrics, and momentum-conservation checks.

use core::f64::consts::TAU;

use glam::{DMat3, DQuat, DVec3};
use sim_geo::BodyEllipsoid;
use sim_hst::hst_orbit_summary;
use sim_orbital::{
    Apas95PortSpec, ContinuousPlantState, MassPropertiesModel, NaifId, quat_normalize_portable,
    quat_rotate_vec_portable, vessel_momenta_icrf,
};

use crate::ScenarioError;

pub(super) const EARTH_MU_M3_S2: f64 = BodyEllipsoid::WGS84.mu_m3_s2;
pub(super) const EARTH_EQ_RADIUS_M: f64 = BodyEllipsoid::WGS84.semi_major_m;

/// Measured `APAS-95` soft-capture alignment and relative kinematics metrics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Apas95GateMetrics {
    pub(super) axial_gap_m: f64,
    pub(super) radial_offset_m: f64,
    pub(super) closing_speed_m_s: f64,
    pub(super) alignment_error_deg: f64,
    pub(super) rel_omega_deg_s: f64,
}

pub(super) fn mission_err(detail: &str) -> ScenarioError {
    ScenarioError::OrbitalMission {
        detail: detail.to_owned(),
    }
}

pub(super) fn vec_norm(v: DVec3) -> f64 {
    libm::sqrt(v.length_squared())
}

pub(super) fn unit_or(v: DVec3, fallback: DVec3) -> DVec3 {
    let n = vec_norm(v);
    if n > 1.0e-12 { v / n } else { fallback }
}

pub(super) fn quat_from_axis_angle_libm(axis: DVec3, angle_rad: f64) -> DQuat {
    let u = unit_or(axis, DVec3::Z);
    let (s, c) = libm::sincos(0.5 * angle_rad);
    quat_normalize_portable(DQuat::from_xyzw(u.x * s, u.y * s, u.z * s, c))
}

pub(super) fn angle_between_units_rad(a: DVec3, b: DVec3) -> f64 {
    let ua = unit_or(a, DVec3::Y);
    let ub = unit_or(b, DVec3::Y);
    let c = ua.dot(ub).clamp(-1.0, 1.0);
    libm::acos(c)
}

/// Initializes `Raketa` in a coplanar lower circular phasing orbit inside `HST`'s orbital plane,
/// `alt_offset_m` below `HST`'s radius and `phase_lag_deg` behind along the orbit.
pub(super) fn coplanar_lower_phasing_state(
    hst: &ContinuousPlantState,
    alt_offset_m: f64,
    phase_lag_deg: f64,
) -> ContinuousPlantState {
    let r_hst_mag = vec_norm(hst.pos_rel_icrf_m).max(EARTH_EQ_RADIUS_M + 150_000.0);
    let h_vec = hst.pos_rel_icrf_m.cross(hst.vel_rel_icrf_m_s);
    let h_hat = unit_or(h_vec, DVec3::Z);
    let u_r_hst = unit_or(hst.pos_rel_icrf_m, DVec3::X);

    let q_lag = quat_from_axis_angle_libm(h_hat, -phase_lag_deg.to_radians());
    let u_r_rak = unit_or(quat_rotate_vec_portable(q_lag, u_r_hst), u_r_hst);
    let u_t_rak = unit_or(h_hat.cross(u_r_rak), DVec3::Y);

    let r_rak_mag = (r_hst_mag - alt_offset_m).max(EARTH_EQ_RADIUS_M + 180_000.0);
    let v_rak_mag = libm::sqrt(EARTH_MU_M3_S2 / r_rak_mag);

    // Orient Raketa prograde (+Y = u_t_rak, +X = h_hat, +Z = +X x +Y).
    let q_rak = quat_normalize_portable(DQuat::from_mat3(&DMat3::from_cols(
        h_hat,
        u_t_rak,
        h_hat.cross(u_t_rak),
    )));

    ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: u_r_rak * r_rak_mag,
        vel_rel_icrf_m_s: u_t_rak * v_rak_mag,
        q_body_to_icrf: q_rak,
        omega_body_rad_s: DVec3::ZERO,
        propellant_mass_kg: 0.0,
        h_rw_body_nms: DVec3::ZERO,
    }
}

/// Evaluates `APAS-95` port gap, radial misalignment, closing speed, attitude error, and rate.
pub(super) fn measure_apas95_gate(
    state_a: &ContinuousPlantState,
    port_a: &Apas95PortSpec,
    state_b: &ContinuousPlantState,
    port_b: &Apas95PortSpec,
) -> Apas95GateMetrics {
    let pa = state_a.pos_rel_icrf_m
        + quat_rotate_vec_portable(state_a.q_body_to_icrf, port_a.pos_body_m);
    let pb = state_b.pos_rel_icrf_m
        + quat_rotate_vec_portable(state_b.q_body_to_icrf, port_b.pos_body_m);
    let na = unit_or(
        quat_rotate_vec_portable(state_a.q_body_to_icrf, port_a.outward_axis_body),
        DVec3::NEG_Y,
    );
    let nb = unit_or(
        quat_rotate_vec_portable(state_b.q_body_to_icrf, port_b.outward_axis_body),
        DVec3::Y,
    );

    let delta = pb - pa;
    let axial_gap_m = delta.dot(na);
    let radial_offset_m = vec_norm(delta - axial_gap_m * na);

    let va = state_a.vel_rel_icrf_m_s
        + quat_rotate_vec_portable(
            state_a.q_body_to_icrf,
            state_a.omega_body_rad_s.cross(port_a.pos_body_m),
        );
    let vb = state_b.vel_rel_icrf_m_s
        + quat_rotate_vec_portable(
            state_b.q_body_to_icrf,
            state_b.omega_body_rad_s.cross(port_b.pos_body_m),
        );
    let closing_speed_m_s = vec_norm(vb - va);
    let cos_anti = (-na.dot(nb)).clamp(-1.0, 1.0);
    let alignment_error_deg = libm::acos(cos_anti).to_degrees();

    let wa = quat_rotate_vec_portable(state_a.q_body_to_icrf, state_a.omega_body_rad_s);
    let wb = quat_rotate_vec_portable(state_b.q_body_to_icrf, state_b.omega_body_rad_s);
    let rel_omega_deg_s = vec_norm(wb - wa).to_degrees();

    Apas95GateMetrics {
        axial_gap_m,
        radial_offset_m,
        closing_speed_m_s,
        alignment_error_deg,
        rel_omega_deg_s,
    }
}

/// Computes relative `(ΔP / P, ΔH_ICRF / H_ICRF)` momentum residuals across docking or undocking.
pub(super) fn relative_momentum_residuals(
    pair_before: (&ContinuousPlantState, &MassPropertiesModel),
    pair_before_2: Option<(&ContinuousPlantState, &MassPropertiesModel)>,
    pair_after: (&ContinuousPlantState, &MassPropertiesModel),
    pair_after_2: Option<(&ContinuousPlantState, &MassPropertiesModel)>,
) -> (f64, f64) {
    let (p0a, h0a) = vessel_momenta_icrf(pair_before.0, pair_before.1);
    let (p0b, h0b) = pair_before_2.map_or((DVec3::ZERO, DVec3::ZERO), |(s, m)| {
        vessel_momenta_icrf(s, m)
    });
    let (p1a, h1a) = vessel_momenta_icrf(pair_after.0, pair_after.1);
    let (p1b, h1b) = pair_after_2.map_or((DVec3::ZERO, DVec3::ZERO), |(s, m)| {
        vessel_momenta_icrf(s, m)
    });
    let p_pre = p0a + p0b;
    let h_pre = h0a + h0b;
    let dp_rel = vec_norm((p1a + p1b) - p_pre) / vec_norm(p_pre).max(1.0);
    let dh_rel = vec_norm((h1a + h1b) - h_pre) / vec_norm(h_pre).max(1.0);
    (dp_rel, dh_rel)
}

/// Estimates Keplerian time remaining until apogee (`s`) from the osculating orbital elements.
pub(super) fn time_to_apogee_s(state: &ContinuousPlantState) -> f64 {
    let sum = hst_orbit_summary(state);
    let e = sum.eccentricity.clamp(0.0, 0.99);
    let nu_rad = sum.true_anomaly_deg.to_radians();
    let half_nu = 0.5 * nu_rad;
    let e_anom = 2.0
        * libm::atan2(
            libm::sqrt(1.0 - e) * libm::sin(half_nu),
            libm::sqrt(1.0 + e) * libm::cos(half_nu),
        );
    let mean_anom = wrap_0_tau(e_anom - e * libm::sin(e_anom));
    let dm_to_apo = wrap_0_tau(core::f64::consts::PI - mean_anom);
    sum.period_s * (dm_to_apo / TAU)
}

/// Vis-viva speed (`m/s`) at radius `r_mag_m` required for semi-major axis `R_eq + target_alt_m`.
pub(super) fn target_orbit_speed_m_s(r_mag_m: f64, target_alt_m: f64) -> f64 {
    let a_target = EARTH_EQ_RADIUS_M + target_alt_m;
    let inv_term = (2.0 / r_mag_m.max(1.0) - 1.0 / a_target).max(0.0);
    libm::sqrt(EARTH_MU_M3_S2 * inv_term)
}

fn wrap_0_tau(ang_rad: f64) -> f64 {
    let r = libm::fmod(ang_rad, TAU);
    if r < 0.0 { r + TAU } else { r }
}
