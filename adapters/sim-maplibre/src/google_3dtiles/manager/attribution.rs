//! Fetch dispatch, LRU eviction, upload budgeting, copyright aggregation, and frame transforms.

use std::collections::BTreeMap;
#[cfg(test)]
use std::sync::Arc;

use glam::{DMat3, DMat4, DVec3};

use crate::{
    ConformalFrameStamp, SharedMapRuntime, clip_from_anchor_enu,
    pose::{sphere_enu_basis, unit_sphere_from_geodetic},
};

#[cfg(test)]
use super::super::glb::DecodedGlbTile;
#[cfg(test)]
use super::DrawnTile;
use super::{
    super::{
        auth::GoogleTilesConfig,
        tileset::{BoundingObb, Refine},
        transport::FetchKind,
        traversal::TileTreeNode,
    },
    GlbState, Google3dTilesManager, GpuSyncBatch, PrimAnchor, TileEntry, TilePayload,
};

impl TileTreeNode for TileEntry {
    fn obb(&self) -> &BoundingObb {
        &self.obb
    }

    fn geometric_error(&self) -> f64 {
        self.geometric_error
    }

    fn refine(&self) -> Refine {
        self.refine
    }

    fn has_content(&self) -> bool {
        !matches!(self.payload, TilePayload::Empty)
    }

    fn content_ready(&self) -> bool {
        matches!(
            self.payload,
            TilePayload::Glb {
                state: GlbState::Resident {
                    gpu_ready: true,
                    ..
                },
                ..
            }
        )
    }

    fn children(&self) -> &[usize] {
        &self.children
    }

    fn water_pruned(&self) -> bool {
        self.water_pruned
    }
}

/// Maximum decoded tile GPU uploads per frame so streaming never causes frame spikes.
const MAX_GPU_UPLOADS_PER_FRAME: usize = 4;

/// Per-frame camera/globe projection precomputed once before looping over tile primitives.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SlotProjection {
    clip_from_anchor: DMat4,
    anchor_from_globe: DMat3,
    anchor_u: DVec3,
    r_anchor: f64,
    body_radius_m: f64,
    net_vertical_m: f64,
}

impl SlotProjection {
    pub(crate) fn from_stamp(stamp: &ConformalFrameStamp, vertical_offset_m: f64) -> Option<Self> {
        let body_radius_m = stamp.render_body.radius_meters;
        if !body_radius_m.is_finite() || body_radius_m <= 0.0 {
            return None;
        }
        let [ae, an, au] = sphere_enu_basis(stamp.anchor.lat_deg, stamp.anchor.lon_deg);
        let anchor_from_globe = DMat3::from_cols(ae, an, au).transpose();
        let anchor_geo = sim_geo::Geodetic::from_degrees(
            stamp.anchor.lat_deg,
            stamp.anchor.lon_deg,
            stamp.anchor.altitude_msl_m,
        );
        let anchor_u = unit_sphere_from_geodetic(&anchor_geo);
        Some(Self {
            clip_from_anchor: clip_from_anchor_enu(stamp),
            anchor_from_globe,
            anchor_u,
            r_anchor: body_radius_m + stamp.anchor.altitude_msl_m,
            body_radius_m,
            net_vertical_m: vertical_offset_m - stamp.geoid_undulation_m,
        })
    }

    pub(crate) fn tile_transforms(&self, anchor: PrimAnchor) -> Option<(glam::Mat4, glam::Mat4)> {
        let point_u = unit_sphere_from_geodetic(&anchor.anchor_geo);
        if self.anchor_u.dot(point_u) <= 0.0 {
            return None;
        }
        let r_point = self.body_radius_m + anchor.anchor_geo.height_m + self.net_vertical_m;
        let delta_globe = point_u * r_point - self.anchor_u * self.r_anchor;
        let pos_anchor_enu = self.anchor_from_globe * delta_globe;
        let [pe, pn, pu] =
            sphere_enu_basis(anchor.anchor_geo.lat_deg(), anchor.anchor_geo.lon_deg());
        let tile_to_anchor_rot =
            (self.anchor_from_globe * DMat3::from_cols(pe, pn, pu)) * anchor.ecef_to_tile_enu;
        let enu_from_tile =
            DMat4::from_translation(pos_anchor_enu) * DMat4::from_mat3(tile_to_anchor_rot);
        let clip_from_tile = self.clip_from_anchor * enu_from_tile;
        Some((clip_from_tile.as_mat4(), enu_from_tile.as_mat4()))
    }
}

impl Google3dTilesManager {
    pub(super) fn dispatch_fetches(
        &mut self,
        runtime: &SharedMapRuntime,
        cfg: &GoogleTilesConfig,
        fetches: Vec<(bool, usize, f64)>,
    ) {
        let mut ranked: Vec<(bool, bool, f64, usize)> = fetches
            .into_iter()
            .filter_map(|(primary, idx, sse)| {
                let entry = self.nodes.get(idx)?;
                let is_ext = matches!(entry.payload, TilePayload::ExternalTileset { .. });
                Some((primary, is_ext, sse, idx))
            })
            .collect();
        // Order: on-screen fetches first, external `.json` ahead of `.glb`, highest SSE first.
        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.2.total_cmp(&a.2))
        });
        for (_, _, _, tile_idx) in ranked {
            if self.in_flight >= cfg.max_concurrent_fetches || !self.throttle.can_dispatch() {
                break;
            }
            let Some(entry) = self.nodes.get_mut(tile_idx) else {
                continue;
            };
            let world_from_local = entry.world_from_local;
            match &mut entry.payload {
                TilePayload::ExternalTileset { url, requested } if !*requested => {
                    *requested = true;
                    self.throttle.consume();
                    self.in_flight = self.in_flight.wrapping_add(1);
                    self.transport.spawn_fetch(
                        runtime,
                        self.generation,
                        FetchKind::ChildTileset { tile_idx },
                        url.clone(),
                        &cfg.auth,
                    );
                }
                TilePayload::Glb { url, state } if matches!(state, GlbState::Unloaded) => {
                    *state = GlbState::Fetching;
                    self.throttle.consume();
                    self.in_flight = self.in_flight.wrapping_add(1);
                    self.transport.spawn_fetch(
                        runtime,
                        self.generation,
                        FetchKind::TileGlb {
                            tile_idx,
                            world_from_local,
                        },
                        url.clone(),
                        &cfg.auth,
                    );
                }
                _ => {}
            }
        }
    }

    pub(super) fn resident_count(&self) -> usize {
        self.nodes
            .iter()
            .filter(|n| {
                matches!(
                    n.payload,
                    TilePayload::Glb {
                        state: GlbState::Resident { .. },
                        ..
                    }
                )
            })
            .count()
    }

    pub(super) fn evict_lru(&mut self, max_resident: usize) {
        let current = self.resident_count();
        if current <= max_resident.max(1) {
            return;
        }
        let mut candidates: Vec<(u64, usize)> = self
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| {
                if let TilePayload::Glb {
                    state:
                        GlbState::Resident {
                            gpu_ready: true,
                            last_used_frame,
                            ..
                        },
                    ..
                } = &entry.payload
                    && self.frame_counter.saturating_sub(*last_used_frame) > 300
                {
                    Some((*last_used_frame, idx))
                } else {
                    None
                }
            })
            .collect();
        candidates.sort_by_key(|&(used, _)| used);
        let to_evict = current.saturating_sub(max_resident.max(1));
        for &(_, idx) in candidates.iter().take(to_evict) {
            if let Some(entry) = self.nodes.get_mut(idx)
                && let TilePayload::Glb { state, .. } = &mut entry.payload
                && let GlbState::Resident { gpu_id, .. } =
                    std::mem::replace(state, GlbState::Unloaded)
            {
                self.pending_gpu_evictions.push(gpu_id);
            }
        }
    }

    pub(crate) fn take_gpu_sync(&mut self) -> GpuSyncBatch {
        let budget = MAX_GPU_UPLOADS_PER_FRAME.min(self.pending_gpu_uploads.len());
        let mut uploads = Vec::with_capacity(budget);
        for _ in 0..budget {
            let Some((tile_idx, gpu_id, decoded)) = self.pending_gpu_uploads.pop_front() else {
                break;
            };
            if let Some(entry) = self.nodes.get_mut(tile_idx)
                && let TilePayload::Glb {
                    state: GlbState::Resident { gpu_ready, .. },
                    ..
                } = &mut entry.payload
            {
                *gpu_ready = true;
            }
            uploads.push((gpu_id, decoded));
        }
        GpuSyncBatch {
            clear: std::mem::take(&mut self.pending_gpu_clear),
            evictions: std::mem::take(&mut self.pending_gpu_evictions),
            uploads,
            drawn: self.drawn.clone(),
            vertical_offset_m: self.config.as_ref().map_or(0.0, |c| c.vertical_offset_m),
        }
    }

    #[cfg(test)]
    pub(crate) fn inject_test_tile(&mut self, decoded: DecodedGlbTile, copyright: Option<String>) {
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
        self.drawn = vec![DrawnTile {
            gpu_id,
            primitive_anchors: anchors,
        }];
        self.last_attribution = aggregate_copyrights(&[copyright.as_deref()], false);
        self.pending_gpu_uploads
            .push_back((usize::MAX, gpu_id, decoded));
        self.test_injected = true;
    }

    pub(super) fn refresh_water_pruning(
        &mut self,
        mask: &crate::water::OsmWaterMask,
        geoid_undulation_m: f64,
    ) {
        let version = mask.version();
        if version == 0 || (self.last_water_mask_version == version && !self.water_nodes_dirty) {
            return;
        }
        self.last_water_mask_version = version;
        self.water_nodes_dirty = false;
        let mut pruned_total = 0_usize;
        for entry in &mut self.nodes {
            if entry.water_mask_version != version {
                entry.water_mask_version = version;
                entry.water_pruned =
                    mask.is_pure_open_water(&entry.obb, entry.geometric_error, geoid_undulation_m);
            }
            if entry.water_pruned {
                pruned_total = pruned_total.wrapping_add(1);
            }
        }
        self.water_pruned_count = pruned_total;
    }
}

/// Aggregates `asset.copyright` tokens by frequency per Google Map Tiles attribution policy.
pub(crate) fn aggregate_copyrights(items: &[Option<&str>], ensure_google: bool) -> String {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for raw in items.iter().flatten() {
        for part in raw.split(';') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let entry = counts.entry(trimmed.to_owned()).or_insert(0);
            *entry = entry.wrapping_add(1);
        }
    }
    if ensure_google && !counts.keys().any(|k| k.eq_ignore_ascii_case("Google")) {
        counts.insert("Google".to_owned(), usize::MAX);
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .take(6)
        .map(|(name, _)| name)
        .collect::<Vec<_>>()
        .join(", ")
}
