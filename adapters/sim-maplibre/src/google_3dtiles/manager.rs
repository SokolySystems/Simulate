//! Tile hierarchy state machine, LRU eviction, copyright aggregation, and frame draw list.

mod attribution;
mod ingest;
pub(super) mod throttle;

use std::{
    collections::{BTreeSet, VecDeque},
    sync::Arc,
};

use glam::{DMat3, DMat4, DVec3};
use sim_geo::Geodetic;
use tracing::debug;
use web_time::{Duration, Instant};

use crate::{ConformalFrameStamp, SharedMapRuntime};

use super::{
    GoogleTilesStatus,
    auth::GoogleTilesConfig,
    glb::DecodedGlbTile,
    session_cache,
    tileset::{BoundingObb, Refine},
    transport::{FetchKind, TilesTransport},
    traversal::{TraversalCamera, TraversalPick, select_tiles},
};
pub(crate) use attribution::{SlotProjection, aggregate_copyrights};
use throttle::FetchThrottle;

/// Refresh Google 3D Tiles root session before the 3-hour server session window expires.
const SESSION_REFRESH_INTERVAL: Duration = Duration::from_secs(9_900);

/// Lookahead prefetch distance (metres) along the camera forward ray in RAM.
const LOOKAHEAD_PREFETCH_M: f64 = 1_200.0;

/// Per-slot view inputs used to compute `f64 -> f32` tile transforms during `Prepare`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SlotTilesFrame {
    pub(crate) stamp: ConformalFrameStamp,
    pub(crate) viewport_px: [u32; 2],
    pub(crate) pixel_ratio: f64,
    pub(crate) sun_enu: DVec3,
    pub(crate) moon_enu: Option<DVec3>,
    pub(crate) daylight: f32,
    pub(crate) sun_visible_fraction: f32,
    pub(crate) weather: crate::water::WaterWeatherParams,
}

/// Batch of pending GPU resource updates transferred once per frame to [`Tiles3dPassGpu`].
pub(crate) struct GpuSyncBatch {
    pub(crate) clear: bool,
    pub(crate) evictions: Vec<u64>,
    pub(crate) uploads: Vec<(u64, DecodedGlbTile)>,
    pub(crate) drawn: Vec<DrawnTile>,
    pub(crate) vertical_offset_m: f64,
}

/// Precomputed ECEF + geodetic frame for one decoded primitive anchor.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PrimAnchor {
    pub(crate) anchor_geo: Geodetic,
    pub(crate) ecef_to_tile_enu: DMat3,
}

/// CPU-side metadata for one drawn tile passed from `manager` to `gpu::prepare`.
#[derive(Clone, Debug)]
pub(crate) struct DrawnTile {
    pub(crate) gpu_id: u64,
    pub(crate) primitive_anchors: Arc<[PrimAnchor]>,
}

pub(super) enum TilePayload {
    Empty,
    ExternalTileset { url: String, requested: bool },
    Glb { url: String, state: GlbState },
}

pub(super) enum GlbState {
    Unloaded,
    Fetching,
    Resident {
        gpu_id: u64,
        gpu_ready: bool,
        copyright: Option<String>,
        anchors: Arc<[PrimAnchor]>,
        last_used_frame: u64,
    },
    Failed,
}

pub(super) struct TileEntry {
    pub(super) world_from_local: DMat4,
    pub(super) obb: BoundingObb,
    pub(super) geometric_error: f64,
    pub(super) refine: Refine,
    pub(super) session: Option<String>,
    pub(super) payload: TilePayload,
    pub(super) children: Vec<usize>,
    pub(super) water_mask_version: u64,
    pub(super) water_pruned: bool,
}

/// Manages the active OGC 3D Tiles session, asynchronous fetches, LRU, and frame selection.
pub(crate) struct Google3dTilesManager {
    config: Option<GoogleTilesConfig>,
    generation: u64,
    next_gpu_id: u64,
    frame_counter: u64,
    session_started_at: Option<Instant>,
    session_from_cache: bool,
    retried_cached_session: bool,
    root_requested: bool,
    last_error: Option<String>,
    nodes: Vec<TileEntry>,
    root_idx: Option<usize>,
    in_flight: usize,
    transport: TilesTransport,
    throttle: FetchThrottle,
    drawn: Vec<DrawnTile>,
    last_drawn_count: usize,
    last_attr_frame: u64,
    last_attribution: String,
    has_traversed: bool,
    primary_pending: usize,
    foreground_pending: usize,
    pending_gpu_clear: bool,
    pending_gpu_evictions: Vec<u64>,
    pending_gpu_uploads: VecDeque<(usize, u64, DecodedGlbTile)>,
    last_water_mask_version: u64,
    water_nodes_dirty: bool,
    water_pruned_count: usize,
    #[cfg(test)]
    pub(super) test_injected: bool,
}

impl Google3dTilesManager {
    pub(crate) fn new() -> Self {
        Self {
            config: None,
            generation: 0,
            next_gpu_id: 1,
            frame_counter: 0,
            session_started_at: None,
            session_from_cache: false,
            retried_cached_session: false,
            root_requested: false,
            last_error: None,
            nodes: Vec::new(),
            root_idx: None,
            in_flight: 0,
            transport: TilesTransport::new(),
            throttle: FetchThrottle::new(),
            drawn: Vec::new(),
            last_drawn_count: 0,
            last_attr_frame: 0,
            last_attribution: String::new(),
            has_traversed: false,
            primary_pending: 0,
            foreground_pending: 0,
            pending_gpu_clear: false,
            pending_gpu_evictions: Vec::new(),
            pending_gpu_uploads: VecDeque::new(),
            last_water_mask_version: 0,
            water_nodes_dirty: false,
            water_pruned_count: 0,
            #[cfg(test)]
            test_injected: false,
        }
    }

    pub(crate) fn set_config(&mut self, config: Option<GoogleTilesConfig>) {
        if self.config == config {
            return;
        }
        self.reset_session();
        self.config = config;
    }

    pub(super) fn reset_session(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.session_started_at = None;
        self.session_from_cache = false;
        self.retried_cached_session = false;
        self.root_requested = false;
        self.last_error = None;
        self.nodes.clear();
        self.root_idx = None;
        self.in_flight = 0;
        self.throttle.reset();
        self.drawn.clear();
        self.last_drawn_count = 0;
        self.last_attr_frame = 0;
        self.last_attribution.clear();
        self.has_traversed = false;
        self.primary_pending = 0;
        self.foreground_pending = 0;
        self.pending_gpu_clear = true;
        self.pending_gpu_evictions.clear();
        self.pending_gpu_uploads.clear();
        self.last_water_mask_version = 0;
        self.water_nodes_dirty = false;
        self.water_pruned_count = 0;
        #[cfg(test)]
        {
            self.test_injected = false;
        }
    }

    pub(crate) fn water_pruned_count(&self) -> usize {
        self.water_pruned_count
    }

    pub(crate) fn is_active_or_fetching(&self) -> bool {
        self.config.is_some()
            && (self.in_flight > 0
                || self.root_idx.is_none()
                || !self.pending_gpu_uploads.is_empty()
                || !self.pending_gpu_evictions.is_empty()
                || self.pending_gpu_clear)
    }

    pub(crate) fn status(&self) -> GoogleTilesStatus {
        let Some(_cfg) = &self.config else {
            return GoogleTilesStatus::Disabled;
        };
        if let Some(err) = &self.last_error {
            return GoogleTilesStatus::Error {
                message: err.clone(),
            };
        }
        let loaded_tiles = self.resident_count();
        if self.root_idx.is_none() || (loaded_tiles == 0 && self.in_flight > 0) {
            return GoogleTilesStatus::Connecting;
        }
        GoogleTilesStatus::Active {
            loaded_tiles,
            drawn_tiles: self.drawn.len(),
            in_flight: self.in_flight,
            attribution: self.last_attribution.clone(),
        }
    }

    pub(crate) fn step(
        &mut self,
        runtime: &SharedMapRuntime,
        frame: &SlotTilesFrame,
        water_mask: &crate::water::OsmWaterMask,
    ) {
        self.frame_counter = self.frame_counter.wrapping_add(1);
        self.drain_transport();

        let Some(cfg) = self.config.clone() else {
            #[cfg(test)]
            if self.test_injected {
                return;
            }
            self.drawn.clear();
            return;
        };

        if let Some(started) = self.session_started_at
            && started.elapsed() >= SESSION_REFRESH_INTERVAL
        {
            debug!("refreshing Google 3D Tiles root session before 3h expiry");
            session_cache::invalidate_root_session();
            self.reset_session();
            self.config = Some(cfg.clone());
        }

        if self.root_idx.is_none() && !self.root_requested && self.last_error.is_none() {
            if let Some(cached) = session_cache::load_valid_root_session(&cfg) {
                self.root_requested = true;
                self.session_from_cache = true;
                self.session_started_at = Instant::now()
                    .checked_sub(Duration::from_secs(cached.age_secs))
                    .or_else(|| Some(Instant::now()));
                self.ingest_root_tileset(&cfg.root_url, &cached.root_json, false);
                debug!(
                    age_s = cached.age_secs,
                    "reused <3h Google 3D Tiles root session without network root request"
                );
            } else if !self.throttle.is_cooling_down() && self.throttle.can_dispatch() {
                self.throttle.consume();
                self.root_requested = true;
                self.session_from_cache = false;
                self.session_started_at = Some(Instant::now());
                self.in_flight = self.in_flight.wrapping_add(1);
                self.transport.spawn_fetch(
                    runtime,
                    self.generation,
                    FetchKind::RootTileset,
                    cfg.root_url.clone(),
                    &cfg.auth,
                );
            }
        }

        let Some(root_idx) = self.root_idx else {
            self.drawn.clear();
            return;
        };

        self.refresh_water_pruning(water_mask, frame.stamp.geoid_undulation_m);
        self.traverse_and_dispatch(runtime, &cfg, root_idx, frame);
        self.evict_lru(cfg.max_resident_tiles);
    }

    fn drain_transport(&mut self) {
        let completed = self.transport.drain();
        for item in completed {
            if item.generation != self.generation {
                continue;
            }
            self.in_flight = self.in_flight.saturating_sub(1);
            self.handle_completion(item);
        }
    }

    fn traverse_and_dispatch(
        &mut self,
        runtime: &SharedMapRuntime,
        cfg: &GoogleTilesConfig,
        root_idx: usize,
        frame: &SlotTilesFrame,
    ) {
        let camera =
            TraversalCamera::from_stamp_scaled(&frame.stamp, frame.viewport_px, frame.pixel_ratio);
        let mut picks = Vec::new();
        select_tiles(&self.nodes, root_idx, &camera, cfg.max_sse_px, &mut picks);

        let mut seen_fetch = BTreeSet::new();
        let mut fetches = Vec::new();
        self.drawn.clear();
        let mut drawn_nodes = Vec::new();
        let mut primary_pending: usize = 0;
        let mut foreground_pending: usize = 0;
        for pick in picks {
            match pick {
                TraversalPick::Draw(idx) => {
                    if self.record_draw_pick(idx) {
                        drawn_nodes.push(idx);
                    }
                }
                TraversalPick::Fetch { idx, sse_px } => {
                    self.count_pending_fetch(
                        idx,
                        sse_px,
                        cfg.max_sse_px,
                        &mut primary_pending,
                        &mut foreground_pending,
                    );
                    if seen_fetch.insert(idx) {
                        fetches.push((true, idx, sse_px));
                    }
                }
            }
        }
        let uploads = self.pending_gpu_uploads.len();
        self.primary_pending = primary_pending.saturating_add(uploads);
        self.foreground_pending = foreground_pending.saturating_add(uploads);
        self.has_traversed = true;
        if self.frame_counter.is_multiple_of(4) {
            let mut ahead_picks = Vec::new();
            let ahead_cam = camera.lookahead(LOOKAHEAD_PREFETCH_M);
            select_tiles(
                &self.nodes,
                root_idx,
                &ahead_cam,
                cfg.max_sse_px,
                &mut ahead_picks,
            );
            for pick in ahead_picks {
                if let TraversalPick::Fetch { idx, sse_px } = pick
                    && seen_fetch.insert(idx)
                {
                    fetches.push((false, idx, sse_px));
                }
            }
        }
        if self.last_attribution.is_empty()
            || self.drawn.len() != self.last_drawn_count
            || self.frame_counter.saturating_sub(self.last_attr_frame) >= 30
        {
            self.last_drawn_count = self.drawn.len();
            self.last_attr_frame = self.frame_counter;
            let show_google = !self.drawn.is_empty() && cfg.root_url.contains("googleapis.com");
            let refs: Vec<Option<&str>> = drawn_nodes
                .iter()
                .map(|&idx| self.node_copyright(idx))
                .collect();
            self.last_attribution = aggregate_copyrights(&refs, show_google);
        }
        self.dispatch_fetches(runtime, cfg, fetches);
    }

    fn record_draw_pick(&mut self, idx: usize) -> bool {
        let Some(entry) = self.nodes.get_mut(idx) else {
            return false;
        };
        let TilePayload::Glb {
            state:
                GlbState::Resident {
                    gpu_id,
                    anchors,
                    last_used_frame,
                    ..
                },
            ..
        } = &mut entry.payload
        else {
            return false;
        };
        *last_used_frame = self.frame_counter;
        self.drawn.push(DrawnTile {
            gpu_id: *gpu_id,
            primitive_anchors: Arc::clone(anchors),
        });
        true
    }

    fn node_copyright(&self, idx: usize) -> Option<&str> {
        let entry = self.nodes.get(idx)?;
        match &entry.payload {
            TilePayload::Glb {
                state: GlbState::Resident { copyright, .. },
                ..
            } => copyright.as_deref(),
            _ => None,
        }
    }

    fn count_pending_fetch(
        &self,
        idx: usize,
        sse_px: f64,
        max_sse_px: f64,
        primary_pending: &mut usize,
        foreground_pending: &mut usize,
    ) {
        let Some(node) = self.nodes.get(idx) else {
            return;
        };
        if matches!(
            node.payload,
            TilePayload::Glb {
                state: GlbState::Failed,
                ..
            }
        ) {
            return;
        }
        *primary_pending = primary_pending.wrapping_add(1);
        let is_external = matches!(node.payload, TilePayload::ExternalTileset { .. });
        if is_external || sse_px >= max_sse_px * 2.0 {
            *foreground_pending = foreground_pending.wrapping_add(1);
        }
    }

    #[cfg(test)]
    pub(super) fn seed_progress_test_state(
        &mut self,
        drawn_count: usize,
        primary_pending: usize,
        foreground_pending: usize,
        error: Option<&str>,
    ) {
        self.root_idx = Some(0);
        self.has_traversed = true;
        self.primary_pending = primary_pending;
        self.foreground_pending = foreground_pending;
        self.last_error = error.map(str::to_owned);
        self.drawn = (0..drawn_count)
            .map(|i| DrawnTile {
                gpu_id: i as u64 + 1,
                primitive_anchors: Arc::from([]),
            })
            .collect();
    }
}
