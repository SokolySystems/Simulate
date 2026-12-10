//! Tileset ingestion, in-place external JSON grafting, and coarse globe tile suppression.

use std::sync::Arc;

use glam::DMat4;
use tracing::{debug, info, warn};

use super::{
    super::{
        auth::{extract_session_param, redact_url, resolve_child_uri},
        glb::DecodedGlbTile,
        session_cache,
        tileset::{Refine, TileNode, TilesetFile, mat4_from_tile_transform},
        transport::{FetchCompletion, FetchError, FetchKind, FetchPayload},
    },
    GlbState, Google3dTilesManager, PrimAnchor, TileEntry, TilePayload,
};

/// Maximum geometric error (metres) for which a GLB tile may be fetched/drawn when finer children exist.
/// Suppresses coarse ocean/continent blobs while crisp `maplibre` terrain stands in during session warmup.
const MAX_RENDERABLE_GEOMETRIC_ERROR_M: f64 = 80.0;

impl Google3dTilesManager {
    pub(super) fn handle_completion(&mut self, item: FetchCompletion) {
        let payload = match item.result {
            Ok(payload) => {
                self.throttle.on_success();
                payload
            }
            Err(err) => {
                self.handle_fetch_error(item.kind, &err);
                return;
            }
        };

        match (item.kind, payload) {
            (FetchKind::RootTileset, FetchPayload::Bytes(bytes)) => {
                self.ingest_root_tileset(&item.source_url, &bytes, true);
            }
            (FetchKind::ChildTileset { tile_idx }, FetchPayload::Bytes(bytes)) => {
                self.ingest_child_tileset(tile_idx, &item.source_url, &bytes);
            }
            (FetchKind::TileGlb { tile_idx, .. }, FetchPayload::DecodedGlb(decoded)) => {
                self.ingest_decoded_glb(tile_idx, *decoded);
            }
            _ => {}
        }
    }

    fn handle_fetch_error(&mut self, kind: FetchKind, err: &FetchError) {
        if matches!(err.status, Some(429 | 503)) {
            if self.throttle.on_rate_limited(err.retry_after_s) {
                warn!(
                    status = ?err.status,
                    retry_after_s = ?err.retry_after_s,
                    "Google 3D Tiles rate limited; throttling client fetches and retrying after backoff"
                );
            } else {
                debug!(status = ?err.status, "deferred rate-limited tile for retry");
            }
            self.requeue_after_throttle(kind);
            return;
        }
        if matches!(err.status, Some(400 | 401 | 403))
            && !matches!(kind, FetchKind::RootTileset)
            && self.session_from_cache
            && !self.retried_cached_session
        {
            info!("cached Google 3D Tiles root session expired; requesting a fresh root session");
            session_cache::invalidate_root_session();
            let cfg = self.config.clone();
            self.reset_session();
            self.retried_cached_session = true;
            self.config = cfg;
            return;
        }
        match kind {
            FetchKind::RootTileset => {
                warn!(status = ?err.status, detail = %err.message, "3D tiles root request failed");
                self.root_requested = false;
                self.last_error = Some(err.message.clone());
            }
            FetchKind::ChildTileset { tile_idx } => {
                debug!(status = ?err.status, detail = %err.message, "child tileset fetch skipped");
                if let Some(node) = self.nodes.get_mut(tile_idx) {
                    node.payload = TilePayload::Empty;
                }
            }
            FetchKind::TileGlb { tile_idx, .. } => {
                debug!(status = ?err.status, detail = %err.message, "tile glb fetch failed");
                if let Some(node) = self.nodes.get_mut(tile_idx)
                    && let TilePayload::Glb { state, .. } = &mut node.payload
                {
                    *state = GlbState::Failed;
                }
            }
        }
    }

    fn requeue_after_throttle(&mut self, kind: FetchKind) {
        match kind {
            FetchKind::RootTileset => self.root_requested = false,
            FetchKind::ChildTileset { tile_idx } => {
                if let Some(node) = self.nodes.get_mut(tile_idx)
                    && let TilePayload::ExternalTileset { requested, .. } = &mut node.payload
                {
                    *requested = false;
                }
            }
            FetchKind::TileGlb { tile_idx, .. } => {
                if let Some(node) = self.nodes.get_mut(tile_idx)
                    && let TilePayload::Glb { state, .. } = &mut node.payload
                {
                    *state = GlbState::Unloaded;
                }
            }
        }
    }

    pub(super) fn ingest_root_tileset(
        &mut self,
        source_url: &str,
        bytes: &[u8],
        save_to_cache: bool,
    ) {
        let file: TilesetFile = match serde_json::from_slice(bytes) {
            Ok(file) => file,
            Err(err) => {
                self.last_error = Some(redact_url(&format!(
                    "invalid root tileset JSON from {}: {err}",
                    redact_url(source_url)
                )));
                return;
            }
        };
        if save_to_cache && let Some(cfg) = &self.config {
            session_cache::save_root_session(cfg, bytes);
        }
        let root_session = extract_session_param(source_url);
        let _root_copyright = file.asset.as_ref().and_then(|a| a.copyright.clone());
        self.nodes.clear();
        self.root_idx = self.insert_subtree(
            &file.root,
            DMat4::IDENTITY,
            source_url,
            root_session.as_deref(),
            Refine::Replace,
        );
        self.water_nodes_dirty = true;
        self.last_error = None;
    }

    fn ingest_child_tileset(&mut self, tile_idx: usize, source_url: &str, bytes: &[u8]) {
        let file: TilesetFile = match serde_json::from_slice(bytes) {
            Ok(file) => file,
            Err(err) => {
                warn!(error = %err, url = %redact_url(source_url), "child tileset JSON parse failed");
                if let Some(node) = self.nodes.get_mut(tile_idx) {
                    node.payload = TilePayload::Empty;
                }
                return;
            }
        };
        let Some((parent_world, inherited_session, inherited_refine)) =
            self.nodes.get(tile_idx).map(|n| {
                let sess = extract_session_param(source_url).or_else(|| n.session.clone());
                (n.world_from_local, sess, n.refine)
            })
        else {
            return;
        };
        let Some(grafted) = self.build_node_entry(
            &file.root,
            parent_world,
            source_url,
            inherited_session.as_deref(),
            inherited_refine,
        ) else {
            if let Some(node) = self.nodes.get_mut(tile_idx) {
                node.payload = TilePayload::Empty;
            }
            return;
        };
        if let Some(slot) = self.nodes.get_mut(tile_idx) {
            *slot = grafted;
            self.water_nodes_dirty = true;
        }
    }

    fn ingest_decoded_glb(&mut self, tile_idx: usize, decoded: DecodedGlbTile) {
        if decoded.primitives.is_empty() {
            if let Some(node) = self.nodes.get_mut(tile_idx) {
                node.payload = TilePayload::Empty;
            }
            return;
        }
        let gpu_id = self.next_gpu_id;
        self.next_gpu_id = self.next_gpu_id.wrapping_add(1);
        let anchors: Arc<[PrimAnchor]> = decoded
            .primitives
            .iter()
            .map(|p| PrimAnchor {
                anchor_geo: p.anchor_geo,
                ecef_to_tile_enu: p.ecef_to_tile_enu,
            })
            .collect::<Vec<_>>()
            .into();
        let copyright = decoded.copyright.clone();
        let frame = self.frame_counter;
        if let Some(node) = self.nodes.get_mut(tile_idx) {
            node.payload = TilePayload::Glb {
                url: match &node.payload {
                    TilePayload::Glb { url, .. } => url.clone(),
                    _ => String::new(),
                },
                state: GlbState::Resident {
                    gpu_id,
                    gpu_ready: false,
                    copyright,
                    anchors,
                    last_used_frame: frame,
                },
            };
            self.pending_gpu_uploads
                .push_back((tile_idx, gpu_id, decoded));
        }
    }

    fn build_node_entry(
        &mut self,
        node: &TileNode,
        parent_world: DMat4,
        base_url: &str,
        inherited_session: Option<&str>,
        inherited_refine: Refine,
    ) -> Option<TileEntry> {
        let world_from_local = parent_world * mat4_from_tile_transform(node.transform);
        let obb = node.bounding_volume.bounding_obb_ecef(world_from_local)?;
        let content_uri = node
            .content
            .as_ref()
            .and_then(|c| c.resolved_uri())
            .and_then(|uri| resolve_child_uri(base_url, uri, inherited_session));
        let session = content_uri
            .as_deref()
            .and_then(extract_session_param)
            .or_else(|| inherited_session.map(str::to_owned));
        let geometric_error = node.geometric_error.max(0.0);
        let refine = node.refine.unwrap_or(inherited_refine);

        let mut payload = classify_payload(content_uri);
        if matches!(payload, TilePayload::Glb { .. })
            && !node.children.is_empty()
            && geometric_error > MAX_RENDERABLE_GEOMETRIC_ERROR_M
        {
            payload = TilePayload::Empty;
        }

        let mut children = Vec::with_capacity(node.children.len());
        for child in &node.children {
            if let Some(idx) = self.insert_subtree(
                child,
                world_from_local,
                base_url,
                session.as_deref(),
                refine,
            ) {
                children.push(idx);
            }
        }
        Some(TileEntry {
            world_from_local,
            obb,
            geometric_error,
            refine,
            session,
            payload,
            children,
            water_mask_version: 0,
            water_pruned: false,
        })
    }

    fn insert_subtree(
        &mut self,
        node: &TileNode,
        parent_world: DMat4,
        base_url: &str,
        inherited_session: Option<&str>,
        inherited_refine: Refine,
    ) -> Option<usize> {
        let entry = self.build_node_entry(
            node,
            parent_world,
            base_url,
            inherited_session,
            inherited_refine,
        )?;
        let idx = self.nodes.len();
        self.nodes.push(entry);
        Some(idx)
    }
}

pub(super) fn classify_payload(content_uri: Option<String>) -> TilePayload {
    let Some(url) = content_uri else {
        return TilePayload::Empty;
    };
    let path_only = url.split('?').next().unwrap_or(&url);
    if path_only.ends_with(".json") || path_only.ends_with(".JSON") {
        TilePayload::ExternalTileset {
            url,
            requested: false,
        }
    } else {
        TilePayload::Glb {
            url,
            state: GlbState::Unloaded,
        }
    }
}
