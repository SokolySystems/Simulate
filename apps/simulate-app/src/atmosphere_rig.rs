//! Weather, wind, and exposure presets driving volumetric sky rendering, water waves,
//! and JSBSim aerodynamic wind coupling inside `simulate-app`.

use glam::DVec3;
use sim_atmosphere::{
    CloudKind, RegionalWeatherBounds, RegionalWeatherGrid, WeatherConditions, WeatherPreset,
    WindPreset,
};
use sim_geo::ecef_to_geodetic;
use sim_maplibre::{
    AtmosphereQuality, AtmosphereWeatherParams, RegionalWeatherMap, WaterWeatherParams,
};

use crate::esc_menu::Step;

/// Minimum and maximum manual exposure bias in EV stops.
const EXPOSURE_MIN_EV: f32 = -2.0;
const EXPOSURE_MAX_EV: f32 = 2.0;
const EXPOSURE_STEP_EV: f32 = 0.25;

/// Stateful atmosphere, surface wind, and exposure bias controller for the interactive flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtmosphereRig {
    preset: WeatherPreset,
    wind: WindPreset,
    exposure_ev: f32,
    quality: AtmosphereQuality,
}

impl Default for AtmosphereRig {
    fn default() -> Self {
        Self {
            preset: WeatherPreset::FairCumulus,
            wind: WindPreset::Breeze,
            exposure_ev: 0.0,
            quality: AtmosphereQuality::High,
        }
    }
}

impl AtmosphereRig {
    /// Default interactive weather rig (`FairCumulus`, `Breeze`, `0.0 EV`, `High` quality).
    #[cfg(test)]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Active weather preset.
    #[cfg(test)]
    #[must_use]
    pub const fn preset(&self) -> WeatherPreset {
        self.preset
    }

    /// Active surface wind preset.
    #[cfg(test)]
    #[must_use]
    pub const fn wind(&self) -> WindPreset {
        self.wind
    }

    /// Active exposure compensation in EV (`-2.0..=+2.0`).
    #[cfg(test)]
    #[must_use]
    pub const fn exposure_ev(&self) -> f32 {
        self.exposure_ev
    }

    /// Active volumetric sky and post-processing quality tier.
    #[must_use]
    pub const fn quality(&self) -> AtmosphereQuality {
        self.quality
    }

    /// Overrides the weather preset directly in tests.
    #[cfg(test)]
    pub fn set_preset(&mut self, preset: WeatherPreset) {
        self.preset = preset;
    }

    /// Overrides the wind preset directly in tests.
    #[cfg(test)]
    pub fn set_wind(&mut self, wind: WindPreset) {
        self.wind = wind;
    }

    /// Overrides the exposure bias in EV (clamped to `-2.0..=+2.0`).
    pub fn set_exposure_ev(&mut self, ev: f32) {
        self.exposure_ev = if ev.is_finite() {
            ev.clamp(EXPOSURE_MIN_EV, EXPOSURE_MAX_EV)
        } else {
            0.0
        };
    }

    /// Steps the weather preset forward or backward.
    pub fn step_weather(&mut self, step: Step) -> WeatherPreset {
        self.preset = match step {
            Step::Next => self.preset.next(),
            Step::Prev => self.preset.prev(),
        };
        self.preset
    }

    /// Steps the surface wind preset forward or backward.
    pub fn step_wind(&mut self, step: Step) -> WindPreset {
        self.wind = match step {
            Step::Next => self.wind.next(),
            Step::Prev => self.wind.prev(),
        };
        self.wind
    }

    /// Steps exposure bias by `±0.25 EV` within `-2.0..=+2.0`.
    pub fn step_exposure(&mut self, step: Step) -> f32 {
        let delta = match step {
            Step::Next => EXPOSURE_STEP_EV,
            Step::Prev => -EXPOSURE_STEP_EV,
        };
        let next = ((self.exposure_ev + delta) * 4.0).round() * 0.25;
        self.set_exposure_ev(next);
        self.exposure_ev
    }

    /// Uppercase UI label for the active weather preset.
    #[must_use]
    pub const fn weather_label(&self) -> &'static str {
        self.preset.label()
    }

    /// Uppercase UI label for the active wind preset.
    #[must_use]
    pub const fn wind_label(&self) -> &'static str {
        self.wind.label()
    }

    /// Formatted EV readout for the Flight Hub stepper (for example `"+0.00 EV"`).
    #[must_use]
    pub fn exposure_label(&self) -> String {
        format!("{:+.2} EV", self.exposure_ev)
    }

    /// Resolved, sanitized physical weather state for the active presets and exposure.
    #[must_use]
    pub fn conditions(&self) -> WeatherConditions {
        self.preset
            .default_conditions(self.wind, self.exposure_ev)
            .sanitized()
    }
}

/// Converts a [`RegionalWeatherGrid`] into the GPU-ready [`RegionalWeatherMap`] texture payload.
#[must_use]
pub fn regional_map_from_grid(grid: &RegionalWeatherGrid) -> RegionalWeatherMap {
    let bounds = grid.bounds();
    RegionalWeatherMap {
        min_lat_deg: bounds.min_lat_deg,
        max_lat_deg: bounds.max_lat_deg,
        min_lon_deg: bounds.min_lon_deg,
        max_lon_deg: bounds.max_lon_deg,
        generation: grid.generation(),
        rgba8_256: std::sync::Arc::from(grid.pack_rgba8_256()),
    }
}

/// Cached regional NEXRAD/mesoscale weather payload keyed by preset and observer cell.
#[derive(Debug, Clone)]
pub struct CachedRegionalWeather {
    preset: WeatherPreset,
    generation: u64,
    bounds: RegionalWeatherBounds,
    /// GPU-ready `256x256` RGBA8 regional weather texture payload.
    pub map: RegionalWeatherMap,
}

/// Refreshes `cache` in place whenever `weather.preset` or observer location leaves its inner bounds.
pub fn refresh_regional_cache(
    cache: &mut Option<CachedRegionalWeather>,
    observer_fixed_m: DVec3,
    weather: WeatherConditions,
) {
    if weather.preset == WeatherPreset::Clear {
        *cache = None;
        return;
    }
    let obs = ecef_to_geodetic(observer_fixed_m);
    let (lat_deg, lon_deg) = (obs.lat_rad.to_degrees(), obs.lon_rad.to_degrees());
    let inside = cache.as_ref().is_some_and(|c| {
        c.preset == weather.preset
            && c.bounds
                .uv_of(lat_deg, lon_deg)
                .is_some_and(|(u, v)| (0.15..=0.85).contains(&u) && (0.15..=0.85).contains(&v))
    });
    if inside {
        return;
    }
    let next_gen = cache
        .as_ref()
        .map_or(1_u64, |c| c.generation.wrapping_add(1));
    let grid = RegionalWeatherGrid::synthetic_for_preset(
        lat_deg,
        lon_deg,
        32.0,
        weather.preset,
        weather,
        next_gen,
    );
    *cache = Some(CachedRegionalWeather {
        preset: weather.preset,
        generation: next_gen,
        bounds: grid.bounds(),
        map: regional_map_from_grid(&grid),
    });
}

/// Converts [`WeatherConditions`] and `quality` into `sim-maplibre` atmosphere parameters.
#[must_use]
pub fn atmosphere_weather_params(
    conditions: WeatherConditions,
    quality: AtmosphereQuality,
) -> AtmosphereWeatherParams {
    let c = conditions.sanitized();
    let cloud_type = match c.cloud_kind {
        CloudKind::Stratiform => 0,
        CloudKind::Cumuliform | CloudKind::Cirriform => 1,
        CloudKind::Convective => 2,
    };
    AtmosphereWeatherParams {
        cloud_cover: c.cloud_cover,
        cloud_base_m: c.cloud_base_m,
        cloud_top_m: c.cloud_top_m,
        cloud_type,
        cirrus_cover: c.cirrus_cover,
        haze_density: c.haze_density,
        fog_extinction_per_m: c.extinction_per_m() as f32,
        precipitation: c.precipitation,
        precip_is_snow: c.precip_is_snow,
        lightning_intensity: c.lightning_intensity,
        wind_speed_m_s: c.wind_speed_m_s,
        wind_from_deg: c.wind_from_deg,
        exposure_ev: c.exposure_ev,
        quality,
    }
    .sanitized()
}

/// Converts [`WeatherConditions`] into OTW water sea-state and optical parameters.
#[must_use]
pub fn water_weather_params(conditions: WeatherConditions) -> WaterWeatherParams {
    let c = conditions.sanitized();
    let chop_scale = (1.0 + 0.35 * c.precipitation).clamp(0.25, 2.5);
    WaterWeatherParams {
        wind_speed_m_s: c.wind_speed_m_s,
        wind_from_deg: c.wind_from_deg,
        cloud_cover: c.cloud_cover,
        chop_scale,
        turbidity: WaterWeatherParams::default().turbidity,
        fog_extinction_per_m: c.extinction_per_m() as f32,
    }
    .sanitized()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_and_wind_presets_cycle_through_all_variants() {
        let mut rig = AtmosphereRig::new();
        assert_eq!(rig.preset(), WeatherPreset::FairCumulus);
        assert_eq!(rig.wind(), WindPreset::Breeze);

        for _ in 0..WeatherPreset::ALL.len() {
            rig.step_weather(Step::Next);
        }
        assert_eq!(rig.preset(), WeatherPreset::FairCumulus);
        assert_eq!(rig.step_weather(Step::Prev), WeatherPreset::Clear);

        for _ in 0..WindPreset::ALL.len() {
            rig.step_wind(Step::Next);
        }
        assert_eq!(rig.wind(), WindPreset::Breeze);
    }

    #[test]
    fn exposure_steps_quarter_stops_and_clamps_to_limits() {
        let mut rig = AtmosphereRig::new();
        assert_eq!(rig.exposure_label(), "+0.00 EV");
        rig.step_exposure(Step::Next);
        assert_eq!(rig.exposure_label(), "+0.25 EV");
        for _ in 0..20 {
            rig.step_exposure(Step::Next);
        }
        assert_eq!(rig.exposure_ev(), EXPOSURE_MAX_EV);
        for _ in 0..30 {
            rig.step_exposure(Step::Prev);
        }
        assert_eq!(rig.exposure_ev(), EXPOSURE_MIN_EV);
    }

    #[test]
    fn storm_conditions_propagate_to_atmosphere_and_water_params() {
        let mut rig = AtmosphereRig::new();
        rig.set_preset(WeatherPreset::Storm);
        rig.set_wind(WindPreset::Gale);
        rig.set_exposure_ev(-0.5);
        let cond = rig.conditions();

        let atmo = atmosphere_weather_params(cond, rig.quality());
        assert_eq!(atmo.cloud_type, 2);
        assert!(atmo.precipitation > 0.8);
        assert!(atmo.lightning_intensity > 0.8);
        assert!((atmo.exposure_ev - (-0.5)).abs() < 1e-6);
        assert!(atmo.fog_extinction_per_m > 0.0);

        let water = water_weather_params(cond);
        assert!(water.wind_speed_m_s >= 23.9);
        assert!(water.cloud_cover > 0.8);
        assert!(water.chop_scale > 1.2);
    }
}
