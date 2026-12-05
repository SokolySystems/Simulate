//! `maplibre` render-graph plugin drawing volumetric multi-layer clouds, depth-tested
//! 3D precipitation streaks, low-visibility haze / IMC cloud immersion, lightning flashes,
//! and speed-dependent cockpit windshield raindrops and frost.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use glam::{DMat3, DMat4, DVec3, Mat4};
use maplibre::{
    headless::{ViewSlotId, environment::HeadlessEnvironment},
    kernel::Kernel,
    overlay::OVERLAY_PASS,
    plugin::{Plugin, PluginError},
    render::Renderer,
    schedule::{RenderStageLabel, Schedule},
    tcs::world::World,
};
use sim_render::WeatherRenderFrame;

use crate::{ConformalFrameStamp, USD_AIRCRAFT_PASS, pose::clip_from_anchor_enu};

mod gpu;
mod node;
#[cfg(test)]
mod tests;

/// Draw-graph node label of the volumetric weather pass.
pub const WEATHER_SCENE_PASS: &str = "weather_scene_pass";

/// Bytes of the WGSL `WeatherUniform` block (`104` `f32` values, 16-byte aligned).
pub(crate) const WEATHER_UNIFORM_BYTES: usize = 416;
const CLOUD_GRID_CELLS: u32 = 16;
const SLICES_PER_LAYER: u32 = 5;
const PRECIP_STREAK_COUNT: u32 = 384;

/// Per-slot camera + weather frame assembled by [`crate::TruthSceneMap`].
#[derive(Clone, Debug)]
pub(crate) struct WeatherSlotFrame {
    pub(crate) weather: WeatherRenderFrame,
    pub(crate) uniform: [u8; WEATHER_UNIFORM_BYTES],
}

impl WeatherSlotFrame {
    pub(crate) fn build(
        stamp: &ConformalFrameStamp,
        sun_enu: DVec3,
        daylight: f32,
        mut weather: WeatherRenderFrame,
        is_cockpit_view: bool,
    ) -> Self {
        weather.is_cockpit_view = is_cockpit_view;
        let clip_from_enu_d = clip_from_anchor_enu(stamp);
        let clip_from_enu = clip_from_enu_d.as_mat4();
        let inv_view_proj = clip_from_enu_d.inverse().as_mat4();
        let enu_from_cam = enu_from_cam_mat(stamp);
        let camera_msl_m = stamp.anchor.altitude_msl_m as f32;
        let sun = [sun_enu.x as f32, sun_enu.y as f32, sun_enu.z as f32];
        let uniform = pack_weather_uniform(
            &weather,
            camera_msl_m,
            clip_from_enu,
            inv_view_proj,
            enu_from_cam,
            sun,
            daylight,
        );
        Self { weather, uniform }
    }
}

/// Shared map from [`ViewSlotId`] to the current frame's weather inputs.
pub(crate) type SlotWeatherDraws = Rc<RefCell<BTreeMap<ViewSlotId, WeatherSlotFrame>>>;

/// Registers the weather pass and its prepare system on a `TruthSceneMap`.
pub(crate) struct WeatherScene3dPlugin {
    draws: SlotWeatherDraws,
}

impl WeatherScene3dPlugin {
    pub(crate) fn new(draws: &SlotWeatherDraws) -> Self {
        Self {
            draws: Rc::clone(draws),
        }
    }
}

impl Plugin<HeadlessEnvironment> for WeatherScene3dPlugin {
    fn build(
        &self,
        schedule: &mut Schedule,
        _kernel: Rc<Kernel<HeadlessEnvironment>>,
        world: &mut World,
        renderer: &mut Renderer,
    ) -> Result<(), PluginError> {
        world.resources.insert(gpu::WeatherPassState::default());
        let draws = Rc::clone(&self.draws);
        schedule.add_system_to_stage(RenderStageLabel::Prepare, move |ctx: &mut _| {
            gpu::prepare(ctx, &draws);
            Ok(())
        })?;
        let draw_graph = &mut renderer.render_graph;
        draw_graph.add_node(WEATHER_SCENE_PASS, node::WeatherPassNode)?;
        draw_graph.add_node_edge(USD_AIRCRAFT_PASS, WEATHER_SCENE_PASS)?;
        draw_graph.add_node_edge(WEATHER_SCENE_PASS, OVERLAY_PASS)?;
        Ok(())
    }
}

/// Computes `enu_from_cam` (local tangent ENU rotation inverse of `external_view.view`).
fn enu_from_cam_mat(stamp: &ConformalFrameStamp) -> Mat4 {
    let m = &stamp.external_view.view;
    let enu_to_eye = DMat3::from_cols(
        DVec3::new(m.x.x, m.x.y, m.x.z),
        DVec3::new(m.y.x, m.y.y, m.y.z),
        DVec3::new(m.z.x, m.z.y, m.z.z),
    );
    DMat4::from_mat3(enu_to_eye.transpose()).as_mat4()
}

pub(crate) fn pack_weather_uniform(
    w: &WeatherRenderFrame,
    camera_msl_m: f32,
    clip_from_enu: Mat4,
    inv_view_proj: Mat4,
    enu_from_cam: Mat4,
    sun_enu: [f32; 3],
    daylight: f32,
) -> [u8; WEATHER_UNIFORM_BYTES] {
    let cloud_count = w.cloud_count.min(4);
    let mut cloud_rows = [[0.0_f32; 4]; 8];
    for (idx, layer) in w.clouds.iter().take(4).enumerate() {
        let base_idx = idx.saturating_mul(2);
        if let Some(row0) = cloud_rows.get_mut(base_idx) {
            *row0 = [
                layer.base_m,
                layer.top_m,
                layer.coverage,
                layer.density_kg_m3,
            ];
        }
        if let Some(row1) = cloud_rows.get_mut(base_idx.saturating_add(1)) {
            *row1 = [
                layer.kind as f32,
                layer.phase_offset_m[0],
                layer.phase_offset_m[1],
                SLICES_PER_LAYER as f32,
            ];
        }
    }
    let floats = clip_from_enu
        .to_cols_array()
        .into_iter()
        .chain(inv_view_proj.to_cols_array())
        .chain(enu_from_cam.to_cols_array())
        .chain([
            camera_msl_m,
            w.sim_time_s,
            cloud_count as f32,
            w.airspeed_m_s,
        ])
        .chain([sun_enu[0], sun_enu[1], sun_enu[2], daylight])
        .chain([
            w.fog_color_linear[0],
            w.fog_color_linear[1],
            w.fog_color_linear[2],
            w.visibility_m,
        ])
        .chain([
            w.precip_kind as f32,
            w.precip_rate_mm_h,
            w.in_cloud_fraction,
            w.overcast_ambient_dim,
        ])
        .chain([
            w.wind_relative_camera_m_s[0],
            w.wind_relative_camera_m_s[1],
            w.wind_relative_camera_m_s[2],
            w.lightning_flash,
        ])
        .chain([
            w.windshield_wetness,
            w.windshield_frost,
            w.aerosol_optical_depth,
            if w.is_cockpit_view { 1.0 } else { 0.0 },
        ])
        .chain(cloud_rows.into_iter().flatten());

    let mut out = [0_u8; WEATHER_UNIFORM_BYTES];
    for (chunk, val) in out.as_chunks_mut::<4>().0.iter_mut().zip(floats) {
        *chunk = val.to_le_bytes();
    }
    out
}
