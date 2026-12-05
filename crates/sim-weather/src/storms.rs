//! Extensible mesoscale & convective storm phenomena: supercell thunderstorms,
//! squall lines, Oseguera-Bowles microbursts, Holland tropical cyclones, and
//! planetary dust storms (Earth haboobs & Mars storms).

use glam::DVec3;
use serde::{Deserialize, Serialize};
use sim_atmosphere::{CLEAR_RADAR_DBZ, PrecipitationKind};

mod eval;

pub use eval::{evaluate_phenomena, phenomenon_cloud_layers};

/// Lifecycle stage of a convective storm cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StormLifecycle {
    /// Developing cumulus stage (updraft dominated).
    ToweringCumulus,
    /// Mature storm (updraft + precip-loaded downdraft + anvil + lightning).
    Mature,
    /// Dissipating stratiform/downdraft decay.
    Dissipating,
}

/// Supercell / multicell convective thunderstorm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConvectiveCell {
    /// Anchor latitude at `reference_utc_s`, degrees.
    pub center_lat_deg: f64,
    /// Anchor longitude at `reference_utc_s`, degrees.
    pub center_lon_deg: f64,
    /// Reference epoch for advection, Unix seconds.
    pub reference_utc_s: f64,
    /// Advection velocity `(north, east, 0)` m/s.
    pub velocity_ned_m_s: [f64; 3],
    /// Core radius, metres.
    pub core_radius_m: f64,
    /// Cloud base MSL, metres.
    pub base_m: f64,
    /// Cloud top / overshooting top MSL, metres.
    pub top_m: f64,
    /// Peak updraft speed, m/s (`> 0`).
    pub peak_updraft_m_s: f64,
    /// Peak precip downdraft speed, m/s (`> 0`).
    pub peak_downdraft_m_s: f64,
    /// Peak liquid/ice water content in core, `kg/m³`.
    pub peak_lwc_kg_m3: f64,
    /// Peak rain/hail rate, `mm/h`.
    pub peak_precip_mm_h: f64,
    /// Hail fraction (`0..=1`).
    pub hail_intensity: f64,
    /// Lightning flash rate, flashes/min.
    pub lightning_flash_rate_per_min: f64,
    /// Cell lifecycle phase.
    pub lifecycle: StormLifecycle,
}

/// Moving convective squall line between endpoints `start_lat_lon` and `end_lat_lon`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SquallLine {
    /// Start `(lat_deg, lon_deg)` at `reference_utc_s`.
    pub start_lat_lon: [f64; 2],
    /// End `(lat_deg, lon_deg)` at `reference_utc_s`.
    pub end_lat_lon: [f64; 2],
    /// Reference epoch, Unix seconds.
    pub reference_utc_s: f64,
    /// Line propagation velocity `(north, east, 0)` m/s.
    pub velocity_ned_m_s: [f64; 3],
    /// Convective half-width across line normal, metres.
    pub half_width_m: f64,
    /// Cloud base, metres MSL.
    pub base_m: f64,
    /// Cloud top, metres MSL.
    pub top_m: f64,
    /// Gust front outflow surge speed, m/s.
    pub gust_front_m_s: f64,
    /// Peak rain rate in convective core, `mm/h`.
    pub peak_precip_mm_h: f64,
    /// Lightning flash rate, flashes/min.
    pub lightning_flash_rate_per_min: f64,
}

/// Analytical Oseguera-Bowles / Vicroy vortex-ring microburst windshear hazard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Microburst {
    /// Downburst shaft center `(lat_deg, lon_deg)`.
    pub center_lat_lon: [f64; 2],
    /// Reference epoch, Unix seconds.
    pub reference_utc_s: f64,
    /// Active duration window, seconds.
    pub duration_s: f64,
    /// Outflow radius `R_p` (distance to peak horizontal outflow), metres.
    pub radius_m: f64,
    /// Top height of downburst column MSL, metres.
    pub top_m: f64,
    /// Peak horizontal outflow speed, m/s.
    pub peak_outflow_m_s: f64,
    /// Peak vertical downdraft speed, m/s.
    pub peak_downdraft_m_s: f64,
    /// Wet microburst rain rate, `mm/h` (`0` for dry virga microburst).
    pub rain_rate_mm_h: f64,
}

/// Holland B-parameter tropical cyclone / hurricane vortex.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TropicalCyclone {
    /// Eye center `(lat_deg, lon_deg)` at `reference_utc_s`.
    pub eye_lat_lon: [f64; 2],
    /// Reference epoch, Unix seconds.
    pub reference_utc_s: f64,
    /// Steering motion `(north, east, 0)` m/s.
    pub motion_ned_m_s: [f64; 3],
    /// Radius of maximum winds (eyewall), metres.
    pub radius_max_wind_m: f64,
    /// Outer gale extent, metres.
    pub outer_radius_m: f64,
    /// Central eye sea-level pressure drop below ambient (`> 0`), pascals.
    pub pressure_drop_pa: f64,
    /// Peak 10 m / boundary-layer sustained wind at eyewall, m/s.
    pub peak_wind_m_s: f64,
    /// Holland B shape parameter (`1.0 ..= 2.5`).
    pub holland_b: f64,
    /// Northern hemisphere flag (`true` = counter-clockwise).
    pub northern_hemisphere: bool,
}

/// Mesoscale or planetary dust storm (Earth haboob or Martian dust storm).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DustStorm {
    /// Center `(lat_deg, lon_deg)` at `reference_utc_s`.
    pub center_lat_lon: [f64; 2],
    /// Reference epoch, Unix seconds.
    pub reference_utc_s: f64,
    /// Advection `(north, east, 0)` m/s.
    pub velocity_ned_m_s: [f64; 3],
    /// Horizontal radius, metres.
    pub radius_m: f64,
    /// Dust plume ceiling, metres MSL.
    pub top_m: f64,
    /// Peak dust optical depth (`tau`).
    pub peak_optical_depth: f64,
    /// Gusty outflow speed, m/s.
    pub gust_m_s: f64,
}

/// Extensible weather phenomenon active inside a [`crate::WeatherWorld`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WeatherPhenomenon {
    /// Supercell or single-cell thunderstorm.
    ConvectiveCell(ConvectiveCell),
    /// Linear convective squall line with gust front.
    SquallLine(SquallLine),
    /// Low-level downburst windshear cell.
    Microburst(Microburst),
    /// Tropical cyclone / hurricane.
    TropicalCyclone(TropicalCyclone),
    /// Regional dust storm / haboob.
    DustStorm(DustStorm),
}

/// Additive weather deltas accumulated from active [`WeatherPhenomenon`] items.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormDelta {
    /// Wind perturbation (NED), m/s.
    pub wind_ned_m_s: DVec3,
    /// Additional gust vector (NED), m/s.
    pub gust_ned_m_s: DVec3,
    /// Pressure perturbation, pascals (negative in cyclone eye/troughs).
    pub pressure_delta_pa: f64,
    /// Temperature perturbation, kelvin (cold pool vs warm eye).
    pub temp_delta_k: f64,
    /// Additional turbulence EDR (`m^(2/3)/s`).
    pub turbulence_edr: f64,
    /// Additional LWC, `kg/m³`.
    pub lwc_kg_m3: f64,
    /// Additional IWC, `kg/m³`.
    pub iwc_kg_m3: f64,
    /// Precipitation rate, `mm/h`.
    pub precip_rate_mm_h: f64,
    /// Dominant precipitation species.
    pub precip_kind: PrecipitationKind,
    /// Equivalent radar reflectivity, dBZ.
    pub radar_dbz: f64,
    /// Additional aerosol/dust optical depth.
    pub aerosol_od: f64,
    /// Lightning flash rate, flashes/min.
    pub lightning_flash_rate: f64,
    /// Extra CAPE proxy, J/kg.
    pub cape_j_kg: f64,
}

impl Default for StormDelta {
    fn default() -> Self {
        Self {
            wind_ned_m_s: DVec3::ZERO,
            gust_ned_m_s: DVec3::ZERO,
            pressure_delta_pa: 0.0,
            temp_delta_k: 0.0,
            turbulence_edr: 0.0,
            lwc_kg_m3: 0.0,
            iwc_kg_m3: 0.0,
            precip_rate_mm_h: 0.0,
            precip_kind: PrecipitationKind::None,
            radar_dbz: CLEAR_RADAR_DBZ,
            aerosol_od: 0.0,
            lightning_flash_rate: 0.0,
            cape_j_kg: 0.0,
        }
    }
}
