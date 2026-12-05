//! Atmospheric weather, turbulence, icing, precipitation, and optical-depth
//! fields carried inside [`crate::AtmosphereSample`].

use glam::DVec3;

/// Default clear-sky atmospheric visibility, metres.
pub const DEFAULT_VISIBILITY_M: f64 = 100_000.0;

/// Instantaneous local weather state at one atmospheric sample point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherState {
    /// Peak-or-instantaneous wind gust vector (north-east-down, m/s).
    pub gust_ned_m_s: DVec3,
    /// Eddy dissipation rate (`m^(2/3)/s`, cube root of epsilon), `>= 0`.
    pub turbulence_edr: f64,
    /// Relative humidity in `0.0..=1.0`.
    pub relative_humidity: f64,
    /// Supercooled / cloud liquid water content, `kg/m^3`.
    pub liquid_water_content_kg_m3: f64,
    /// Cloud droplet median volumetric diameter, micrometres.
    pub median_volumetric_diameter_um: f64,
    /// Surface/column precipitation rate, `mm/h`.
    pub precip_rate_mm_h: f64,
    /// Meteorological optical visibility, metres.
    pub visibility_m: f64,
    /// Column aerosol / dust optical depth (dimensionless; e.g., Martian dust).
    pub dust_optical_depth: f64,
}

impl WeatherState {
    /// Dry, calm, clear-sky weather with `100 km` visibility and zero dust.
    pub const CLEAR: Self = Self {
        gust_ned_m_s: DVec3::ZERO,
        turbulence_edr: 0.0,
        relative_humidity: 0.0,
        liquid_water_content_kg_m3: 0.0,
        median_volumetric_diameter_um: 0.0,
        precip_rate_mm_h: 0.0,
        visibility_m: DEFAULT_VISIBILITY_M,
        dust_optical_depth: 0.0,
    };
}

impl Default for WeatherState {
    fn default() -> Self {
        Self::CLEAR
    }
}
