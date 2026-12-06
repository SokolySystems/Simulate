//! Observer-relative 3D thunderstorm & tropical cyclone geometry extraction and
//! cockpit windshield wiper kinematics.

use sim_geo::{Geodetic, UtcTime};
use sim_render::{HurricaneVisual, MAX_RENDER_STORM_CELLS, StormCellVisual, WindshieldWiperMode};
use sim_weather::{ConvectiveCell, TropicalCyclone, WeatherPhenomenon, WeatherWorld};

const METRES_PER_DEG_LAT: f64 = 111_320.0;
const WIPER_PARK_RAD: f32 = 0.10;
const WIPER_ARC_RAD: f32 = 1.42;

/// Live windshield wiper sweep and wake-clarity state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WiperKinematics {
    /// Selected operating mode (`Off`, `Intermittent`, `Slow`, `Fast`).
    pub mode: WindshieldWiperMode,
    /// Internal phase timer (`s`).
    pub phase_s: f32,
    /// Current articulated arm angle from lower park stop (`rad`).
    pub angle_rad: f32,
    /// Normalized blade travel (`0` parked .. `1` peak).
    pub sweep_norm: f32,
    /// Signed travel direction (`+1` ascending, `-1` returning, `0` parked).
    pub sweep_dir: f32,
    /// Residual wake clarity memory (`0..=1`) behind the blade.
    pub wake_strength: f32,
}

impl Default for WiperKinematics {
    fn default() -> Self {
        Self {
            mode: WindshieldWiperMode::Off,
            phase_s: 0.0,
            angle_rad: WIPER_PARK_RAD,
            sweep_norm: 0.0,
            sweep_dir: 0.0,
            wake_strength: 0.0,
        }
    }
}

impl WiperKinematics {
    /// Positions the wiper blade cleanly mid-sweep (or clears wake memory when `Off`).
    pub fn snap_mid_sweep(&mut self, mode: WindshieldWiperMode) {
        self.mode = mode;
        if mode == WindshieldWiperMode::Off {
            *self = Self::default();
        } else {
            self.phase_s = 0.42;
            self.sweep_norm = 0.62;
            self.angle_rad = WIPER_PARK_RAD + WIPER_ARC_RAD * self.sweep_norm;
            self.sweep_dir = 1.0;
            self.wake_strength = 0.94;
        }
    }

    /// Advances wiper arm motion and gradual re-wetting wake fade over `dt_s`.
    pub fn step(&mut self, dt_s: f32, wetting: f32) {
        if self.mode == WindshieldWiperMode::Off {
            if self.sweep_norm > 0.01 {
                self.sweep_norm = (self.sweep_norm - 2.2 * dt_s).max(0.0);
                self.angle_rad = WIPER_PARK_RAD + WIPER_ARC_RAD * self.sweep_norm;
                self.sweep_dir = -1.0;
            } else {
                self.sweep_norm = 0.0;
                self.angle_rad = WIPER_PARK_RAD;
                self.sweep_dir = 0.0;
            }
            let rewet = 0.25 + 0.55 * wetting;
            self.wake_strength = (self.wake_strength - rewet * dt_s).max(0.0);
            return;
        }

        let (period_s, active_frac) = match self.mode {
            WindshieldWiperMode::Off => (1.0, 0.0),
            WindshieldWiperMode::Intermittent => (3.4, 0.28),
            WindshieldWiperMode::Slow => (1.35, 1.0),
            WindshieldWiperMode::Fast => (0.68, 1.0),
        };
        self.phase_s = (self.phase_s + dt_s).rem_euclid(period_s);
        let cycle = self.phase_s / period_s;
        if cycle < active_frac {
            let u = cycle / active_frac.max(0.01);
            let tri = if u < 0.5 { u * 2.0 } else { (1.0 - u) * 2.0 };
            let smooth = tri * tri * (3.0 - 2.0 * tri);
            self.sweep_norm = smooth;
            self.angle_rad = WIPER_PARK_RAD + WIPER_ARC_RAD * smooth;
            self.sweep_dir = if u < 0.5 { 1.0 } else { -1.0 };
            self.wake_strength = (self.wake_strength + 3.8 * dt_s).clamp(0.0, 0.96);
        } else {
            self.sweep_norm = 0.0;
            self.angle_rad = WIPER_PARK_RAD;
            self.sweep_dir = 0.0;
            let rewet = 0.22 + 0.30 * wetting;
            self.wake_strength = (self.wake_strength - rewet * dt_s).max(0.35);
        }
    }
}

impl super::WeatherRig {
    /// Updates installed cockpit windshield hardware when switching aircraft and resets
    /// hardware toggles not physically present on that airframe.
    pub fn set_windshield_equipment(&mut self, equipment: sim_render::WindshieldEquipment) {
        if self.equipment != equipment {
            self.equipment = equipment;
            self.reset_epoch = self.reset_epoch.wrapping_add(1);
        }
        if !equipment.has_wiper {
            self.wiper = WiperKinematics::default();
        }
        if !equipment.has_clear_view_screen {
            self.clear_view_screen = false;
        }
        if !equipment.supports_rain_repellent {
            self.rain_repellent = false;
        }
    }

    /// Bumps the stateful windshield simulation epoch so particles warm-start freshly.
    pub fn bump_reset_epoch(&mut self) {
        self.reset_epoch = self.reset_epoch.wrapping_add(1);
    }

    /// Cycles the cockpit mechanical windshield wiper (`Off -> Int -> Slow -> Fast -> Off`),
    /// or remains `Off` when the current aircraft has no wiper installed.
    pub fn cycle_wiper_mode(&mut self) -> WindshieldWiperMode {
        if !self.equipment.has_wiper {
            self.wiper = WiperKinematics::default();
            return WindshieldWiperMode::Off;
        }
        self.wiper.mode = self.wiper.mode.cycle_next();
        self.wiper.mode
    }

    /// Explicitly configures windshield clear-view devices (and snaps wiper mid-sweep for inspection).
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "showcase snapshot setup")
    )]
    pub fn configure_windshield_devices(
        &mut self,
        wiper_mode: WindshieldWiperMode,
        clear_view_screen: bool,
        rain_repellent: bool,
        defrost_progress: f32,
        snap_mid_sweep: bool,
    ) {
        self.clear_view_screen = self.equipment.has_clear_view_screen && clear_view_screen;
        self.rain_repellent = self.equipment.supports_rain_repellent && rain_repellent;
        self.defrost_progress = if self.equipment.has_defroster {
            defrost_progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let gated_wiper = if self.equipment.has_wiper {
            wiper_mode
        } else {
            WindshieldWiperMode::Off
        };
        if snap_mid_sweep && self.equipment.has_wiper {
            self.wiper.snap_mid_sweep(gated_wiper);
        } else if self.equipment.has_wiper {
            self.wiper.mode = gated_wiper;
        } else {
            self.wiper = WiperKinematics::default();
        }
    }

    /// Toggles the spinning heated Clear View Screen optical disc (no-op if not installed).
    pub fn toggle_clear_view_screen(&mut self) -> bool {
        if !self.equipment.has_clear_view_screen {
            self.clear_view_screen = false;
            return false;
        }
        self.clear_view_screen = !self.clear_view_screen;
        self.clear_view_screen
    }

    /// Toggles hydrophobic pneumatic windshield rain repellent.
    pub fn toggle_rain_repellent(&mut self) -> bool {
        if !self.equipment.supports_rain_repellent {
            self.rain_repellent = false;
            return false;
        }
        self.rain_repellent = !self.rain_repellent;
        self.rain_repellent
    }
}

/// Extracts observer-relative 3D thunderstorm towers (`<= 90 km`) and the nearest hurricane
/// eyewall volume (`<= 250 km`) from [`WeatherWorld::phenomena`].
#[must_use]
pub(super) fn extract_visual_phenomena(
    world: &WeatherWorld,
    pos: &Geodetic,
    utc: UtcTime,
    sim_time_s: f32,
) -> (
    [StormCellVisual; MAX_RENDER_STORM_CELLS],
    u32,
    HurricaneVisual,
) {
    let mut candidates: Vec<(f64, StormCellVisual)> = Vec::new();
    let mut hurricane = HurricaneVisual::NONE;
    let mut best_cane_dist = f64::INFINITY;
    let obs_lat_deg = pos.lat_rad.to_degrees();
    let obs_lon_deg = pos.lon_rad.to_degrees();
    let cos_lat = pos.lat_rad.cos().abs().max(0.1);
    let t_utc = utc.unix_seconds();

    for p in &world.phenomena {
        match p {
            WeatherPhenomenon::ConvectiveCell(c) => {
                if let Some((dist, vis)) =
                    cell_visual(c, obs_lat_deg, obs_lon_deg, cos_lat, t_utc, sim_time_s)
                {
                    candidates.push((dist, vis));
                }
            }
            WeatherPhenomenon::TropicalCyclone(tc) => {
                if let Some((dist, vis)) =
                    cyclone_visual(tc, obs_lat_deg, obs_lon_deg, cos_lat, t_utc)
                    && dist < best_cane_dist
                {
                    best_cane_dist = dist;
                    hurricane = vis;
                }
            }
            WeatherPhenomenon::SquallLine(_)
            | WeatherPhenomenon::Microburst(_)
            | WeatherPhenomenon::DustStorm(_) => {}
        }
    }

    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut storms = [StormCellVisual::NONE; MAX_RENDER_STORM_CELLS];
    let mut storm_count = 0_u32;
    for (dst, (_, src)) in storms.iter_mut().zip(candidates) {
        *dst = src;
        storm_count = storm_count.wrapping_add(1);
    }
    (storms, storm_count, hurricane)
}

fn cell_visual(
    c: &ConvectiveCell,
    obs_lat_deg: f64,
    obs_lon_deg: f64,
    cos_lat: f64,
    t_utc: f64,
    sim_time_s: f32,
) -> Option<(f64, StormCellVisual)> {
    let dt = t_utc - c.reference_utc_s;
    let c_lat = c.center_lat_deg + c.velocity_ned_m_s[0] * dt / METRES_PER_DEG_LAT;
    let c_lon = c.center_lon_deg + c.velocity_ned_m_s[1] * dt / (METRES_PER_DEG_LAT * cos_lat);
    let dn = (c_lat - obs_lat_deg) * METRES_PER_DEG_LAT;
    let de = (c_lon - obs_lon_deg) * METRES_PER_DEG_LAT * cos_lat;
    let dist = de.hypot(dn);
    if dist > 95_000.0 {
        return None;
    }
    let vel_mag = c.velocity_ned_m_s[1].hypot(c.velocity_ned_m_s[0]);
    let anvil_dir = if vel_mag > 0.5 {
        [
            (c.velocity_ned_m_s[1] / vel_mag) as f32,
            (c.velocity_ned_m_s[0] / vel_mag) as f32,
        ]
    } else {
        [0.85, 0.52]
    };
    let pulse = if c.lightning_flash_rate_per_min > 15.0 {
        let wave = 0.78 + 0.22 * (sim_time_s * 3.1).sin().abs();
        (wave * ((c.lightning_flash_rate_per_min / 22.0) as f32).clamp(0.70, 1.35))
            .clamp(0.75, 1.35)
    } else if c.lightning_flash_rate_per_min > 0.5 {
        let wave = ((sim_time_s * 2.1).sin() * (sim_time_s * 5.7 + 0.8).cos()).max(0.0);
        let active = (0.35 + 0.65 * wave.powi(3))
            * ((c.lightning_flash_rate_per_min / 18.0) as f32).clamp(0.25, 1.2);
        active.clamp(0.0, 1.35)
    } else {
        0.0
    };
    Some((
        dist,
        StormCellVisual {
            center_en_m: [de as f32, dn as f32],
            base_m: c.base_m as f32,
            top_m: c.top_m as f32,
            core_radius_m: c.core_radius_m as f32,
            anvil_radius_m: (c.core_radius_m * 2.35) as f32,
            precip_shaft_intensity: ((c.peak_precip_mm_h / 45.0) as f32).clamp(0.25, 1.0),
            lightning_glow: pulse,
            anvil_dir_en: anvil_dir,
        },
    ))
}

fn cyclone_visual(
    tc: &TropicalCyclone,
    obs_lat_deg: f64,
    obs_lon_deg: f64,
    cos_lat: f64,
    t_utc: f64,
) -> Option<(f64, HurricaneVisual)> {
    let dt = t_utc - tc.reference_utc_s;
    let e_lat = tc.eye_lat_lon[0] + tc.motion_ned_m_s[0] * dt / METRES_PER_DEG_LAT;
    let e_lon = tc.eye_lat_lon[1] + tc.motion_ned_m_s[1] * dt / (METRES_PER_DEG_LAT * cos_lat);
    let dn = (e_lat - obs_lat_deg) * METRES_PER_DEG_LAT;
    let de = (e_lon - obs_lon_deg) * METRES_PER_DEG_LAT * cos_lat;
    let dist = de.hypot(dn);
    if dist > tc.outer_radius_m + 60_000.0 {
        return None;
    }
    Some((
        dist,
        HurricaneVisual {
            active: true,
            eye_en_m: [de as f32, dn as f32],
            eyewall_radius_m: tc.radius_max_wind_m as f32,
            outer_radius_m: tc.outer_radius_m as f32,
            top_m: 8_400.0,
            intensity: ((tc.peak_wind_m_s / 48.0) as f32).clamp(0.45, 1.0),
            spin_sign: if tc.northern_hemisphere { 1.0 } else { -1.0 },
        },
    ))
}
