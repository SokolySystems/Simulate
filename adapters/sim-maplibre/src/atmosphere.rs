//! Physical atmosphere, Hillaire (2020) sky/aerial-perspective LUTs, volumetric clouds,
//! precipitation, and unified HDR post-processing for [`crate::TruthSceneMap`].

use std::{cell::RefCell, collections::BTreeMap, rc::Rc, sync::Arc};

use glam::{DMat4, DVec3};
use maplibre::{
    headless::{ViewSlotId, environment::HeadlessEnvironment},
    kernel::Kernel,
    overlay::OVERLAY_PASS,
    plugin::{Plugin, PluginError},
    render::{Renderer, draw_graph::node::SCENE_3D_PASS},
    schedule::{RenderStageLabel, Schedule},
    tcs::world::World,
};

use crate::{
    ConformalFrameStamp, GOOGLE_3DTILES_PASS, OSM_WATER_CUTOUT_PASS, OSM_WATER_SURFACE_PASS,
    USD_AIRCRAFT_PASS,
};

mod clouds;
pub(crate) mod gpu;
mod luts;
mod noise_gen;
pub(crate) mod post;
pub(crate) mod sky_pass;

/// Draw-graph node label for Hillaire sky, terrain self-shadow, and pre-water aerial perspective.
pub const ATMOSPHERE_SKY_PASS: &str = "atmosphere_sky_pass";
/// Draw-graph node label for half-res raymarched volumetric clouds + temporal reprojection.
pub const VOLUMETRIC_CLOUDS_PASS: &str = "volumetric_clouds_pass";
/// Draw-graph node label for HDR cloud composite, crepuscular shafts, precip, bloom & tonemap.
pub const WEATHER_POST_PASS: &str = "weather_post_pass";

/// Quality level for volumetric clouds and post-processing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AtmosphereQuality {
    /// Reduced raymarch steps and post budget for handhelds.
    Compact,
    /// Full 64-step volumetric clouds, temporal reprojection, Dual-Kawase bloom, and SSR.
    #[default]
    High,
}

/// Visual weather and exposure parameters driving OTW sky, clouds, terrain haze, and post.
///
/// The [`Default`] state is clear air (`cloud_cover = 0.0`, `cirrus_cover = 0.0`,
/// `precipitation = 0.0`, `exposure_ev = 0.0`) so headless deterministic baselines stay clean
/// unless an interactive flight or scenario enables clouds and weather.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphereWeatherParams {
    /// Volumetric cloud coverage `[0.0 ..= 1.0]`.
    pub cloud_cover: f32,
    /// Primary cloud deck base altitude MSL (metres).
    pub cloud_base_m: f32,
    /// Primary cloud deck top altitude MSL (metres).
    pub cloud_top_m: f32,
    /// Cloud genus (`0` = stratiform, `1` = cumuliform, `2` = convective/cumulonimbus).
    pub cloud_type: u8,
    /// High-altitude cirrus wisp coverage `[0.0 ..= 1.0]`.
    pub cirrus_cover: f32,
    /// Aerosol/humidity turbidity multiplier `[0.0 ..= 1.0]`.
    pub haze_density: f32,
    /// Horizontal fog extinction coefficient (`m^-1`, `0.0` uses visibility default).
    pub fog_extinction_per_m: f32,
    /// Precipitation intensity `[0.0 ..= 1.0]`.
    pub precipitation: f32,
    /// Snow vs rain streak shading toggle.
    pub precip_is_snow: bool,
    /// Storm lightning flash activity `[0.0 ..= 1.0]`.
    pub lightning_intensity: f32,
    /// Surface wind speed (`m/s`) for cloud advection & slanted precipitation streaks.
    pub wind_speed_m_s: f32,
    /// Meteorological wind-from direction (`deg`, `0` = North, `90` = East).
    pub wind_from_deg: f32,
    /// Exposure compensation in EV (`-2.0 ..= +2.0`).
    pub exposure_ev: f32,
    /// Rendering quality tier.
    pub quality: AtmosphereQuality,
}

impl Default for AtmosphereWeatherParams {
    fn default() -> Self {
        Self {
            cloud_cover: 0.0,
            cloud_base_m: 1_650.0,
            cloud_top_m: 3_150.0,
            cloud_type: 1,
            cirrus_cover: 0.0,
            haze_density: 0.14,
            fog_extinction_per_m: 0.0,
            precipitation: 0.0,
            precip_is_snow: false,
            lightning_intensity: 0.0,
            wind_speed_m_s: 4.5,
            wind_from_deg: 225.0,
            exposure_ev: 0.0,
            quality: AtmosphereQuality::High,
        }
    }
}

impl AtmosphereWeatherParams {
    /// Clamps every field to finite, physically valid ranges.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let safe = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
        let base = safe(self.cloud_base_m, 1_650.0).clamp(200.0, 12_000.0);
        let top = safe(self.cloud_top_m, 3_150.0).clamp(base + 250.0, 16_000.0);
        Self {
            cloud_cover: safe(self.cloud_cover, 0.0).clamp(0.0, 1.0),
            cloud_base_m: base,
            cloud_top_m: top,
            cloud_type: self.cloud_type.min(2),
            cirrus_cover: safe(self.cirrus_cover, 0.0).clamp(0.0, 1.0),
            haze_density: safe(self.haze_density, 0.14).clamp(0.0, 1.0),
            fog_extinction_per_m: safe(self.fog_extinction_per_m, 0.0).clamp(0.0, 0.01),
            precipitation: safe(self.precipitation, 0.0).clamp(0.0, 1.0),
            precip_is_snow: self.precip_is_snow,
            lightning_intensity: safe(self.lightning_intensity, 0.0).clamp(0.0, 1.0),
            wind_speed_m_s: safe(self.wind_speed_m_s, 4.5).clamp(0.0, 40.0),
            wind_from_deg: safe(self.wind_from_deg, 225.0).rem_euclid(360.0),
            exposure_ev: safe(self.exposure_ev, 0.0).clamp(-2.0, 2.0),
            quality: self.quality,
        }
    }

    /// Computes `[0..1]` sunlight dimming caused by cloud cover (`1.0` = clear, `0.20` = storm).
    #[must_use]
    pub fn cloud_sun_transmission(self) -> f32 {
        let c = self.sanitized().cloud_cover;
        1.0 - 0.78 * c * c
    }
}

/// Spatially varying regional weather / NEXRAD precipitation texture uploaded to `weather_2d`.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionalWeatherMap {
    /// Southern latitude bound (degrees WGS84).
    pub min_lat_deg: f64,
    /// Northern latitude bound (degrees WGS84).
    pub max_lat_deg: f64,
    /// Western longitude bound (degrees WGS84).
    pub min_lon_deg: f64,
    /// Eastern longitude bound (degrees WGS84).
    pub max_lon_deg: f64,
    /// Monotonic revision counter; GPU upload occurs only when this changes.
    pub generation: u64,
    /// Row-major south-to-north `256x256` RGBA8 payload (`R` cov, `G` type, `B` precip, `A` curl).
    pub rgba8_256: Arc<[u8]>,
}

impl RegionalWeatherMap {
    /// Computes `(origin_east_m, origin_north_m, domain_span_m)` for `anchor` relative to SW corner.
    pub(crate) fn origin_and_domain_m(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        r_earth_m: f64,
    ) -> (f32, f32, f32) {
        let mid_lat = 0.5 * (self.min_lat_deg + self.max_lat_deg);
        let cos_lat = mid_lat.to_radians().cos().abs().max(0.15);
        let north_span = (self.max_lat_deg - self.min_lat_deg)
            .abs()
            .max(1e-4)
            .to_radians()
            * r_earth_m;
        let east_span = (self.max_lon_deg - self.min_lon_deg)
            .abs()
            .max(1e-4)
            .to_radians()
            * r_earth_m
            * cos_lat;
        let domain_m = east_span.max(north_span).max(16_384.0);
        let ox = (lon_deg - self.min_lon_deg).to_radians() * r_earth_m * cos_lat;
        let oy = (lat_deg - self.min_lat_deg).to_radians() * r_earth_m;
        (ox as f32, oy as f32, domain_m as f32)
    }
}

pub(crate) fn weather_origin_and_domain(
    regional: Option<&RegionalWeatherMap>,
    lat_deg: f64,
    lon_deg: f64,
    r_earth_m: f64,
) -> (f32, f32, f32) {
    const CLOUD_WRAP_M: f64 = 32_768.0;
    if let Some(map) = regional {
        return map.origin_and_domain_m(lat_deg, lon_deg, r_earth_m);
    }
    let lat_rad = lat_deg.to_radians();
    let lon_rad = lon_deg.to_radians();
    let merc_y = (lat_rad * 0.5 + std::f64::consts::FRAC_PI_4)
        .clamp(1e-5, std::f64::consts::FRAC_PI_2 - 1e-5)
        .tan()
        .ln();
    let wrap_x = (r_earth_m * lon_rad).rem_euclid(CLOUD_WRAP_M) as f32;
    let wrap_y = (r_earth_m * merc_y).rem_euclid(CLOUD_WRAP_M) as f32;
    (wrap_x, wrap_y, CLOUD_WRAP_M as f32)
}

/// Shared optional regional weather map set by the host and consumed in `gpu::prepare`.
pub(crate) type SharedRegionalWeather = Rc<RefCell<Option<RegionalWeatherMap>>>;

/// Per-slot frame inputs handed from `TruthSceneMap` to the atmosphere passes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SlotAtmosphereFrame {
    pub(crate) stamp: ConformalFrameStamp,
    pub(crate) size_px: [u32; 2],
    pub(crate) sun_enu: DVec3,
    pub(crate) moon_enu: Option<DVec3>,
    pub(crate) daylight: f32,
    pub(crate) sun_visible_fraction: f32,
    pub(crate) elapsed_s: f32,
    pub(crate) weather: AtmosphereWeatherParams,
    pub(crate) atmosphere_enabled: bool,
    pub(crate) prev_clip_from_curr_enu: DMat4,
}

/// Shared per-slot atmosphere frame table updated by `TruthSceneMap` before rendering.
pub(crate) type SharedAtmosphereSlots = Rc<RefCell<BTreeMap<ViewSlotId, SlotAtmosphereFrame>>>;

/// Registers the Hillaire sky, volumetric clouds, and unified HDR post-processing passes.
pub(crate) struct AtmospherePlugin {
    slots: SharedAtmosphereSlots,
    regional_weather: SharedRegionalWeather,
}

impl AtmospherePlugin {
    /// Creates the plugin backed by shared per-slot atmosphere and regional weather state.
    pub(crate) fn new(
        slots: &SharedAtmosphereSlots,
        regional_weather: &SharedRegionalWeather,
    ) -> Self {
        Self {
            slots: Rc::clone(slots),
            regional_weather: Rc::clone(regional_weather),
        }
    }
}

impl Plugin<HeadlessEnvironment> for AtmospherePlugin {
    fn build(
        &self,
        schedule: &mut Schedule,
        _kernel: Rc<Kernel<HeadlessEnvironment>>,
        world: &mut World,
        renderer: &mut Renderer,
    ) -> Result<(), PluginError> {
        world.resources.insert(gpu::AtmosphereState::default());
        world.resources.insert(sky_pass::SkyPassState::default());
        world.resources.insert(clouds::CloudsPassState::default());
        world.resources.insert(post::PostPassState::default());
        let slots = Rc::clone(&self.slots);
        let regional_weather = Rc::clone(&self.regional_weather);
        schedule.add_system_to_stage(RenderStageLabel::Prepare, move |ctx: &mut _| {
            gpu::prepare(ctx, &slots, &regional_weather);
            Ok(())
        })?;
        let draw_graph = &mut renderer.render_graph;
        draw_graph.add_node(ATMOSPHERE_SKY_PASS, sky_pass::AtmosphereSkyNode)?;
        draw_graph.add_node(VOLUMETRIC_CLOUDS_PASS, clouds::VolumetricCloudsNode)?;
        draw_graph.add_node(WEATHER_POST_PASS, post::WeatherPostNode)?;
        draw_graph.add_node_edge(SCENE_3D_PASS, ATMOSPHERE_SKY_PASS)?;
        draw_graph.add_node_edge(ATMOSPHERE_SKY_PASS, OSM_WATER_CUTOUT_PASS)?;
        draw_graph.add_node_edge(ATMOSPHERE_SKY_PASS, GOOGLE_3DTILES_PASS)?;
        draw_graph.add_node_edge(ATMOSPHERE_SKY_PASS, OSM_WATER_SURFACE_PASS)?;
        draw_graph.add_node_edge(ATMOSPHERE_SKY_PASS, USD_AIRCRAFT_PASS)?;
        draw_graph.add_node_edge(USD_AIRCRAFT_PASS, VOLUMETRIC_CLOUDS_PASS)?;
        draw_graph.add_node_edge(VOLUMETRIC_CLOUDS_PASS, WEATHER_POST_PASS)?;
        draw_graph.add_node_edge(WEATHER_POST_PASS, OVERLAY_PASS)?;
        Ok(())
    }
}
