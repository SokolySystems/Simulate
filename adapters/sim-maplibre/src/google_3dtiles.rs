//! OGC 3D Tiles runtime streaming and `wgpu` rendering for Google Photorealistic 3D Tiles.
//!
//! Credentials live strictly in memory inside [`SecretString`] (zeroized on drop, redacted in
//! every `Debug` representation and error message) and tiles are never written to disk or
//! browser storage. Only the visible out-the-window (`OTW` / stereo) view slots draw 3D tiles;
//! synthetic optical sensor slots remain isolated on open terrain and catalogs.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use maplibre::{
    headless::{ViewSlotId, environment::HeadlessEnvironment},
    kernel::Kernel,
    plugin::{Plugin, PluginError},
    render::{Renderer, draw_graph::node::SCENE_3D_PASS},
    schedule::{RenderStageLabel, Schedule},
    tcs::world::World,
};

use crate::{ConformalFrameStamp, USD_AIRCRAFT_PASS};

mod auth;
mod glb;
mod gpu;
mod manager;
mod node;
#[cfg(test)]
mod progress_tests;
mod session_cache;
#[cfg(test)]
mod tests;
pub(crate) mod tileset;
mod transport;
pub(crate) mod traversal;

pub use auth::{
    DEFAULT_GOOGLE_3DTILES_ROOT_URL, GoogleTilesAuth, GoogleTilesConfig, SecretString, redact_url,
};
pub(crate) use manager::{Google3dTilesManager, SlotTilesFrame};

#[cfg(test)]
pub(crate) fn decode_glb_for_test(
    bytes: &[u8],
) -> Result<glb::DecodedGlbTile, glb::GlbDecodeError> {
    glb::decode_glb_tile(bytes, glam::DMat4::IDENTITY)
}

/// Draw-graph node label of the OGC 3D Tiles pass.
pub const GOOGLE_3DTILES_PASS: &str = "google_3dtiles_pass";

const SHADER: &str = include_str!("google_3dtiles/tiles3d.wgsl");

/// Current operational state of the Google Photorealistic 3D Tiles streamer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GoogleTilesStatus {
    /// No API key or OAuth token is configured.
    #[default]
    Disabled,
    /// Root tileset or first batch of tiles is being fetched.
    Connecting,
    /// Actively streaming and rendering 3D city tiles.
    Active {
        /// Number of decoded tiles currently resident in CPU/GPU memory.
        loaded_tiles: usize,
        /// Number of tiles drawn in the last OTW frame.
        drawn_tiles: usize,
        /// Number of HTTP fetches currently in flight.
        in_flight: usize,
        /// Aggregated `asset.copyright` attribution required on screen.
        attribution: String,
    },
    /// The last session or root request failed (secrets redacted).
    Error {
        /// Human-readable error summary with all secrets stripped.
        message: String,
    },
}

/// Foreground streaming progress for startup or teleport warmup gating.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoogleTilesProgress {
    /// Normalized completion progress in `0.0..=1.0`.
    pub progress: f32,
    /// Number of decoded tiles currently resident in CPU/GPU memory.
    pub loaded_tiles: usize,
    /// Number of GPU-ready tiles drawn in the latest OTW frame.
    pub drawn_tiles: usize,
    /// Primary-frustum non-failed tiles (plus queued GPU uploads) still loading.
    pub primary_pending: usize,
    /// Foreground/midground tiles (`sse_px >= 2 * max_sse_px` or child `.json` tilesets, plus
    /// queued GPU uploads) still loading.
    pub foreground_pending: usize,
    /// True once foreground tiles for the current view are loaded and GPU-ready (or on error / no
    /// coverage).
    pub ready: bool,
}

/// Shared per-frame 3D-tile draw state passed from [`TruthSceneMap`](crate::TruthSceneMap) to
/// [`Google3dTilesPlugin`].
pub(crate) type SharedTilesManager = Rc<RefCell<Google3dTilesManager>>;

/// Per-slot view parameters handed to the 3D Tiles prepare stage.
pub(crate) type SharedSlotFrames = Rc<RefCell<BTreeMap<ViewSlotId, SlotTilesFrame>>>;

/// Registers the Google Photorealistic 3D Tiles prepare system and draw-graph node.
pub(crate) struct Google3dTilesPlugin {
    manager: SharedTilesManager,
    slots: SharedSlotFrames,
}

impl Google3dTilesPlugin {
    /// Creates the plugin backed by shared manager and per-slot frame state.
    pub(crate) fn new(manager: &SharedTilesManager, slots: &SharedSlotFrames) -> Self {
        Self {
            manager: Rc::clone(manager),
            slots: Rc::clone(slots),
        }
    }
}

impl Plugin<HeadlessEnvironment> for Google3dTilesPlugin {
    fn build(
        &self,
        schedule: &mut Schedule,
        _kernel: Rc<Kernel<HeadlessEnvironment>>,
        world: &mut World,
        renderer: &mut Renderer,
    ) -> Result<(), PluginError> {
        world.resources.insert(gpu::Tiles3dPassState::default());
        let manager = Rc::clone(&self.manager);
        let slots = Rc::clone(&self.slots);
        schedule.add_system_to_stage(RenderStageLabel::Prepare, move |ctx: &mut _| {
            gpu::prepare(ctx, &manager, &slots);
            Ok(())
        })?;
        let draw_graph = &mut renderer.render_graph;
        draw_graph.add_node(GOOGLE_3DTILES_PASS, node::Google3dTilesNode)?;
        draw_graph.add_node_edge(SCENE_3D_PASS, GOOGLE_3DTILES_PASS)?;
        draw_graph.add_node_edge(GOOGLE_3DTILES_PASS, USD_AIRCRAFT_PASS)?;
        Ok(())
    }
}

/// Builds a [`SlotTilesFrame`] for a visible OTW slot from a conformal stamp and Sun/Moon/weather.
pub(crate) fn slot_tiles_frame(
    stamp: ConformalFrameStamp,
    viewport_px: [u32; 2],
    pixel_ratio: f64,
    sun_ecef: glam::DVec3,
    moon_ecef: Option<glam::DVec3>,
    sun_visible_fraction: f32,
    weather: crate::water::WaterWeatherParams,
) -> SlotTilesFrame {
    let (sun_enu, daylight) = crate::usd_pass::sun_in_anchor_enu(&stamp, sun_ecef);
    let moon_enu = crate::water::moon_in_anchor_enu(&stamp, moon_ecef);
    SlotTilesFrame {
        stamp,
        viewport_px,
        pixel_ratio,
        sun_enu,
        moon_enu,
        daylight,
        sun_visible_fraction,
        weather,
    }
}
