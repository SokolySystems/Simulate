//! Local-Vertical Local-Horizontal (`LVLH`) relative-motion frame transforms.
//!
//! ## Right-Handed Triad Convention
//! - `+X`: `+V-bar` (prograde in-track direction, $\hat{\mathbf{h}} \times \hat{\mathbf{r}}$).
//! - `+Y`: `+H-bar` (orbit angular momentum normal, $\mathbf{r}_t \times \mathbf{v}_t / \|\mathbf{r}_t \times \mathbf{v}_t\|$).
//! - `+Z`: `-R-bar` (radial outward / zenith, $\mathbf{r}_t / \|\mathbf{r}_t\|$).
//!
//! Verification: $\hat{\mathbf{x}} \times \hat{\mathbf{y}} = (\hat{\mathbf{h}} \times \hat{\mathbf{r}}) \times \hat{\mathbf{h}} = +\hat{\mathbf{r}} = \hat{\mathbf{z}}$.
//! The rotating frame angular velocity with respect to `ICRF` is
//! $\boldsymbol{\omega}_{\text{orb,LVLH}} = (0,\ \omega_{\text{orb}},\ 0)$ where
//! $\omega_{\text{orb}} = \|\mathbf{r}_t \times \mathbf{v}_t\| / \|\mathbf{r}_t\|^2$.

use glam::{DMat3, DVec3};
use serde::{Deserialize, Serialize};

use crate::error::RpoError;

/// Relative chaser state expressed in the target's rotating `LVLH` frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LvlhState {
    /// Relative position in `LVLH` `[+V-bar, +H-bar, -R-bar (zenith)]` (`m`).
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub pos_lvlh_m: DVec3,
    /// Relative velocity in the rotating `LVLH` frame (`m/s`), including `-omega_orb x rho`.
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub vel_lvlh_m_s: DVec3,
    /// Instantaneous orbital angular rate $\omega_{\text{orb}} = h / r^2$ (`rad/s`).
    pub mean_motion_rad_s: f64,
}

/// Computes the orthonormal rotation matrix $R_{\text{ICRF}\to\text{LVLH}}$ and instantaneous
/// orbital angular rate $\omega_{\text{orb}} = \|\mathbf{r}_t \times \mathbf{v}_t\| / \|\mathbf{r}_t\|^2$ (`rad/s`).
pub fn icrf_to_lvlh_frame(
    target_pos_icrf_m: DVec3,
    target_vel_icrf_m_s: DVec3,
) -> Result<(DMat3, f64), RpoError> {
    if !target_pos_icrf_m.is_finite() || !target_vel_icrf_m_s.is_finite() {
        return Err(RpoError::NonFiniteInput);
    }
    let r_sq = target_pos_icrf_m.length_squared();
    if r_sq <= 1.0 {
        return Err(RpoError::InvalidOrbitalState);
    }
    let r_hat = target_pos_icrf_m / libm::sqrt(r_sq);
    let h_vec = target_pos_icrf_m.cross(target_vel_icrf_m_s);
    let h_sq = h_vec.length_squared();
    if !h_sq.is_finite() || h_sq <= 1.0e-12 {
        return Err(RpoError::InvalidOrbitalState);
    }
    let h_mag = libm::sqrt(h_sq);
    let h_hat = h_vec / h_mag;
    let v_raw = h_hat.cross(r_hat);
    let v_sq = v_raw.length_squared();
    if !v_sq.is_finite() || v_sq <= 1.0e-12 {
        return Err(RpoError::InvalidOrbitalState);
    }
    let v_hat = v_raw / libm::sqrt(v_sq);
    let rot_lvlh_to_icrf = DMat3::from_cols(v_hat, h_hat, r_hat);
    let omega_orb_rad_s = h_mag / r_sq;
    Ok((rot_lvlh_to_icrf.transpose(), omega_orb_rad_s))
}

/// Transforms chaser `(pos, vel)` relative to target from `ICRF` into rotating `LVLH`
/// coordinates, accounting for the exact rotating-frame transport rate
/// $\dot{\boldsymbol{\rho}}_{\text{LVLH}} = R_{\text{ICRF}\to\text{LVLH}}(\mathbf{v}_c - \mathbf{v}_t) - \boldsymbol{\omega}_{\text{orb}} \times \boldsymbol{\rho}_{\text{LVLH}}$.
pub fn icrf_to_lvlh_relative(
    target_pos_icrf_m: DVec3,
    target_vel_icrf_m_s: DVec3,
    chaser_pos_icrf_m: DVec3,
    chaser_vel_icrf_m_s: DVec3,
) -> Result<LvlhState, RpoError> {
    if !chaser_pos_icrf_m.is_finite() || !chaser_vel_icrf_m_s.is_finite() {
        return Err(RpoError::NonFiniteInput);
    }
    let (r_icrf_to_lvlh, omega_orb) = icrf_to_lvlh_frame(target_pos_icrf_m, target_vel_icrf_m_s)?;
    let pos_lvlh_m = r_icrf_to_lvlh * (chaser_pos_icrf_m - target_pos_icrf_m);
    let v_inert_lvlh = r_icrf_to_lvlh * (chaser_vel_icrf_m_s - target_vel_icrf_m_s);
    let omega_vec_lvlh = DVec3::new(0.0, omega_orb, 0.0);
    let vel_lvlh_m_s = v_inert_lvlh - omega_vec_lvlh.cross(pos_lvlh_m);
    Ok(LvlhState {
        pos_lvlh_m,
        vel_lvlh_m_s,
        mean_motion_rad_s: omega_orb,
    })
}

/// Transforms a rotating `LVLH` relative state back to chaser absolute `(pos_icrf_m, vel_icrf_m_s)`,
/// restoring the exact transport velocity $+\boldsymbol{\omega}_{\text{orb}} \times \boldsymbol{\rho}_{\text{LVLH}}$.
pub fn lvlh_to_icrf_relative(
    target_pos_icrf_m: DVec3,
    target_vel_icrf_m_s: DVec3,
    lvlh: &LvlhState,
) -> Result<(DVec3, DVec3), RpoError> {
    if !lvlh.pos_lvlh_m.is_finite()
        || !lvlh.vel_lvlh_m_s.is_finite()
        || !lvlh.mean_motion_rad_s.is_finite()
    {
        return Err(RpoError::NonFiniteInput);
    }
    let (r_icrf_to_lvlh, omega_orb) = icrf_to_lvlh_frame(target_pos_icrf_m, target_vel_icrf_m_s)?;
    let r_lvlh_to_icrf = r_icrf_to_lvlh.transpose();
    let omega = if lvlh.mean_motion_rad_s > 0.0 {
        lvlh.mean_motion_rad_s
    } else {
        omega_orb
    };
    let omega_vec_lvlh = DVec3::new(0.0, omega, 0.0);
    let chaser_pos = target_pos_icrf_m + r_lvlh_to_icrf * lvlh.pos_lvlh_m;
    let chaser_vel = target_vel_icrf_m_s
        + r_lvlh_to_icrf * (lvlh.vel_lvlh_m_s + omega_vec_lvlh.cross(lvlh.pos_lvlh_m));
    Ok((chaser_pos, chaser_vel))
}
