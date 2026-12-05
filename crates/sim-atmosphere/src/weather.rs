//! Atmospheric weather, precipitation, icing, runway-contamination, and
//! optical-depth fields carried inside [`crate::AtmosphereSample`].

use glam::DVec3;

/// Default clear-sky atmospheric visibility, metres.
pub const DEFAULT_VISIBILITY_M: f64 = 100_000.0;

/// ICAO standard sea-level pressure, pascals (`1013.25 hPa`).
pub const DEFAULT_SEA_LEVEL_PRESSURE_PA: f64 = 101_325.0;

/// Clear-air radar reflectivity floor, dBZ.
pub const CLEAR_RADAR_DBZ: f64 = -32.0;

/// Hydrometeor / lithometeor precipitation species at a sample point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PrecipitationKind {
    /// No active precipitation.
    #[default]
    None,
    /// Liquid drizzle (`< 0.5 mm` droplets).
    Drizzle,
    /// Liquid rain.
    Rain,
    /// Supercooled liquid drizzle freezing on impact.
    FreezingDrizzle,
    /// Supercooled liquid rain freezing on impact.
    FreezingRain,
    /// Crystalline snow.
    Snow,
    /// Soft snow pellets / graupel.
    SnowPellets,
    /// Frozen ice pellets / sleet.
    IcePellets,
    /// Convective hailstones.
    Hail,
    /// Airborne mineral dust / sandstorm (Earth haboob or Martian dust).
    Dust,
}

impl PrecipitationKind {
    /// Whether this species is supercooled liquid that causes SLD airframe icing.
    #[must_use]
    pub const fn is_freezing_liquid(self) -> bool {
        matches!(self, Self::FreezingDrizzle | Self::FreezingRain)
    }

    /// Whether this species wets an aircraft windshield with liquid drops.
    #[must_use]
    pub const fn wets_windshield(self) -> bool {
        matches!(
            self,
            Self::Drizzle | Self::Rain | Self::FreezingDrizzle | Self::FreezingRain
        )
    }
}

/// ICAO Global Reporting Format (GRF) runway surface contamination state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RunwaySurfaceCondition {
    /// Clean dry pavement (`RCR 6`).
    #[default]
    Dry,
    /// Damp surface without standing water (`RCR 5`).
    Damp,
    /// Wet pavement (`< 3 mm` water depth, `RCR 5`).
    Wet,
    /// Standing water (`>= 3 mm`, hydroplaning risk, `RCR 2`).
    StandingWater,
    /// Slush (`RCR 2`).
    Slush,
    /// Dry snow (`RCR 4`).
    DrySnow,
    /// Wet snow (`RCR 3`).
    WetSnow,
    /// Compacted snow (`RCR 3`).
    CompactedSnow,
    /// Dry ice (`RCR 1`).
    Ice,
    /// Wet ice (`RCR 0` / nil braking).
    WetIce,
}

impl RunwaySurfaceCondition {
    /// ICAO Runway Condition Code (`0..=6`, where `6` is dry and `0` is nil).
    #[must_use]
    pub const fn rcr_code(self) -> u8 {
        match self {
            Self::Dry => 6,
            Self::Damp | Self::Wet => 5,
            Self::DrySnow => 4,
            Self::WetSnow | Self::CompactedSnow => 3,
            Self::StandingWater | Self::Slush => 2,
            Self::Ice => 1,
            Self::WetIce => 0,
        }
    }

    /// Multiplier (`0..=1`) applied to JSBSim dry tire static friction factor.
    #[must_use]
    pub const fn static_friction_factor(self) -> f64 {
        match self {
            Self::Dry => 1.00,
            Self::Damp => 0.85,
            Self::Wet => 0.65,
            Self::DrySnow => 0.50,
            Self::CompactedSnow => 0.40,
            Self::WetSnow => 0.35,
            Self::StandingWater => 0.28,
            Self::Slush => 0.25,
            Self::Ice => 0.14,
            Self::WetIce => 0.08,
        }
    }

    /// Multiplier (`>= 1`) applied to JSBSim dry tire rolling resistance factor.
    #[must_use]
    pub const fn rolling_friction_factor(self) -> f64 {
        match self {
            Self::Dry => 1.00,
            Self::Damp => 1.05,
            Self::Wet => 1.25,
            Self::DrySnow => 1.85,
            Self::CompactedSnow => 1.45,
            Self::WetSnow => 2.20,
            Self::StandingWater => 2.50,
            Self::Slush => 2.75,
            Self::Ice => 0.85,
            Self::WetIce => 0.80,
        }
    }
}

/// Structural ice accretion morphology at the sampled thermodynamic state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum IcingRegime {
    /// No active icing conditions.
    #[default]
    None,
    /// Cold-temperature opaque rime ice (`< -10 °C`, small droplets).
    Rime,
    /// Mixed rime/glaze ice (`-10 °C .. -3 °C`).
    Mixed,
    /// Clear glaze ice near freezing (`-3 °C .. 0 °C`, large LWC).
    Glaze,
    /// Severe supercooled large droplet (SLD) runback icing.
    SupercooledLargeDroplet,
}

/// Instantaneous local weather state at one atmospheric sample point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherState {
    /// Peak-or-instantaneous wind gust vector (north-east-down, m/s).
    pub gust_ned_m_s: DVec3,
    /// Eddy dissipation rate (`m^(2/3)/s`, cube root of epsilon), `>= 0`.
    pub turbulence_edr: f64,
    /// Relative humidity in `0.0..=1.0`.
    pub relative_humidity: f64,
    /// Dewpoint temperature, kelvin.
    pub dewpoint_k: f64,
    /// Local reduced sea-level pressure (QNH / SLP), pascals.
    pub sea_level_pressure_pa: f64,
    /// Supercooled / cloud liquid water content, `kg/m³`.
    pub liquid_water_content_kg_m3: f64,
    /// Cloud / precipitation ice water content, `kg/m³`.
    pub ice_water_content_kg_m3: f64,
    /// Cloud droplet median volumetric diameter, micrometres.
    pub median_volumetric_diameter_um: f64,
    /// Active precipitation species.
    pub precip_kind: PrecipitationKind,
    /// Surface/column liquid-equivalent precipitation rate, `mm/h`.
    pub precip_rate_mm_h: f64,
    /// Equivalent radar reflectivity factor, dBZ (`-32` in clear air).
    pub radar_reflectivity_dbz: f64,
    /// Meteorological optical visibility, metres.
    pub visibility_m: f64,
    /// Column aerosol / dust optical depth (dimensionless; e.g., haze or Martian dust).
    pub aerosol_optical_depth: f64,
    /// Column planetary/mineral dust optical depth (dimensionless; used on Mars & dust layers).
    pub dust_optical_depth: f64,
    /// Accumulated surface snowpack depth, metres.
    pub snow_depth_m: f64,
    /// Runway/surface contamination state beneath the column.
    pub runway_condition: RunwaySurfaceCondition,
    /// Normalized airframe icing severity index in `0.0..=1.0`.
    pub icing_severity: f64,
    /// Predicted airframe icing morphology.
    pub icing_regime: IcingRegime,
    /// Column convective lightning flash rate, flashes/minute.
    pub lightning_flash_rate_per_min: f64,
    /// Column convective available potential energy (CAPE), J/kg.
    pub cape_j_kg: f64,
    /// Reference 20 ft AGL mean wind speed for MIL-SPEC turbulence scaling, m/s.
    pub surface_wind_20ft_m_s: f64,
}

impl WeatherState {
    /// Dry, calm, clear-sky weather with `100 km` visibility, standard QNH, and zero icing.
    pub const CLEAR: Self = Self {
        gust_ned_m_s: DVec3::ZERO,
        turbulence_edr: 0.0,
        relative_humidity: 0.0,
        dewpoint_k: 213.15,
        sea_level_pressure_pa: DEFAULT_SEA_LEVEL_PRESSURE_PA,
        liquid_water_content_kg_m3: 0.0,
        ice_water_content_kg_m3: 0.0,
        median_volumetric_diameter_um: 0.0,
        precip_kind: PrecipitationKind::None,
        precip_rate_mm_h: 0.0,
        radar_reflectivity_dbz: CLEAR_RADAR_DBZ,
        visibility_m: DEFAULT_VISIBILITY_M,
        aerosol_optical_depth: 0.0,
        dust_optical_depth: 0.0,
        snow_depth_m: 0.0,
        runway_condition: RunwaySurfaceCondition::Dry,
        icing_severity: 0.0,
        icing_regime: IcingRegime::None,
        lightning_flash_rate_per_min: 0.0,
        cape_j_kg: 0.0,
        surface_wind_20ft_m_s: 0.0,
    };
}

impl Default for WeatherState {
    fn default() -> Self {
        Self::CLEAR
    }
}
