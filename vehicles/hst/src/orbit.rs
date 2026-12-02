//! Real Hubble Space Telescope (`NORAD 20580`, `COSPAR 1990-037B`) orbital state at
//! epoch `2026-11-28T11:26:40.614144Z` and reboost target orbit builder.
//!
//! ## Provenance
//! Public CelesTrak GP mean orbital elements for `HST` (`NORAD CAT ID 20580`, `COSPAR 1990-037B`)
//! at UTC epoch `2026-11-28T11:26:40.614144Z`:
//! - `mean_motion = 15.32440404 rev/day`
//! - `eccentricity = 0.0002313`
//! - `inclination = 28.4746 deg`
//! - `raan = 36.2839 deg`
//! - `arg_perigee = 166.4627 deg`
//! - `mean_anomaly = 193.6031 deg`
//!
//! All transcendental calculations use pure-Rust `libm` so native and `wasm32` targets
//! produce bit-identical state vectors.

use core::f64::consts::TAU;

use glam::{DMat3, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use sim_geo::{BodyEllipsoid, UtcTime};
use sim_orbital::{
    ContinuousPlantState, NaifId, TdbEpoch, TimeError, TimeScaleCatalog, quat_normalize_portable,
};

/// NORAD catalog identifier for the Hubble Space Telescope.
pub const HST_NORAD_ID: u32 = 20_580;

/// COSPAR international designator for the Hubble Space Telescope (`1990-037B`).
pub const HST_COSPAR_ID: &str = "1990-037B";

/// CelesTrak GP element epoch in ISO-8601 UTC.
pub const HST_GP_EPOCH_ISO_UTC: &str = "2026-11-28T11:26:40.614144Z";

/// CelesTrak GP element epoch (`2026-11-28T11:26:40.614144Z`) in Unix seconds (`s`).
pub const HST_GP_EPOCH_UNIX_S: f64 = 1_795_865_200.614_144;

/// CelesTrak GP mean motion $n$ (`rev/day`).
pub const HST_GP_MEAN_MOTION_REV_DAY: f64 = 15.324_404_04;

/// CelesTrak GP eccentricity $e$ (dimensionless).
pub const HST_GP_ECCENTRICITY: f64 = 0.000_231_3;

/// CelesTrak GP inclination $i$ (`deg`).
pub const HST_GP_INCLINATION_DEG: f64 = 28.474_6;

/// CelesTrak GP right ascension of the ascending node $\Omega$ (`deg`).
pub const HST_GP_RAAN_DEG: f64 = 36.283_9;

/// CelesTrak GP argument of perigee $\omega$ (`deg`).
pub const HST_GP_ARG_PERIGEE_DEG: f64 = 166.462_7;

/// CelesTrak GP mean anomaly $M$ (`deg`).
pub const HST_GP_MEAN_ANOMALY_DEG: f64 = 193.603_1;

const SECONDS_PER_DAY: f64 = 86_400.0;
const EARTH_MU_M3_S2: f64 = BodyEllipsoid::WGS84.mu_m3_s2;
const EARTH_EQ_RADIUS_M: f64 = BodyEllipsoid::WGS84.semi_major_m;

/// Osculating Keplerian and apsis summary of an Earth-centered `HST` state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HstOrbitSummary {
    /// Semi-major axis $a$ (`m`).
    pub semi_major_axis_m: f64,
    /// Orbital eccentricity $e$ (dimensionless).
    pub eccentricity: f64,
    /// Orbital inclination $i$ (`deg`).
    pub inclination_deg: f64,
    /// Right ascension of the ascending node $\Omega$ (`deg`).
    pub raan_deg: f64,
    /// Argument of perigee $\omega$ (`deg`).
    pub arg_perigee_deg: f64,
    /// True anomaly $\nu$ (`deg`).
    pub true_anomaly_deg: f64,
    /// Perigee altitude above WGS84 equatorial radius (`m`).
    pub perigee_altitude_m: f64,
    /// Apogee altitude above WGS84 equatorial radius (`m`).
    pub apogee_altitude_m: f64,
    /// Mean altitude $a - R_{\text{eq}}$ above WGS84 equatorial radius (`m`).
    pub mean_altitude_m: f64,
    /// Keplerian orbital period $T = 2\pi\sqrt{a^3/\mu}$ (`s`).
    pub period_s: f64,
}

/// Converts [`HST_GP_EPOCH_UNIX_S`] (`2026-11-28T11:26:40.614144Z`) to [`TdbEpoch`] via the
/// built-in NAIF leap-second kernel.
pub fn hst_gp_epoch() -> Result<TdbEpoch, TimeError> {
    let scales = TimeScaleCatalog::builtin()?;
    scales.utc_to_tdb(UtcTime::from_unix_seconds(HST_GP_EPOCH_UNIX_S))
}

/// Constructs the initial Earth-centered `ICRF` [`ContinuousPlantState`] for `HST` at epoch
/// `2026-11-28T11:26:40.614144Z` from the CelesTrak `NORAD 20580` Keplerian parameters.
///
/// Attitude initializes with `+Y` (`+V1` optical axis) aligned with local orbital zenith and
/// `+X` (`+V2` SA3 drive axis) along the orbit normal (`+h`), matching nominal zenith-safe pointing.
#[must_use]
pub fn hst_initial_plant_state() -> ContinuousPlantState {
    let n_rad_s = HST_GP_MEAN_MOTION_REV_DAY * TAU / SECONDS_PER_DAY;
    let a_m = libm::cbrt(EARTH_MU_M3_S2 / (n_rad_s * n_rad_s));
    let nu_rad = solve_true_anomaly_rad(HST_GP_MEAN_ANOMALY_DEG.to_radians(), HST_GP_ECCENTRICITY);
    keplerian_to_plant_state(
        a_m,
        HST_GP_ECCENTRICITY,
        HST_GP_INCLINATION_DEG.to_radians(),
        HST_GP_RAAN_DEG.to_radians(),
        HST_GP_ARG_PERIGEE_DEG.to_radians(),
        nu_rad,
    )
}

/// Constructs a circularized reboost target [`ContinuousPlantState`] at `target_alt_m` (`m` above
/// WGS84 equatorial radius) preserving `HST`'s orbital plane `(i = 28.4746 deg, RAAN = 36.2839 deg)`.
#[must_use]
pub fn hst_reboost_target_orbit(target_alt_m: f64) -> ContinuousPlantState {
    let a_m = EARTH_EQ_RADIUS_M + target_alt_m.max(150_000.0);
    let u_rad = (HST_GP_ARG_PERIGEE_DEG + HST_GP_MEAN_ANOMALY_DEG).to_radians();
    keplerian_to_plant_state(
        a_m,
        0.0,
        HST_GP_INCLINATION_DEG.to_radians(),
        HST_GP_RAAN_DEG.to_radians(),
        0.0,
        u_rad,
    )
}

/// Computes osculating Keplerian elements and perigee/apogee altitudes for an Earth-centered `HST` state.
#[must_use]
pub fn hst_orbit_summary(state: &ContinuousPlantState) -> HstOrbitSummary {
    let r = state.pos_rel_icrf_m;
    let v = state.vel_rel_icrf_m_s;
    let r_mag = libm::sqrt(r.length_squared()).max(1.0);
    let v_sq = v.length_squared();
    let mu = EARTH_MU_M3_S2;

    let energy = 0.5 * v_sq - mu / r_mag;
    let semi_major_axis_m = -mu / (2.0 * energy);
    let h_vec = r.cross(v);
    let h_mag = libm::sqrt(h_vec.length_squared()).max(1.0);

    let e_vec = ((v_sq - mu / r_mag) * r - r.dot(v) * v) / mu;
    let eccentricity = libm::sqrt(e_vec.length_squared());
    let inc_rad = libm::acos((h_vec.z / h_mag).clamp(-1.0, 1.0));

    let n_vec = DVec3::Z.cross(h_vec);
    let n_mag = libm::sqrt(n_vec.length_squared());
    let raan_rad = if n_mag > 1.0e-9 {
        wrap_0_tau(libm::atan2(n_vec.y, n_vec.x))
    } else {
        0.0
    };
    let argp_rad = if n_mag > 1.0e-9 && eccentricity > 1.0e-9 {
        let cos_w = (n_vec.dot(e_vec) / (n_mag * eccentricity)).clamp(-1.0, 1.0);
        let w = libm::acos(cos_w);
        if e_vec.z < 0.0 { TAU - w } else { w }
    } else {
        0.0
    };
    let nu_rad = if eccentricity > 1.0e-9 {
        let cos_nu = (e_vec.dot(r) / (eccentricity * r_mag)).clamp(-1.0, 1.0);
        let nu = libm::acos(cos_nu);
        if r.dot(v) < 0.0 { TAU - nu } else { nu }
    } else if n_mag > 1.0e-9 {
        let cos_u = (n_vec.dot(r) / (n_mag * r_mag)).clamp(-1.0, 1.0);
        let u = libm::acos(cos_u);
        if r.z < 0.0 { TAU - u } else { u }
    } else {
        wrap_0_tau(libm::atan2(r.y, r.x))
    };

    let perigee_altitude_m = semi_major_axis_m * (1.0 - eccentricity) - EARTH_EQ_RADIUS_M;
    let apogee_altitude_m = semi_major_axis_m * (1.0 + eccentricity) - EARTH_EQ_RADIUS_M;
    let period_s =
        TAU * libm::sqrt((semi_major_axis_m * semi_major_axis_m * semi_major_axis_m) / mu);

    HstOrbitSummary {
        semi_major_axis_m,
        eccentricity,
        inclination_deg: inc_rad.to_degrees(),
        raan_deg: raan_rad.to_degrees(),
        arg_perigee_deg: argp_rad.to_degrees(),
        true_anomaly_deg: nu_rad.to_degrees(),
        perigee_altitude_m,
        apogee_altitude_m,
        mean_altitude_m: semi_major_axis_m - EARTH_EQ_RADIUS_M,
        period_s,
    }
}

fn solve_true_anomaly_rad(mean_anom_rad: f64, ecc: f64) -> f64 {
    let m = wrap_0_tau(mean_anom_rad);
    let mut e_anom = m + ecc * libm::sin(m);
    let mut iter = 0_u32;
    while iter < 16 {
        let f = e_anom - ecc * libm::sin(e_anom) - m;
        let fp = 1.0 - ecc * libm::cos(e_anom);
        let de = -f / fp;
        e_anom += de;
        if de.abs() < 1.0e-14 {
            break;
        }
        iter = iter.wrapping_add(1);
    }
    let half_e = 0.5 * e_anom;
    let sy = libm::sqrt(1.0 + ecc) * libm::sin(half_e);
    let cx = libm::sqrt(1.0 - ecc) * libm::cos(half_e);
    wrap_0_tau(2.0 * libm::atan2(sy, cx))
}

fn keplerian_to_plant_state(
    a_m: f64,
    ecc: f64,
    inc_rad: f64,
    raan_rad: f64,
    argp_rad: f64,
    nu_rad: f64,
) -> ContinuousPlantState {
    let p_m = a_m * (1.0 - ecc * ecc);
    let (sin_nu, cos_nu) = libm::sincos(nu_rad);
    let r_mag = p_m / (1.0 + ecc * cos_nu);
    let r_pqw = DVec3::new(r_mag * cos_nu, r_mag * sin_nu, 0.0);
    let v_scale = libm::sqrt(EARTH_MU_M3_S2 / p_m);
    let v_pqw = DVec3::new(-v_scale * sin_nu, v_scale * (ecc + cos_nu), 0.0);

    let (so, co) = libm::sincos(raan_rad);
    let (si, ci) = libm::sincos(inc_rad);
    let (sw, cw) = libm::sincos(argp_rad);
    let r_pqw_to_icrf = DMat3::from_cols(
        DVec3::new(co * cw - so * sw * ci, so * cw + co * sw * ci, sw * si),
        DVec3::new(-co * sw - so * cw * ci, -so * sw + co * cw * ci, cw * si),
        DVec3::new(so * si, -co * si, ci),
    );
    let pos_icrf = r_pqw_to_icrf * r_pqw;
    let vel_icrf = r_pqw_to_icrf * v_pqw;

    // Zenith-aligned telescope optical axis (+Y = +r_hat), SA3 drive (+X = +h_hat), +Z = X cross Y.
    let y_body = pos_icrf / libm::sqrt(pos_icrf.length_squared()).max(1.0);
    let h_icrf = pos_icrf.cross(vel_icrf);
    let x_body = h_icrf / libm::sqrt(h_icrf.length_squared()).max(1.0);
    let z_body = x_body.cross(y_body);
    let q_body_to_icrf =
        quat_normalize_portable(DQuat::from_mat3(&DMat3::from_cols(x_body, y_body, z_body)));

    ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: pos_icrf,
        vel_rel_icrf_m_s: vel_icrf,
        q_body_to_icrf,
        omega_body_rad_s: DVec3::ZERO,
        propellant_mass_kg: 0.0,
        h_rw_body_nms: DVec3::ZERO,
    }
}

fn wrap_0_tau(ang_rad: f64) -> f64 {
    let r = libm::fmod(ang_rad, TAU);
    if r < 0.0 { r + TAU } else { r }
}
