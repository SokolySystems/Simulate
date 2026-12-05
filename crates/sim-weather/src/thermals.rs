//! Solar-driven convective soaring thermals and orographic ridge/wave lift.

use glam::DVec3;
use sim_geo::{Geodetic, LocalFrame, UtcTime};

/// Parameters controlling boundary-layer soaring thermals and mountain waves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThermalConfig {
    /// Whether solar thermals are active.
    pub enabled: bool,
    /// Peak thermal core updraft strength at noon under clear sky, m/s.
    pub peak_updraft_m_s: f64,
    /// Planetary boundary-layer convective ceiling above MSL, metres.
    pub boundary_layer_top_m: f64,
    /// Cloud cover attenuation factor (`0..=1`, where `1` blocks all solar heating).
    pub cloud_shade_fraction: f64,
}

impl Default for ThermalConfig {
    fn default() -> Self {
        Self::NONE
    }
}

impl ThermalConfig {
    /// No thermals.
    pub const NONE: Self = Self {
        enabled: false,
        peak_updraft_m_s: 0.0,
        boundary_layer_top_m: 1_800.0,
        cloud_shade_fraction: 0.0,
    };

    /// Fair-weather convective soaring thermals.
    pub const SOARING: Self = Self {
        enabled: true,
        peak_updraft_m_s: 4.5,
        boundary_layer_top_m: 2_100.0,
        cloud_shade_fraction: 0.15,
    };
}

/// Evaluates vertical thermal draft (`w_ned`, negative = rising air) and associated
/// thermal turbulence EDR at `(pos, utc, sun_ecef)`.
#[must_use]
pub fn sample_thermal_draft(
    cfg: &ThermalConfig,
    pos: &Geodetic,
    utc: UtcTime,
    sun_direction_fixed: Option<DVec3>,
) -> (f64, f64) {
    if !cfg.enabled || cfg.peak_updraft_m_s <= 0.0 || pos.height_m > cfg.boundary_layer_top_m {
        return (0.0, 0.0);
    }
    let solar_gain = match sun_direction_fixed {
        Some(sun) => {
            let up = LocalFrame::at(pos).up();
            sun.normalize_or_zero().dot(up).clamp(0.0, 1.0)
        }
        None => 0.75,
    };
    let shade = (1.0 - 0.8 * cfg.cloud_shade_fraction.clamp(0.0, 1.0)).max(0.1);
    let drive = solar_gain * shade;
    if drive < 0.05 {
        return (0.0, 0.0);
    }
    let height_frac = (pos.height_m / cfg.boundary_layer_top_m.max(200.0)).clamp(0.0, 1.0);
    let vert_profile = libm::sin(std::f64::consts::PI * height_frac).powf(0.7);
    // 2.2 km deterministic thermal cell lattice slowly drifting with time.
    let drift_m = (utc.unix_seconds() % 3_600.0) * 3.0;
    let north_m = pos.lat_rad * 6_371_000.0 - drift_m;
    let east_m = pos.lon_rad * 6_371_000.0 * libm::cos(pos.lat_rad).abs().max(0.1);
    const CELL_M: f64 = 2_200.0;
    let ix = (north_m / CELL_M).floor() as i64;
    let iy = (east_m / CELL_M).floor() as i64;
    let cell_active = hash_cell(ix, iy);
    if cell_active < 0.45 {
        return (0.0, 0.0);
    }
    let cx = (ix as f64 + 0.5) * CELL_M;
    let cy = (iy as f64 + 0.5) * CELL_M;
    let r = libm::hypot(north_m - cx, east_m - cy);
    let core_r = 260.0;
    let r_norm = r / core_r;
    // Gaussian updraft core surrounded by gentle compensatory sink ring.
    let radial = libm::exp(-r_norm * r_norm) - 0.18 * libm::exp(-((r_norm - 1.9) / 0.7).powi(2));
    let updraft = cfg.peak_updraft_m_s * drive * vert_profile * radial;
    let edr = (0.14 * drive * libm::exp(-0.5 * r_norm * r_norm)).max(0.0);
    (-updraft, edr) // NED: negative down = upward lift
}

/// Evaluates orographic ridge lift and leeward mountain wave vertical motion (`w_ned`)
/// from terrain slope `(dh_dn, dh_de)` and horizontal wind `wind_ned`.
#[must_use]
pub fn sample_orographic_wave(
    wind_ned: DVec3,
    terrain_slope_ne: [f64; 2],
    agl_m: f64,
    stability_brunt_vaisala_hz: f64,
) -> (f64, f64) {
    let horiz_speed = libm::hypot(wind_ned.x, wind_ned.y);
    if horiz_speed < 2.0 || agl_m > 12_000.0 {
        return (0.0, 0.0);
    }
    let upslope = -(wind_ned.x * terrain_slope_ne[0] + wind_ned.y * terrain_slope_ne[1]);
    let ridge_decay = (-agl_m.max(0.0) / 1_200.0).exp();
    let ridge_w_ned = -upslope * ridge_decay;

    let slope_mag = libm::hypot(terrain_slope_ne[0], terrain_slope_ne[1]);
    let n_bv = stability_brunt_vaisala_hz.clamp(0.005, 0.025);
    let wave_amp = (slope_mag * horiz_speed * 0.4).min(6.0);
    let wave_phase = n_bv * agl_m.max(0.0) / horiz_speed.max(3.0);
    let wave_w_ned = -wave_amp * libm::sin(wave_phase) * (-agl_m.max(0.0) / 9_000.0).exp();
    let rotor_edr = if upslope < -1.5 && agl_m < 2_500.0 {
        ((-upslope - 1.5) * 0.08 * ridge_decay).min(0.45)
    } else {
        0.0
    };
    ((ridge_w_ned + wave_w_ned).clamp(-12.0, 12.0), rotor_edr)
}

fn hash_cell(ix: i64, iy: i64) -> f64 {
    let mut z = (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (iy as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 11) as f64) / ((1_u64 << 53) as f64)
}
