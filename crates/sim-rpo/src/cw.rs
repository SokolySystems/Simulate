//! Closed-form Clohessy–Wiltshire (Hill) relative-motion state transition and
//! two-impulse rendezvous targeting in the right-handed `[+V-bar, +H-bar, -R-bar (zenith)]` LVLH frame.

use glam::DVec3;

use crate::error::RpoError;

/// Propagates a relative `LVLH` state `(rho0_m, v0_m_s)` across `dt_s` under circular
/// mean motion `n_rad_s > 0` using the closed-form Clohessy–Wiltshire state transition matrix.
///
/// Axes: `x = +V-bar`, `y = +H-bar`, `z = -R-bar (zenith)`.
pub fn cw_state_transition_pos_vel(
    rho0_m: DVec3,
    v0_m_s: DVec3,
    n_rad_s: f64,
    dt_s: f64,
) -> Result<(DVec3, DVec3), RpoError> {
    if !rho0_m.is_finite() || !v0_m_s.is_finite() || !n_rad_s.is_finite() || !dt_s.is_finite() {
        return Err(RpoError::NonFiniteInput);
    }
    if n_rad_s <= 0.0 {
        return Err(RpoError::InvalidTransferParameters {
            tof_s: dt_s,
            mean_motion_rad_s: n_rad_s,
        });
    }
    let nt = n_rad_s * dt_s;
    let (s, c) = libm::sincos(nt);
    let inv_n = 1.0 / n_rad_s;

    let x = rho0_m.x - 6.0 * (nt - s) * rho0_m.z + ((4.0 * s - 3.0 * nt) * inv_n) * v0_m_s.x
        - (2.0 * (1.0 - c) * inv_n) * v0_m_s.z;
    let y = c * rho0_m.y + (s * inv_n) * v0_m_s.y;
    let z =
        (4.0 - 3.0 * c) * rho0_m.z + (2.0 * (1.0 - c) * inv_n) * v0_m_s.x + (s * inv_n) * v0_m_s.z;

    let vx =
        -6.0 * n_rad_s * (1.0 - c) * rho0_m.z + (4.0 * c - 3.0) * v0_m_s.x - 2.0 * s * v0_m_s.z;
    let vy = -n_rad_s * s * rho0_m.y + c * v0_m_s.y;
    let vz = 3.0 * n_rad_s * s * rho0_m.z + 2.0 * s * v0_m_s.x + c * v0_m_s.z;

    Ok((DVec3::new(x, y, z), DVec3::new(vx, vy, vz)))
}

/// Computes a closed-form two-impulse Clohessy–Wiltshire transfer from `(rho0_m, v0_m_s)`
/// to stationkeep at `rho_target_m` (zero final relative velocity) in `tof_s > 0`.
///
/// Returns `(delta_v1_lvlh_m_s, delta_v2_lvlh_m_s, total_delta_v_m_s)`.
pub fn cw_two_impulse_transfer(
    rho0_m: DVec3,
    v0_m_s: DVec3,
    rho_target_m: DVec3,
    n_rad_s: f64,
    tof_s: f64,
) -> Result<(DVec3, DVec3, f64), RpoError> {
    if !rho0_m.is_finite()
        || !v0_m_s.is_finite()
        || !rho_target_m.is_finite()
        || !n_rad_s.is_finite()
        || !tof_s.is_finite()
    {
        return Err(RpoError::NonFiniteInput);
    }
    if n_rad_s <= 0.0 || tof_s <= 0.0 {
        return Err(RpoError::InvalidTransferParameters {
            tof_s,
            mean_motion_rad_s: n_rad_s,
        });
    }
    let nt = n_rad_s * tof_s;
    let (s, c) = libm::sincos(nt);
    let inv_n = 1.0 / n_rad_s;

    // Free-drift terminal position Phi_rr(tof) * rho0.
    let (rho_free, _) = cw_state_transition_pos_vel(rho0_m, DVec3::ZERO, n_rad_s, tof_s)?;
    let dr = rho_target_m - rho_free;

    // Phi_rv(tof) decouples into out-of-plane scalar s/n and in-plane 2x2 M_xz.
    if s.abs() <= 1.0e-11 {
        return Err(RpoError::SingularTransferMatrix { tof_s });
    }
    let m11 = (4.0 * s - 3.0 * nt) * inv_n;
    let m12 = -2.0 * (1.0 - c) * inv_n;
    let m21 = 2.0 * (1.0 - c) * inv_n;
    let m22 = s * inv_n;
    let det_xz = m11 * m22 - m12 * m21;
    if det_xz.abs() <= 1.0e-11 / (n_rad_s * n_rad_s) {
        return Err(RpoError::SingularTransferMatrix { tof_s });
    }

    let vx_plus = (m22 * dr.x - m12 * dr.z) / det_xz;
    let vz_plus = (-m21 * dr.x + m11 * dr.z) / det_xz;
    let vy_plus = (n_rad_s / s) * dr.y;
    let v0_plus = DVec3::new(vx_plus, vy_plus, vz_plus);

    let dv1 = v0_plus - v0_m_s;
    let (_, v_arrival) = cw_state_transition_pos_vel(rho0_m, v0_plus, n_rad_s, tof_s)?;
    let dv2 = -v_arrival;
    let total_dv = libm::sqrt(dv1.length_squared()) + libm::sqrt(dv2.length_squared());
    Ok((dv1, dv2, total_dv))
}
