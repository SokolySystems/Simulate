//! Curated and operator-controllable weather presets (`ClearIsa` through
//! `HurricaneEyewall`, `LiveSyntheticFeed`, and `Custom`).

use glam::DVec3;
use sim_atmosphere::{PrecipitationKind, RunwaySurfaceCondition};
use sim_geo::{Geodetic, UtcTime};

use crate::assimilation::wind_ned_from_dir_kt;
use crate::synoptic::SynopticConfig;
use crate::world::{UniformWeatherOverrides, WeatherWorld};

mod builders;

/// Named weather scenarios selectable in-sim or from test harnesses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum WeatherPreset {
    /// Dry, calm ICAO Standard Atmosphere (`FullColumnAtmosphere` parity).
    #[default]
    ClearIsa,
    /// Scattered fair-weather cumulus with soaring thermals and light breeze.
    FairWeatherCumulus,
    /// High-pressure warm humid summer haze (`+14 °C` ISA, low visibility).
    HighPressureHaze,
    /// Gusty surface crosswind and moderate boundary-layer turbulence.
    CrosswindGusts,
    /// Multi-layer overcast stratus with steady rain and wet runways.
    OvercastRain,
    /// Dense low-IFR radiation fog (`400 m` RVR, 200 ft ceiling).
    LowIfrFog,
    /// Sub-freezing supercooled stratus deck with active icing and snow.
    WinterIcing,
    /// Moving convective squall line, supercell lightning, hail, and microburst.
    ThunderstormSquall,
    /// Category-3 Holland tropical cyclone with calm eye and severe eyewall.
    HurricaneEyewall,
    /// Offline synthetic Mid-Atlantic AWC + NOTAM + NEXRAD + 60-layer NWP bundle.
    LiveSyntheticFeed,
    /// Operator-tuned custom weather parameters.
    Custom,
}

impl WeatherPreset {
    /// Every preset in UI selection order.
    pub const ALL: [Self; 11] = [
        Self::ClearIsa,
        Self::FairWeatherCumulus,
        Self::HighPressureHaze,
        Self::CrosswindGusts,
        Self::OvercastRain,
        Self::LowIfrFog,
        Self::WinterIcing,
        Self::ThunderstormSquall,
        Self::HurricaneEyewall,
        Self::LiveSyntheticFeed,
        Self::Custom,
    ];

    /// Short label for cockpit/hub UI.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ClearIsa => "Clear ISA",
            Self::FairWeatherCumulus => "Fair Cumulus",
            Self::HighPressureHaze => "Hot Humid Haze",
            Self::CrosswindGusts => "Gusty Crosswind",
            Self::OvercastRain => "Overcast Rain",
            Self::LowIfrFog => "Low IFR Fog",
            Self::WinterIcing => "Winter Icing",
            Self::ThunderstormSquall => "Thunderstorm Squall",
            Self::HurricaneEyewall => "Hurricane Eyewall",
            Self::LiveSyntheticFeed => "Synthetic AWC/NWP",
            Self::Custom => "Custom Weather",
        }
    }

    /// Next preset in cycle order.
    #[must_use]
    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL
            .get(idx.wrapping_add(1) % Self::ALL.len())
            .copied()
            .unwrap_or(Self::ClearIsa)
    }

    /// Previous preset in cycle order.
    #[must_use]
    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        let len = Self::ALL.len();
        Self::ALL
            .get(idx.wrapping_add(len.saturating_sub(1)) % len)
            .copied()
            .unwrap_or(Self::ClearIsa)
    }
}

/// Interactive operator-editable weather parameters for [`WeatherPreset::Custom`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CustomWeatherParams {
    /// Altimeter QNH, hPa (`950..=1050`).
    pub qnh_hpa: f64,
    /// Sea-level temperature, °C (`-40..=50`).
    pub surface_temp_c: f64,
    /// Dewpoint depression (`T - Td`), °C (`0..=30`).
    pub dewpoint_spread_c: f64,
    /// Wind direction FROM, true degrees (`0..=360`).
    pub wind_dir_deg: f64,
    /// Sustained wind speed, knots (`0..=90`).
    pub wind_speed_kt: f64,
    /// Peak gust increment above sustained wind, knots (`0..=50`).
    pub gust_kt: f64,
    /// Cloud coverage (`0.0..=1.0`).
    pub cloud_coverage: f32,
    /// Cloud base altitude, feet MSL.
    pub cloud_base_ft: f32,
    /// Cloud layer thickness, feet.
    pub cloud_thickness_ft: f32,
    /// Precipitation kind.
    pub precip_kind: PrecipitationKind,
    /// Precipitation rate, `mm/h`.
    pub precip_rate_mm_h: f64,
    /// Visibility floor, metres (`100..=100_000`).
    pub visibility_m: f64,
    /// Turbulence EDR (`0.0..=0.8`).
    pub turbulence_edr: f64,
    /// Cloud LWC (`kg/m³`, `0.0..=0.002`).
    pub cloud_lwc_kg_m3: f64,
    /// Storm intensity (`0.0..=1.0`, spawns convective cell ahead if `> 0.1`).
    pub storm_intensity: f64,
    /// Surface snowpack depth, metres.
    pub snow_depth_m: f64,
    /// Whether weather evolves continuously with simulation UTC.
    pub dynamic_evolution: bool,
}

impl Default for CustomWeatherParams {
    fn default() -> Self {
        Self {
            qnh_hpa: 1_013.25,
            surface_temp_c: 15.0,
            dewpoint_spread_c: 6.0,
            wind_dir_deg: 250.0,
            wind_speed_kt: 10.0,
            gust_kt: 0.0,
            cloud_coverage: 0.35,
            cloud_base_ft: 3_500.0,
            cloud_thickness_ft: 2_500.0,
            precip_kind: PrecipitationKind::None,
            precip_rate_mm_h: 0.0,
            visibility_m: 40_000.0,
            turbulence_edr: 0.05,
            cloud_lwc_kg_m3: 0.000_25,
            storm_intensity: 0.0,
            snow_depth_m: 0.0,
            dynamic_evolution: true,
        }
    }
}

impl WeatherWorld {
    /// Builds a [`WeatherWorld`] from a curated [`WeatherPreset`] anchored near `anchor` at `base_utc`.
    #[must_use]
    pub fn from_preset(preset: WeatherPreset, anchor: &Geodetic, base_utc: UtcTime) -> Self {
        let mut world = Self::clear_earth();
        world.is_clear_isa = preset == WeatherPreset::ClearIsa;
        match preset {
            WeatherPreset::ClearIsa => world,
            WeatherPreset::FairWeatherCumulus => builders::configure_fair_cumulus(world, base_utc),
            WeatherPreset::HighPressureHaze => builders::configure_haze(world, base_utc),
            WeatherPreset::CrosswindGusts => builders::configure_crosswind(world),
            WeatherPreset::OvercastRain => builders::configure_overcast_rain(world),
            WeatherPreset::LowIfrFog => builders::configure_low_ifr_fog(world),
            WeatherPreset::WinterIcing => builders::configure_winter_icing(world),
            WeatherPreset::ThunderstormSquall => {
                builders::configure_thunderstorm(world, anchor, base_utc)
            }
            WeatherPreset::HurricaneEyewall => {
                builders::configure_hurricane(world, anchor, base_utc)
            }
            WeatherPreset::LiveSyntheticFeed => {
                builders::configure_synthetic_feed(world, anchor, base_utc)
            }
            WeatherPreset::Custom => {
                Self::from_custom(&CustomWeatherParams::default(), anchor, base_utc)
            }
        }
    }

    /// Builds a [`WeatherWorld`] directly from operator [`CustomWeatherParams`].
    #[must_use]
    pub fn from_custom(params: &CustomWeatherParams, anchor: &Geodetic, base_utc: UtcTime) -> Self {
        let mut world = Self::clear_earth();
        world.is_clear_isa = false;
        let t0 = base_utc.unix_seconds();
        let rh = (-0.065 * params.dewpoint_spread_c.max(0.0))
            .exp()
            .clamp(0.05, 1.0);
        world.synoptic = SynopticConfig {
            slp_amplitude_pa: 0.0,
            jet_core_m_s: 22.0,
            base_humidity: rh,
            base_aerosol_od: 0.04,
            qnh_bias_pa: (params.qnh_hpa - 1_013.25) * 100.0,
            temp_bias_k: params.surface_temp_c - 15.0,
            wave_drift_deg_per_h: 0.25,
            reference_utc_s: t0,
        };
        let layers = builders::custom_cloud_layers(params);
        if params.storm_intensity > 0.1 {
            world.phenomena.push(builders::custom_storm_cell(
                params.storm_intensity,
                anchor,
                t0,
            ));
        }
        world.overrides = UniformWeatherOverrides {
            sea_level_pressure_pa: Some(params.qnh_hpa * 100.0),
            temp_offset_k: 0.0,
            relative_humidity: Some(rh),
            wind_ned_m_s: Some(wind_ned_from_dir_kt(
                params.wind_dir_deg,
                params.wind_speed_kt,
            )),
            gust_m_s: params.gust_kt * 0.514_444_444,
            turbulence_edr: params.turbulence_edr,
            visibility_m: Some(params.visibility_m.clamp(80.0, 100_000.0)),
            cloud_layers: layers,
            precip_kind: params.precip_kind,
            precip_rate_mm_h: params.precip_rate_mm_h.max(0.0),
            snow_depth_m: params.snow_depth_m.max(0.0),
            runway_condition: RunwaySurfaceCondition::Dry,
            aerosol_optical_depth: 0.04,
            cloud_lwc_kg_m3: params.cloud_lwc_kg_m3,
            droplet_mvd_um: 22.0,
        };
        world.frozen_utc = (!params.dynamic_evolution).then_some(base_utc);
        world
    }
}

/// Helper alias returning wind vector (NED, m/s) for a standard meteorological wind.
#[must_use]
pub fn surface_wind_ned(dir_from_deg: f64, speed_kt: f64) -> DVec3 {
    wind_ned_from_dir_kt(dir_from_deg, speed_kt)
}
