//! Unified NOTAM/TFR/Briefing ingestion, `CacheStore` persistence, and 3D `AirspaceCoordinator` sync.

use super::FlightDeckSession;
use flightdeck_map::airspace::query::InspectedAirspaceHit;
use flightdeck_map::airspace::tfr::TfrOverlay;
use flightdeck_notam::{
    BriefingArchiveEntry, BriefingItemBadgeEntry, FacilityNotamSummary, NotamCoordinator,
    NotamError, NotamStatusSummary, NoticeDeltaSummary, SyncAction, SyncContext,
};
use flightdeck_store::CacheStore;
use std::collections::BTreeMap;

impl FlightDeckSession {
    /// Opens `Caches/flightdeck-cache.redb` at `path`, restores persisted notices, and updates 3D SVS.
    ///
    /// # Errors
    ///
    /// Returns [`NotamError::Store`] if the native `redb` cache cannot be initialized.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_cache_store(
        &mut self,
        path: impl AsRef<std::path::Path>,
        now_utc_s: i64,
    ) -> Result<(), NotamError> {
        let store = CacheStore::open(path)?;
        let restored = NotamCoordinator::load_from_cache(&store, now_utc_s)?;
        self.restore_cached_weather(&store, now_utc_s);
        self.notam = restored;
        self.cache_store = Some(store);
        self.sync_airspace_notices(now_utc_s);
        Ok(())
    }

    /// Initializes an in-memory [`CacheStore`] (used on `wasm32` OPFS/IndexedDB bridges and tests).
    ///
    /// # Errors
    ///
    /// Returns [`NotamError::Store`] if in-memory initialization fails.
    pub fn open_in_memory_cache_store(&mut self, now_utc_s: i64) -> Result<(), NotamError> {
        let store = CacheStore::in_memory()?;
        self.notam.flush_to_cache(&store)?;
        self.cache_store = Some(store);
        self.sync_airspace_notices(now_utc_s);
        Ok(())
    }

    /// Exports the persisted notice cache snapshot as portable bytes (for WASM OPFS/IndexedDB).
    ///
    /// # Errors
    ///
    /// Returns [`NotamError::Store`] on serialization failure.
    pub fn export_cache_bytes(&mut self) -> Result<Vec<u8>, NotamError> {
        if let Some(store) = &self.cache_store {
            self.notam.flush_to_cache(store)?;
            return Ok(store.export_bytes()?);
        }
        let store = CacheStore::in_memory()?;
        self.notam.flush_to_cache(&store)?;
        Ok(store.export_bytes()?)
    }

    /// Imports a portable snapshot buffer, restores [`NotamCoordinator`], and updates 3D SVS.
    ///
    /// # Errors
    ///
    /// Returns [`NotamError`] if the snapshot is malformed or store initialization fails.
    pub fn import_cache_bytes(&mut self, bytes: &[u8], now_utc_s: i64) -> Result<(), NotamError> {
        let store = match &self.cache_store {
            Some(existing) => {
                existing.import_bytes(bytes)?;
                let loaded = NotamCoordinator::load_from_cache(existing, now_utc_s)?;
                let cloned = CacheStore::in_memory()?;
                if cloned.import_bytes(bytes).is_ok() {
                    self.restore_cached_weather(&cloned, now_utc_s);
                }
                self.notam = loaded;
                self.sync_airspace_notices(now_utc_s);
                return Ok(());
            }
            None => CacheStore::in_memory()?,
        };
        store.import_bytes(bytes)?;
        let loaded = NotamCoordinator::load_from_cache(&store, now_utc_s)?;
        self.restore_cached_weather(&store, now_utc_s);
        self.notam = loaded;
        self.cache_store = Some(store);
        self.sync_airspace_notices(now_utc_s);
        Ok(())
    }

    /// Read-only access to the session's unified [`NotamCoordinator`].
    #[must_use]
    pub const fn notam(&self) -> &NotamCoordinator {
        &self.notam
    }

    /// Mutable access to the session's unified [`NotamCoordinator`].
    pub fn notam_mut(&mut self) -> &mut NotamCoordinator {
        &mut self.notam
    }

    /// Updates viewport, ownship, route, and auth context for sync planning and LRU exemptions.
    pub fn update_notice_context(&mut self, context: SyncContext) {
        self.notam.update_context(context);
    }

    /// Computes debounced [`SyncAction`]s for thin Swift / WASM fetch shells.
    #[must_use]
    pub fn plan_notice_sync(&mut self, now_utc_s: i64) -> Vec<SyncAction> {
        self.notam.plan_sync(now_utc_s)
    }

    /// Replaces the FAA Graphic TFR index, refreshes 3D SVS notices, and flushes `CacheStore`.
    ///
    /// # Errors
    ///
    /// Returns [`NotamError`] if the JSON index is invalid or cache flush fails.
    pub fn ingest_graphic_tfr_index(
        &mut self,
        index_json: &str,
        now_utc_s: i64,
    ) -> Result<NoticeDeltaSummary, NotamError> {
        let delta = self.notam.ingest_graphic_tfr_index(index_json, now_utc_s)?;
        self.sync_and_flush(now_utc_s);
        Ok(delta)
    }

    /// Supplies downloaded Graphic TFR XML details (`fdc_id -> xml`), refreshing 3D SVS & cache.
    pub fn ingest_graphic_tfr_details(
        &mut self,
        details: &BTreeMap<String, String>,
        now_utc_s: i64,
    ) -> NoticeDeltaSummary {
        let delta = self.notam.ingest_graphic_tfr_details(details, now_utc_s);
        self.sync_and_flush(now_utc_s);
        delta
    }

    /// Records a Graphic TFR fetch failure without wiping cached TFRs.
    pub fn ingest_graphic_tfr_error(
        &mut self,
        status_code: u16,
        retry_after_s: Option<i64>,
        reason: &str,
        now_utc_s: i64,
    ) {
        self.notam
            .ingest_graphic_tfr_error(status_code, retry_after_s, reason, now_utc_s);
        self.flush_cache_only();
    }

    /// Ingests an `nms-relay` JSON envelope, updates 3D SVS `NoticesStore`, and flushes cache.
    ///
    /// # Errors
    ///
    /// Returns [`NotamError::Json`] if `envelope_json` cannot be decoded.
    pub fn ingest_nms_json(
        &mut self,
        source_id: &str,
        scope_key: &str,
        envelope_json: &str,
        etag: Option<String>,
        now_utc_s: i64,
    ) -> Result<NoticeDeltaSummary, NotamError> {
        let delta =
            self.notam
                .ingest_nms_json(source_id, scope_key, envelope_json, etag, now_utc_s)?;
        self.sync_and_flush(now_utc_s);
        Ok(delta)
    }

    /// Handles an HTTP `304 Not Modified` confirmation for an NMS scope.
    pub fn ingest_nms_not_modified(
        &mut self,
        source_id: &str,
        scope_key: &str,
        etag: Option<String>,
        cursor_utc: Option<String>,
        now_utc_s: i64,
    ) -> NoticeDeltaSummary {
        let delta = self
            .notam
            .ingest_nms_not_modified(source_id, scope_key, etag, cursor_utc, now_utc_s);
        self.flush_cache_only();
        delta
    }

    /// Records an NMS fetch error while keeping cached notices intact as `STALE`.
    pub fn ingest_nms_error(
        &mut self,
        source_id: &str,
        scope_key: &str,
        status_code: u16,
        retry_after_s: Option<i64>,
        reason: &str,
        now_utc_s: i64,
    ) {
        self.notam.ingest_nms_error(
            source_id,
            scope_key,
            status_code,
            retry_after_s,
            reason,
            now_utc_s,
        );
        self.flush_cache_only();
    }

    /// Clears persisted backoff and planner debounces for `source_id` and flushes cache metadata.
    pub fn clear_notice_backoff(&mut self, source_id: &str) {
        self.notam.clear_source_backoff(source_id);
        self.flush_cache_only();
    }

    /// Archives an official Leidos briefing record, updates 3D/2D enrichment, and flushes cache.
    pub fn ingest_briefing_archive(
        &mut self,
        entry: BriefingArchiveEntry,
        now_utc_s: i64,
    ) -> NoticeDeltaSummary {
        let delta = self.notam.ingest_briefing(entry, now_utc_s);
        self.sync_and_flush(now_utc_s);
        delta
    }

    /// Advances offline notice validity to `now_utc_s`, refreshing 3D SVS notices.
    pub fn advance_notices_time(&mut self, now_utc_s: i64) -> NotamStatusSummary {
        let status = self.notam.advance_time(now_utc_s);
        self.sync_and_flush(now_utc_s);
        status
    }

    /// Current coordinator status and freshness summary.
    #[must_use]
    pub fn notice_status(&self, now_utc_s: i64) -> NotamStatusSummary {
        self.notam.status(now_utc_s)
    }

    /// Unified 2D Graphic + non-graphic TFR GeoJSON overlay snapshot.
    #[must_use]
    pub fn tfr_overlay(&self, now_utc_s: i64) -> TfrOverlay {
        self.notam.tfr_overlay(now_utc_s)
    }

    /// Unified 2D hazards GeoJSON (SUAs, runway closures, airport & non-duplicate briefing NOTAMs).
    #[must_use]
    pub fn notice_hazards_geojson(&self, now_utc_s: i64) -> String {
        self.notam.hazards_geojson(now_utc_s)
    }

    /// Unified tap/long-press TFR & notice hits at `(lat_deg, lon_deg)`.
    #[must_use]
    pub fn notice_hits_at(
        &self,
        now_utc_s: i64,
        lat_deg: f64,
        lon_deg: f64,
    ) -> Vec<InspectedAirspaceHit> {
        self.notam.hits_at(now_utc_s, lat_deg, lon_deg)
    }

    /// Live airport-scoped NOTAM summary with DOM <-> ICAO twin suppression.
    #[must_use]
    pub fn facility_notams(&self, code: &str, now_utc_s: i64) -> FacilityNotamSummary {
        self.notam.facility_notams(code, now_utc_s)
    }

    /// Live NMS status badges for a retained Leidos briefing archive entry.
    #[must_use]
    pub fn briefing_status_badges(
        &self,
        briefing_id: &str,
        now_utc_s: i64,
    ) -> Vec<BriefingItemBadgeEntry> {
        self.notam.briefing_status_badges(briefing_id, now_utc_s)
    }

    fn sync_airspace_notices(&mut self, now_utc_s: i64) {
        if now_utc_s > 0 {
            self.epoch = world_core::DecimalYear::from_unix_seconds(now_utc_s);
        }
        let store = self.notam.world_notices(now_utc_s);
        self.airspace.replace_notices(store);
    }

    fn flush_cache_only(&mut self) {
        if let Some(store) = &self.cache_store {
            self.notam.flush_to_cache(store).ok();
        }
    }

    fn sync_and_flush(&mut self, now_utc_s: i64) {
        self.sync_airspace_notices(now_utc_s);
        self.flush_cache_only();
    }
}
