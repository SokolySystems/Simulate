//! Two-stage `maplibre` render-graph plugin (`WEATHER_WORLD_PASS` + `WEATHER_COCKPIT_PASS`)
//! running after `TRANSLUCENT_PASS` (so sky/atmosphere sit behind volumetric clouds and storms)
//! and before `DEPTH_COPY`, drawing raymarched volumetric clouds, distant thunderstorm towers,
//! hurricane eyewalls, depth-aware Beer-Lambert fog/IFR breakout, runway lighting halos,
//! depth-tested 3D precipitation, and aircraft-locked optically refractive cockpit windshield effects.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use glam::{DMat3, DMat4, DVec3, Mat4};
use maplibre::{
    headless::{ViewSlotId, environment::HeadlessEnvironment},
    kernel::Kernel,
    plugin::{Plugin, PluginError},
    render::{
        Renderer,
        draw_graph::node::{DEPTH_COPY, TRANSLUCENT_PASS},
    },
    schedule::{RenderStageLabel, Schedule},
    tcs::world::World,
};
use sim_render::WeatherRenderFrame;

use crate::{ConformalFrameStamp, pose::clip_from_anchor_enu};
use uniform::{SlotUniformInputs, WEATHER_UNIFORM_BYTES, pack_weather_uniform};

mod gpu;
mod node;
mod rain_sim;
#[cfg(test)]
mod tests;
mod uniform;

/// Draw-graph node label for pre-aircraft clouds, storms, hurricane eyewall, fog, and runway lights.
pub const WEATHER_WORLD_PASS: &str = "weather_world_pass";

/// Draw-graph node label for post-aircraft precipitation and optical cockpit windshield effects.
pub const WEATHER_COCKPIT_PASS: &str = "weather_cockpit_pass";

/// Backward-compatible alias for the final weather pass node (`WEATHER_COCKPIT_PASS`).
pub const WEATHER_SCENE_PASS: &str = WEATHER_COCKPIT_PASS;

/// Per-slot camera + weather frame assembled by [`crate::TruthSceneMap`].
#[derive(Clone, Debug)]
pub(crate) struct WeatherSlotFrame {
    pub(crate) weather: WeatherRenderFrame,
    pub(crate) uniform: [u8; WEATHER_UNIFORM_BYTES],
}

impl WeatherSlotFrame {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build(
        stamp: &ConformalFrameStamp,
        sun_enu: DVec3,
        daylight: f32,
        night_factor: f32,
        mut weather: WeatherRenderFrame,
        is_cockpit_view: bool,
        body_from_enu: Mat4,
        viewport_px: [f32; 2],
    ) -> Self {
        weather.is_cockpit_view = is_cockpit_view;
        let clip_from_enu_d = clip_from_anchor_enu(stamp);
        let clip_from_enu = clip_from_enu_d.as_mat4();
        let inv_view_proj = clip_from_enu_d.inverse().as_mat4();
        let enu_from_cam = enu_from_cam_mat(stamp);
        let slot = SlotUniformInputs {
            camera_msl_m: stamp.anchor.altitude_msl_m as f32,
            clip_from_enu,
            inv_view_proj,
            enu_from_cam,
            body_from_enu,
            sun_enu: [sun_enu.x as f32, sun_enu.y as f32, sun_enu.z as f32],
            daylight,
            near_m: (stamp.external_view.frustum.near as f32).max(0.01),
            night_factor,
            viewport_px,
        };
        let uniform = pack_weather_uniform(&weather, &slot);
        Self { weather, uniform }
    }
}

/// Shared map from [`ViewSlotId`] to the current frame's weather inputs.
pub(crate) type SlotWeatherDraws = Rc<RefCell<BTreeMap<ViewSlotId, WeatherSlotFrame>>>;

/// Registers `WEATHER_WORLD_PASS` and `WEATHER_COCKPIT_PASS` on a `TruthSceneMap`.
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
        draw_graph.add_node(WEATHER_WORLD_PASS, node::WeatherWorldPassNode)?;
        draw_graph.add_node(WEATHER_COCKPIT_PASS, node::WeatherCockpitPassNode)?;
        draw_graph.add_node_edge(TRANSLUCENT_PASS, WEATHER_WORLD_PASS)?;
        draw_graph.add_node_edge(WEATHER_WORLD_PASS, WEATHER_COCKPIT_PASS)?;
        draw_graph.add_node_edge(WEATHER_COCKPIT_PASS, DEPTH_COPY)?;
        Ok(())
    }
}

/// Computes `enu_from_cam` (local tangent ENU rotation inverse of `external_view.view`).
pub(crate) fn enu_from_cam_mat(stamp: &ConformalFrameStamp) -> Mat4 {
    let m = &stamp.external_view.view;
    let enu_to_eye = DMat3::from_cols(
        DVec3::new(m.x.x, m.x.y, m.x.z),
        DVec3::new(m.y.x, m.y.y, m.y.z),
        DVec3::new(m.z.x, m.z.y, m.z.z),
    );
    DMat4::from_mat3(enu_to_eye.transpose()).as_mat4()
}
