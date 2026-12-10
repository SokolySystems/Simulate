//! Authoritative OSM water polygon masking, depth/stencil cutout, and weather-linked PBR water.
//!
//! Fetches OpenFreeMap / OpenMapTiles `water` vector tiles via `SharedLoader` (sharing the disk
//! cache on native and browser `fetch` on WASM), triangulates water polygons with island holes
//! preserved in tile-local ENU coordinates, and renders two OTW-only draw-graph passes:
//! 1. [`OSM_WATER_CUTOUT_PASS`]: clears reversed-Z depth/stencil and stamps sea-level OSM water
//!    polygons at `+3.50 m` MSL with `stencil = 1` so flat photogrammetry water is
//!    hardware-depth-rejected while elevated bridges, towers, piers, and ships draw intact (`stencil = 0`).
//! 2. [`OSM_WATER_SURFACE_PASS`]: draws animated Gerstner/Fresnel/GGX ocean & harbor water
//!    driven by live astronomical lighting (`sun`/`moon`/twilight) and [`WaterWeatherParams`].

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use glam::DVec3;
use maplibre::{
    headless::{ViewSlotId, environment::HeadlessEnvironment},
    kernel::Kernel,
    plugin::{Plugin, PluginError},
    render::{Renderer, draw_graph::node::SCENE_3D_PASS},
    schedule::{RenderStageLabel, Schedule},
    tcs::world::World,
};
use sim_geo::{Geodetic, LocalFrame};

use crate::{ConformalFrameStamp, GOOGLE_3DTILES_PASS, USD_AIRCRAFT_PASS};

mod gpu;
mod manager;
mod mask;
mod mvt;
mod node;
mod spectrum;
#[cfg(test)]
mod tests;
mod triangulate;

pub(crate) use manager::OsmWaterManager;
pub(crate) use mask::OsmWaterMask;

/// Draw-graph node label of the pre-3D-tiles OSM water depth/stencil cutout pass.
pub const OSM_WATER_CUTOUT_PASS: &str = "osm_water_cutout_pass";

/// Draw-graph node label of the PBR animated OSM water surface pass.
pub const OSM_WATER_SURFACE_PASS: &str = "osm_water_surface_pass";

const SHADER: &str = include_str!("water/water.wgsl");

/// Clear-air aerial extinction reciprocal (`36 km` visibility scale height).
const DEFAULT_FOG_EXTINCTION_PER_M: f32 = 1.0 / 36_000.0;

/// Weather-driven sea state, atmospheric overcast, and water optical properties.
///
/// Designed for direct linkage with live METAR / `world-weather` snapshots as well as manual
/// flight-condition presets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterWeatherParams {
    /// Surface wind speed in metres per second (`0.0..=35.0`), scaling Beaufort wave height & foam.
    pub wind_speed_m_s: f32,
    /// True meteorological wind-from direction in degrees (`0°` = from North, `90°` = from East).
    pub wind_from_deg: f32,
    /// Cloud sky cover fraction (`0.0` clear sky .. `1.0` overcast), softening direct sun & sky tint.
    pub cloud_cover: f32,
    /// Multiplier on wave slope / chop (`0.25..=2.5`, default `1.0`).
    pub chop_scale: f32,
    /// Water optical turbidity (`0.0` deep cobalt marine .. `1.0` coastal harbor teal-green).
    pub turbidity: f32,
    /// Atmospheric horizon extinction per metre (`0.0` uses clear-air `1 / 36_000 m^-1`).
    pub fog_extinction_per_m: f32,
}

impl Default for WaterWeatherParams {
    fn default() -> Self {
        Self {
            wind_speed_m_s: 4.5,
            wind_from_deg: 225.0,
            cloud_cover: 0.15,
            chop_scale: 1.0,
            turbidity: 0.35,
            fog_extinction_per_m: 0.0,
        }
    }
}

impl WaterWeatherParams {
    /// Builds coastal marine state from METAR surface wind and cloud cover fractions.
    #[must_use]
    pub fn from_metar_surface(wind_speed_m_s: f32, wind_from_deg: f32, cloud_cover: f32) -> Self {
        Self {
            wind_speed_m_s,
            wind_from_deg,
            cloud_cover,
            ..Self::default()
        }
        .sanitized()
    }

    /// Clamps every parameter to finite, physically valid ranges.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let safe = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
        let def = Self::default();
        Self {
            wind_speed_m_s: safe(self.wind_speed_m_s, def.wind_speed_m_s).clamp(0.0, 35.0),
            wind_from_deg: safe(self.wind_from_deg, def.wind_from_deg).rem_euclid(360.0),
            cloud_cover: safe(self.cloud_cover, def.cloud_cover).clamp(0.0, 1.0),
            chop_scale: safe(self.chop_scale, def.chop_scale).clamp(0.25, 2.5),
            turbidity: safe(self.turbidity, def.turbidity).clamp(0.0, 1.0),
            fog_extinction_per_m: safe(self.fog_extinction_per_m, def.fog_extinction_per_m)
                .clamp(0.0, 0.01),
        }
    }
}

/// Linear-RGB sky zenith, horizon fog, solar, and lunar lighting shared between `water` and `3dtiles`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WaterAtmosphereColors {
    pub(crate) zenith_rgb: [f32; 3],
    pub(crate) horizon_rgb: [f32; 3],
    pub(crate) sun_rgb: [f32; 3],
    pub(crate) moon_visibility: f32,
    pub(crate) extinction_per_m: f32,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Computes cohesive Dawn / Noon / Dusk / Night sky & haze colors for water and 3D tiles.
#[must_use]
pub(crate) fn atmosphere_colors(
    sun_enu: DVec3,
    moon_enu: Option<DVec3>,
    daylight: f32,
    sun_visible_fraction: f32,
    weather: WaterWeatherParams,
) -> WaterAtmosphereColors {
    let w = weather.sanitized();
    let vis = if sun_visible_fraction.is_finite() {
        sun_visible_fraction.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let eff_day = (daylight.clamp(0.0, 1.0) * vis).clamp(0.0, 1.0);
    let sun_el = (sun_enu.z as f32).clamp(-1.0, 1.0);
    let twilight = (eff_day * (1.0 - eff_day) * 4.0).clamp(0.0, 1.0) * (1.0 - w.cloud_cover * 0.5);
    let sun_warmth = smoothstep(0.0, 0.32, sun_el.max(0.0));
    let sun_tint = lerp3([1.0, 0.44, 0.16], [1.0, 0.96, 0.90], sun_warmth);
    let cloud_atten = 1.0 - 0.80 * w.cloud_cover;
    let sun_scale = eff_day * cloud_atten;
    let sun_rgb = [
        sun_tint[0] * sun_scale,
        sun_tint[1] * sun_scale,
        sun_tint[2] * sun_scale,
    ];

    let moon_vis = moon_enu.map_or(0.0, |m| {
        let el = smoothstep(-0.02, 0.18, m.z as f32);
        el * (1.0 - 0.65 * eff_day) * (1.0 - 0.78 * w.cloud_cover)
    });

    let clear_zenith = lerp3(
        lerp3([0.005, 0.009, 0.022], [0.06, 0.09, 0.22], twilight),
        [0.12, 0.28, 0.62],
        smoothstep(0.15, 0.85, eff_day),
    );
    let overcast_zenith = [
        0.22 * (0.08 + 0.92 * eff_day),
        0.25 * (0.08 + 0.92 * eff_day),
        0.30 * (0.08 + 0.92 * eff_day),
    ];
    let zenith_rgb = lerp3(clear_zenith, overcast_zenith, w.cloud_cover * 0.78);

    let night_hor = [
        0.010 + 0.015 * moon_vis,
        0.015 + 0.021 * moon_vis,
        0.028 + 0.034 * moon_vis,
    ];
    let twilight_hor = [0.46, 0.22, 0.14];
    let day_hor = [0.34, 0.48, 0.70];
    let clear_horizon = lerp3(
        lerp3(night_hor, twilight_hor, twilight),
        day_hor,
        smoothstep(0.18, 0.88, eff_day),
    );
    let overcast_hor = [
        0.25 * (0.07 + 0.93 * eff_day),
        0.28 * (0.07 + 0.93 * eff_day),
        0.33 * (0.07 + 0.93 * eff_day),
    ];
    let horizon_rgb = lerp3(clear_horizon, overcast_hor, w.cloud_cover * 0.82);
    let extinction_per_m = if w.fog_extinction_per_m > 1e-6 {
        w.fog_extinction_per_m
    } else {
        DEFAULT_FOG_EXTINCTION_PER_M
    };
    WaterAtmosphereColors {
        zenith_rgb,
        horizon_rgb,
        sun_rgb,
        moon_visibility: moon_vis,
        extinction_per_m,
    }
}

/// Direction to the Moon in `stamp`'s anchor ENU frame, if provided.
pub(crate) fn moon_in_anchor_enu(
    stamp: &ConformalFrameStamp,
    moon_ecef: Option<DVec3>,
) -> Option<DVec3> {
    let dir = moon_ecef?.try_normalize()?;
    let anchor = Geodetic::from_degrees(stamp.anchor.lat_deg, stamp.anchor.lon_deg, 0.0);
    let local = LocalFrame::at(&anchor);
    Some(DVec3::new(
        dir.dot(local.east()),
        dir.dot(local.north()),
        dir.dot(local.up()),
    ))
}

/// Per-frame view parameters passed from `TruthSceneMap` to the water GPU prepare stage.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SlotWaterFrame {
    pub(crate) stamp: ConformalFrameStamp,
    pub(crate) sun_enu: DVec3,
    pub(crate) moon_enu: Option<DVec3>,
    pub(crate) daylight: f32,
    pub(crate) sun_visible_fraction: f32,
    pub(crate) elapsed_s: f32,
    pub(crate) weather: WaterWeatherParams,
    pub(crate) google_active: bool,
}

/// Shared water manager handle held by `TruthSceneMap` and `OsmWaterPlugin`.
pub(crate) type SharedWaterManager = Rc<RefCell<OsmWaterManager>>;

/// Per-slot water frame inputs populated for visible OTW/stereo slots only.
pub(crate) type SharedWaterSlotFrames = Rc<RefCell<BTreeMap<ViewSlotId, SlotWaterFrame>>>;

/// Slots where `OSM_WATER_CUTOUT_PASS` actively cleared depth/stencil and stamped OSM water.
#[derive(Default)]
pub(crate) struct WaterCutoutSlots {
    pub(crate) active: BTreeMap<ViewSlotId, bool>,
}

/// Registers the OSM water depth/stencil cutout and PBR surface passes on a `TruthSceneMap`.
pub(crate) struct OsmWaterPlugin {
    manager: SharedWaterManager,
    slots: SharedWaterSlotFrames,
}

impl OsmWaterPlugin {
    /// Creates the plugin backed by the shared water manager and OTW slot frame state.
    pub(crate) fn new(manager: &SharedWaterManager, slots: &SharedWaterSlotFrames) -> Self {
        Self {
            manager: Rc::clone(manager),
            slots: Rc::clone(slots),
        }
    }
}

impl Plugin<HeadlessEnvironment> for OsmWaterPlugin {
    fn build(
        &self,
        schedule: &mut Schedule,
        _kernel: Rc<Kernel<HeadlessEnvironment>>,
        world: &mut World,
        renderer: &mut Renderer,
    ) -> Result<(), PluginError> {
        world.resources.insert(gpu::WaterPassState::default());
        world.resources.insert(WaterCutoutSlots::default());
        let manager = Rc::clone(&self.manager);
        let slots = Rc::clone(&self.slots);
        schedule.add_system_to_stage(RenderStageLabel::Prepare, move |ctx: &mut _| {
            gpu::prepare(ctx, &manager, &slots);
            Ok(())
        })?;
        let draw_graph = &mut renderer.render_graph;
        draw_graph.add_node(OSM_WATER_CUTOUT_PASS, node::OsmWaterCutoutNode)?;
        draw_graph.add_node(OSM_WATER_SURFACE_PASS, node::OsmWaterSurfaceNode)?;
        draw_graph.add_node_edge(SCENE_3D_PASS, OSM_WATER_CUTOUT_PASS)?;
        draw_graph.add_node_edge(OSM_WATER_CUTOUT_PASS, GOOGLE_3DTILES_PASS)?;
        draw_graph.add_node_edge(GOOGLE_3DTILES_PASS, OSM_WATER_SURFACE_PASS)?;
        draw_graph.add_node_edge(OSM_WATER_SURFACE_PASS, USD_AIRCRAFT_PASS)?;
        Ok(())
    }
}
