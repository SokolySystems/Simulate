//! Stateful [`NotamCoordinator`] owning Graphic TFR, multi-source fusion, planning, and projections.

mod ingest;
mod persistence;
mod prune;

use crate::env_gate;
use crate::error::NotamError;
use crate::model::{
    BriefingArchiveEntry, ClientTombstone, FacilityNotamSummary, NotamStatusSummary,
    NoticeDeltaSummary,
};
use crate::planner::{SyncAction, SyncContext, SyncPlanner};
use crate::project::{
    project_facility_notams, project_hazards_geojson, project_hits_at, project_tfr_overlay,
    project_world_notices,
};
use crate::source::{FAA_GRAPHIC_TFR, FAA_NMS, GRAPHIC_TFR_STALE_S, NMS_STALE_S, SourceHealth};
use crate::wire::{NmsNotamItem, format_unix_rfc3339, parse_rfc3339_unix_s};
use flightdeck_map::airspace::query::InspectedAirspaceHit;
use flightdeck_map::airspace::tfr::{TfrCatalog, TfrOverlay, TfrRequest};
use flightdeck_store::CacheWriteBatch;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use world_notices::NoticesStore;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct StoredContribution {
    pub(super) item: NmsNotamItem,
    pub(super) confirmed_utc_s: i64,
}

/// Unified pure-Rust EFB coordinator for FAA Graphic TFRs, NMS NOTAMs, global feeds, and Leidos briefings.
pub struct NotamCoordinator {
    pub(super) tfr_catalog: TfrCatalog,
    pub(super) contributions: BTreeMap<(String, String), StoredContribution>,
    pub(super) tombstones: BTreeMap<String, ClientTombstone>,
    pub(super) briefings: Vec<BriefingArchiveEntry>,
    pub(super) health: BTreeMap<String, SourceHealth>,
    pub(super) planner: SyncPlanner,
    pub(super) context: SyncContext,
    pub(super) pending_batch: CacheWriteBatch,
    pub(super) meta_dirty: bool,
    pub(super) tfr_dirty: bool,
    pub(super) allow_test_notams: bool,
}

impl Default for NotamCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl NotamCoordinator {
    /// Creates an empty [`NotamCoordinator`] with initial health records.
    #[must_use]
    pub fn new() -> Self {
        let mut health = BTreeMap::new();
        health.insert(
            FAA_GRAPHIC_TFR.to_owned(),
            SourceHealth::new(FAA_GRAPHIC_TFR),
        );
        health.insert(FAA_NMS.to_owned(), SourceHealth::new(FAA_NMS));
        Self {
            tfr_catalog: TfrCatalog::default(),
            contributions: BTreeMap::new(),
            tombstones: BTreeMap::new(),
            briefings: Vec::new(),
            health,
            planner: SyncPlanner::default(),
            context: SyncContext::default(),
            pending_batch: CacheWriteBatch::default(),
            meta_dirty: false,
            tfr_dirty: false,
            allow_test_notams: env_gate::is_staging_build(),
        }
    }

    /// Updates host viewport, ownship, route, and auth context for sync planning and LRU exemptions.
    pub fn update_context(&mut self, context: SyncContext) {
        self.context = context;
    }

    /// Computes debounced sync actions for the thin host network layer.
    #[must_use]
    pub fn plan_sync(&mut self, now_utc_s: i64) -> Vec<SyncAction> {
        let pending = self.tfr_catalog.pending();
        let actions = self
            .planner
            .plan(now_utc_s, &self.context, &self.health, &pending);
        if !actions.is_empty() {
            self.meta_dirty = true;
        }
        actions
    }

    /// Pending FAA XNOTAM XML detail requests not yet downloaded.
    #[must_use]
    pub fn pending_tfr_details(&self) -> Vec<TfrRequest> {
        self.tfr_catalog.pending()
    }

    /// Replaces the FAA Graphic TFR index from `/tfrapi/getTfrList`, dropping cancelled FDCs.
    ///
    /// # Errors
    ///
    /// Returns [`NotamError::Tfr`] if the JSON index is invalid or empty.
    pub fn ingest_graphic_tfr_index(
        &mut self,
        index_json: &str,
        now_utc_s: i64,
    ) -> Result<NoticeDeltaSummary, NotamError> {
        let updated = self.tfr_catalog.reconcile(index_json, now_utc_s)?;
        self.tfr_catalog = updated;
        self.tfr_dirty = true;
        self.meta_dirty = true;
        self.health
            .entry(FAA_GRAPHIC_TFR.to_owned())
            .or_insert_with(|| SourceHealth::new(FAA_GRAPHIC_TFR))
            .record_success(
                now_utc_s,
                format_unix_rfc3339(now_utc_s),
                None,
                "complete",
                "ok",
            );
        Ok(NoticeDeltaSummary {
            ingested: self.tfr_catalog.notice_ids().len(),
            next_change_utc_s: self.next_change_utc(now_utc_s),
            ..NoticeDeltaSummary::default()
        })
    }

    /// Supplies downloaded XNOTAM XML details (`fdc_id -> xml_text`) for pending Graphic TFRs.
    pub fn ingest_graphic_tfr_details(
        &mut self,
        details: &BTreeMap<String, String>,
        now_utc_s: i64,
    ) -> NoticeDeltaSummary {
        let mut ingested = 0_usize;
        for (id, xml) in details {
            if self.tfr_catalog.supply(id, xml) {
                ingested = ingested.wrapping_add(1);
                self.tfr_dirty = true;
            }
        }
        if ingested > 0 {
            self.meta_dirty = true;
            self.health
                .entry(FAA_GRAPHIC_TFR.to_owned())
                .or_insert_with(|| SourceHealth::new(FAA_GRAPHIC_TFR))
                .record_success(
                    now_utc_s,
                    format_unix_rfc3339(now_utc_s),
                    None,
                    "complete",
                    "ok",
                );
        }
        NoticeDeltaSummary {
            ingested,
            next_change_utc_s: self.next_change_utc(now_utc_s),
            ..NoticeDeltaSummary::default()
        }
    }

    /// Records a Graphic TFR fetch failure without discarding cached TFRs.
    pub fn ingest_graphic_tfr_error(
        &mut self,
        status_code: u16,
        retry_after_s: Option<i64>,
        reason: &str,
        now_utc_s: i64,
    ) {
        let label = format_err_label(status_code, reason);
        self.health
            .entry(FAA_GRAPHIC_TFR.to_owned())
            .or_insert_with(|| SourceHealth::new(FAA_GRAPHIC_TFR))
            .record_failure(now_utc_s, &label, retry_after_s);
        self.meta_dirty = true;
    }

    /// Clears persisted backoff/error state for `source_id` and resets planner debounces so the
    /// next sync cycle fetches immediately (for example right after Passkey sign-in).
    pub fn clear_source_backoff(&mut self, source_id: &str) {
        if let Some(health) = self.health.get_mut(source_id) {
            health.backoff_until_utc_s = None;
            health.consecutive_errors = 0;
            health.last_error = None;
            if health.upstream_status != "ok" {
                health.upstream_status = "pending".to_owned();
            }
        }
        self.planner.clear_backoffs_and_debounces();
        self.meta_dirty = true;
    }

    /// Archives an official Leidos briefing record (enforcing max 3 entries & 24h auto-GC).
    pub fn ingest_briefing(
        &mut self,
        entry: BriefingArchiveEntry,
        now_utc_s: i64,
    ) -> NoticeDeltaSummary {
        self.briefings
            .retain(|b| b.briefing_id != entry.briefing_id);
        self.stage_briefing_upsert(&entry);
        self.briefings.push(entry);
        self.briefings
            .sort_by_key(|b| (b.fetched_utc_s, b.briefing_id.clone()));
        let prune = self.prune(now_utc_s);
        NoticeDeltaSummary {
            ingested: 1,
            pruned: prune.briefings_removed,
            removed_pdf_paths: prune.removed_pdf_paths,
            next_change_utc_s: self.next_change_utc(now_utc_s),
            ..NoticeDeltaSummary::default()
        }
    }

    /// Advances offline wall-clock evaluation to `now_utc_s` and returns updated status.
    pub fn advance_time(&mut self, now_utc_s: i64) -> NotamStatusSummary {
        self.prune(now_utc_s);
        self.status(now_utc_s)
    }

    /// Returns the earliest future UTC Unix second when any active/upcoming notice changes state.
    #[must_use]
    pub fn next_change_utc(&self, now_utc_s: i64) -> Option<i64> {
        let tfr_stale = self.is_source_stale(FAA_GRAPHIC_TFR, now_utc_s, GRAPHIC_TFR_STALE_S);
        let mut next = self.tfr_catalog.overlay(now_utc_s, tfr_stale).next_change;
        for ((_, wire_key), stored) in &self.contributions {
            if self.tombstones.contains_key(wire_key) {
                continue;
            }
            if let Some(start) = parse_rfc3339_unix_s(&stored.item.effective_start_utc)
                && start > now_utc_s
            {
                next = next.into_iter().chain(Some(start)).min();
            }
            if let Some(end) = stored
                .item
                .effective_end_utc
                .as_deref()
                .and_then(parse_rfc3339_unix_s)
                && end > now_utc_s
            {
                next = next.into_iter().chain(Some(end)).min();
            }
        }
        next
    }

    /// Unified 2D Graphic + non-graphic TFR GeoJSON overlay snapshot.
    #[must_use]
    pub fn tfr_overlay(&self, now_utc_s: i64) -> TfrOverlay {
        let fused = self.fused_map(now_utc_s);
        let tfr_stale = self.is_source_stale(FAA_GRAPHIC_TFR, now_utc_s, GRAPHIC_TFR_STALE_S);
        let nms_stale = self.is_source_stale(FAA_NMS, now_utc_s, NMS_STALE_S);
        project_tfr_overlay(
            &self.tfr_catalog,
            &fused,
            &self.tombstones,
            now_utc_s,
            tfr_stale,
            nms_stale,
        )
    }

    /// Unified 2D MapLibre GeoJSON for SUA activations, runway closures, airport & briefing NOTAMs.
    #[must_use]
    pub fn hazards_geojson(&self, now_utc_s: i64) -> String {
        let fused = self.fused_map(now_utc_s);
        let nms_stale = self.is_source_stale(FAA_NMS, now_utc_s, NMS_STALE_S);
        project_hazards_geojson(
            &fused,
            &self.tfr_catalog,
            &self.briefings,
            &self.tombstones,
            now_utc_s,
            nms_stale,
        )
    }

    /// Authoritative [`NoticesStore`] projected from live Graphic TFR + NMS notices for 3D SVS/XR.
    #[must_use]
    pub fn world_notices(&self, now_utc_s: i64) -> NoticesStore {
        let fused = self.fused_map(now_utc_s);
        project_world_notices(&self.tfr_catalog, &fused, &self.tombstones, now_utc_s)
    }

    /// Unified tap/long-press TFR & airspace notice hits at `(lat, lon)`.
    #[must_use]
    pub fn hits_at(&self, now_utc_s: i64, lat: f64, lon: f64) -> Vec<InspectedAirspaceHit> {
        let fused = self.fused_map(now_utc_s);
        let tfr_stale = self.is_source_stale(FAA_GRAPHIC_TFR, now_utc_s, GRAPHIC_TFR_STALE_S);
        let nms_stale = self.is_source_stale(FAA_NMS, now_utc_s, NMS_STALE_S);
        project_hits_at(
            &self.tfr_catalog,
            &fused,
            &self.tombstones,
            now_utc_s,
            (tfr_stale, nms_stale),
            (lat, lon),
        )
    }

    /// Live airport-scoped NOTAM list with DOM <-> ICAO twin suppression and honest freshness.
    #[must_use]
    pub fn facility_notams(&self, code: &str, now_utc_s: i64) -> FacilityNotamSummary {
        let fused = self.fused_map(now_utc_s);
        project_facility_notams(code, &fused, &self.health, now_utc_s)
    }

    /// High-level freshness and coverage summary for Swift / UI status pills.
    #[must_use]
    pub fn status(&self, now_utc_s: i64) -> NotamStatusSummary {
        let fused = self.fused_map(now_utc_s);
        let tfr_h = self.health.get(FAA_GRAPHIC_TFR);
        let nms_h = self.health.get(FAA_NMS);
        NotamStatusSummary {
            tfr_count: self.tfr_catalog.notice_ids().len(),
            pending_tfr_details: self.tfr_catalog.pending().len(),
            fused_count: fused.len(),
            tombstone_count: self.tombstones.len(),
            briefing_count: self.briefings.len(),
            tfr_stale: self.is_source_stale(FAA_GRAPHIC_TFR, now_utc_s, GRAPHIC_TFR_STALE_S),
            nms_stale: self.is_source_stale(FAA_NMS, now_utc_s, NMS_STALE_S),
            tfr_as_of_utc_s: tfr_h.and_then(|h| h.last_sync_utc_s),
            nms_as_of_utc_s: nms_h.and_then(|h| h.last_sync_utc_s),
            nms_cursor_utc: nms_h.and_then(|h| h.cursor_utc.clone()),
            tfr_upstream_status: tfr_h
                .map(|h| h.upstream_status.clone())
                .unwrap_or_else(|| "pending".to_owned()),
            nms_upstream_status: nms_h
                .map(|h| h.upstream_status.clone())
                .unwrap_or_else(|| "pending".to_owned()),
            next_change_utc_s: self.next_change_utc(now_utc_s),
            sources: self.health.values().cloned().collect(),
        }
    }

    /// Retained official briefing entries (oldest to newest).
    #[must_use]
    pub fn briefings(&self) -> &[BriefingArchiveEntry] {
        &self.briefings
    }

    /// Underlying FAA Graphic TFR catalog managed by this coordinator.
    #[must_use]
    pub const fn tfr_catalog(&self) -> &TfrCatalog {
        &self.tfr_catalog
    }

    pub(super) fn is_source_stale(
        &self,
        source_id: &str,
        now_utc_s: i64,
        stale_after_s: i64,
    ) -> bool {
        self.health
            .get(source_id)
            .is_none_or(|h| h.is_stale(now_utc_s, stale_after_s))
    }
}

pub(super) fn format_err_label(status_code: u16, reason: &str) -> String {
    if status_code > 0 {
        format!("http_{status_code}")
    } else if reason.trim().is_empty() {
        "offline".to_owned()
    } else {
        reason.trim().to_owned()
    }
}
