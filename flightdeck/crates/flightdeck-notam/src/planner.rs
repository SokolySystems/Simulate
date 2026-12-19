//! Pure sync planner state machine deciding what feeds/scopes to fetch and when.

use crate::key::normalize_facility_code;
use crate::source::{FAA_GRAPHIC_TFR, FAA_NMS, SourceHealth};
use flightdeck_map::airspace::tfr::TfrRequest;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Refresh cadence for public FAA Graphic TFR index (`5 min`).
pub const GRAPHIC_TFR_REFRESH_S: i64 = 300;
/// Refresh cadence for NMS whole-layer stream (`2 min`).
pub const NMS_LAYERS_REFRESH_S: i64 = 120;
/// Refresh cadence for on-demand airport/facility details (`90 s`).
pub const NMS_FACILITY_REFRESH_S: i64 = 90;
/// Refresh cadence for route corridor or quantized viewport point (`3 min`).
pub const NMS_AREA_REFRESH_S: i64 = 180;
/// Minimum interval between planner re-triggers for identical scope (`20 s` debounce).
pub const PLANNER_DEBOUNCE_S: i64 = 20;

/// Current host map, route, flight, and authentication context passed to [`SyncPlanner`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncContext {
    /// Visible map bounds `[min_lat, min_lon, max_lat, max_lon]`.
    #[serde(default)]
    pub viewport_bbox: Option<[f64; 4]>,
    /// Current map zoom level.
    #[serde(default)]
    pub zoom: f64,
    /// Current ownship `(lat_deg, lon_deg)`.
    #[serde(default)]
    pub ownship: Option<[f64; 2]>,
    /// Active route waypoints `[(lat_deg, lon_deg), ...]`.
    #[serde(default)]
    pub route_waypoints: Vec<[f64; 2]>,
    /// Departure/destination/alternate ICAO/FAA codes.
    #[serde(default)]
    pub key_airports: Vec<String>,
    /// Airport currently open in the details sheet, triggering priority on-demand fetch.
    #[serde(default)]
    pub inspected_facility: Option<String>,
    /// Whether the user has a valid OIDC token for `sokoly-cloud` NMS calls.
    #[serde(default)]
    pub authenticated: bool,
    /// Whether network connectivity is available.
    #[serde(default)]
    pub online: bool,
    /// Whether the Graphic TFR / TFR overlay is enabled by the user.
    #[serde(default = "default_true")]
    pub tfr_enabled: bool,
    /// Whether NOTAMs/airspace overlays are enabled.
    #[serde(default = "default_true")]
    pub notams_enabled: bool,
    /// Context change fingerprint forcing immediate refresh on edit.
    #[serde(default)]
    pub route_revision: u64,
}

const fn default_true() -> bool {
    true
}

/// Sync state for one NMS scope (`"layers"`, `"facility:KEWR"`, `"corridor:..."`, `"point:..."`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeSyncState {
    /// Scope key (`"layers"`, `"facility:KEWR"`, ...).
    pub scope_key: String,
    /// Last successful confirmation UTC seconds.
    pub last_sync_utc_s: Option<i64>,
    /// High-water cursor RFC-3339 timestamp to pass as `?since=`.
    pub cursor_utc: Option<String>,
    /// Weak `ETag` for `If-None-Match` (`304 Not Modified`).
    pub etag: Option<String>,
    /// Earliest retry time on scope-specific error/backoff.
    pub backoff_until_utc_s: Option<i64>,
}

/// Concrete HTTP fetch instruction returned to thin Swift/WASM network shells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SyncAction {
    /// Fetch `/tfrapi/getTfrList` from FAA Graphic TFR.
    FetchGraphicTfrIndex,
    /// Fetch pending XNOTAM XML files `/download/detail_*.xml`.
    FetchGraphicTfrDetails {
        /// Deduplicated pending requests.
        requests: Vec<TfrRequest>,
    },
    /// Fetch `GET /v1/nms/notams/layers`.
    FetchNmsLayers {
        /// Scope key (`"layers"`).
        scope_key: String,
        /// Optional RFC-3339 incremental `?since=` cursor.
        since_utc: Option<String>,
        /// Optional `If-None-Match` header value.
        if_none_match: Option<String>,
    },
    /// Fetch `GET /v1/nms/notams/facility/{code}`.
    FetchNmsFacility {
        /// Scope key (`"facility:KEWR"`).
        scope_key: String,
        /// Normalized facility identifier (`"KEWR"`).
        code: String,
        /// Optional `?since=` cursor.
        since_utc: Option<String>,
        /// Optional `If-None-Match` header value.
        if_none_match: Option<String>,
    },
    /// Fetch `POST` / `GET` `/v1/nms/notams/corridor`.
    FetchNmsCorridor {
        /// Scope key (`"corridor:<hash>"`).
        scope_key: String,
        /// Route waypoints `[lat_deg, lon_deg]`.
        waypoints: Vec<[f64; 2]>,
        /// Corridor half-width in NM.
        width_nm: f64,
        /// Optional `?since=` cursor.
        since_utc: Option<String>,
        /// Optional `If-None-Match` header value.
        if_none_match: Option<String>,
    },
    /// Fetch `GET /v1/nms/notams/point` for grid-quantized viewport or ownship center.
    FetchNmsPoint {
        /// Scope key (`"point:<lat_grid>,<lon_grid>"`).
        scope_key: String,
        /// Quantized center latitude in degrees.
        lat: f64,
        /// Quantized center longitude in degrees.
        lon: f64,
        /// Search radius in NM.
        radius_nm: f64,
        /// Optional `?since=` cursor.
        since_utc: Option<String>,
        /// Optional `If-None-Match` header value.
        if_none_match: Option<String>,
    },
}

/// Pure debounced sync planner driven by [`SyncContext`] and [`SourceHealth`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SyncPlanner {
    scopes: BTreeMap<String, ScopeSyncState>,
    last_planned_utc_s: BTreeMap<String, i64>,
}

impl SyncPlanner {
    /// Returns all scopes currently tracked (for persistence).
    #[must_use]
    pub fn scopes(&self) -> &BTreeMap<String, ScopeSyncState> {
        &self.scopes
    }

    /// Restores tracked scope sync states from persistent cache.
    pub fn restore_scopes(&mut self, scopes: BTreeMap<String, ScopeSyncState>) {
        self.scopes = scopes;
    }

    /// Records a successful HTTP 200 or 304 response for `scope_key`.
    pub fn mark_scope_success(
        &mut self,
        scope_key: &str,
        now_utc_s: i64,
        cursor_utc: Option<String>,
        etag: Option<String>,
    ) {
        let entry = self
            .scopes
            .entry(scope_key.to_owned())
            .or_insert_with(|| ScopeSyncState {
                scope_key: scope_key.to_owned(),
                ..ScopeSyncState::default()
            });
        entry.last_sync_utc_s = Some(now_utc_s);
        if let Some(c) = cursor_utc {
            entry.cursor_utc = Some(c);
        }
        if let Some(tag) = etag {
            entry.etag = Some(tag);
        }
        entry.backoff_until_utc_s = None;
    }

    /// Clears persisted cursor/ETag on reset or expired cursor so the next sync fetches full baseline.
    pub fn clear_scope_cursor(&mut self, scope_key: &str) {
        if let Some(entry) = self.scopes.get_mut(scope_key) {
            entry.cursor_utc = None;
            entry.etag = None;
        }
    }

    /// Clears all per-scope backoffs and planner trigger debounces for immediate retry (e.g. post-sign-in).
    pub fn clear_backoffs_and_debounces(&mut self) {
        for entry in self.scopes.values_mut() {
            entry.backoff_until_utc_s = None;
        }
        self.last_planned_utc_s.clear();
    }

    /// Computes ordered, debounced sync actions without issuing any I/O.
    pub fn plan(
        &mut self,
        now_utc_s: i64,
        ctx: &SyncContext,
        health: &BTreeMap<String, SourceHealth>,
        pending_tfr_details: &[TfrRequest],
    ) -> Vec<SyncAction> {
        if !ctx.online {
            return Vec::new();
        }
        let mut actions = Vec::new();
        self.plan_graphic_tfr(now_utc_s, ctx, health, pending_tfr_details, &mut actions);
        if ctx.authenticated && (ctx.tfr_enabled || ctx.notams_enabled) {
            self.plan_nms_scopes(now_utc_s, ctx, health, &mut actions);
        }
        actions
    }

    fn plan_graphic_tfr(
        &mut self,
        now_utc_s: i64,
        ctx: &SyncContext,
        health: &BTreeMap<String, SourceHealth>,
        pending_details: &[TfrRequest],
        actions: &mut Vec<SyncAction>,
    ) {
        if !ctx.tfr_enabled {
            return;
        }
        let tfr_health = health.get(FAA_GRAPHIC_TFR);
        if tfr_health
            .and_then(|h| h.backoff_until_utc_s)
            .is_some_and(|b| now_utc_s < b)
        {
            return;
        }
        let last_sync = tfr_health.and_then(|h| h.last_sync_utc_s);
        let due = last_sync.is_none_or(|t| now_utc_s.saturating_sub(t) >= GRAPHIC_TFR_REFRESH_S);
        if due && self.can_trigger("graphic_tfr:index", now_utc_s) {
            self.record_trigger("graphic_tfr:index", now_utc_s);
            actions.push(SyncAction::FetchGraphicTfrIndex);
        }
        if !pending_details.is_empty() && self.can_trigger("graphic_tfr:details", now_utc_s) {
            self.record_trigger("graphic_tfr:details", now_utc_s);
            actions.push(SyncAction::FetchGraphicTfrDetails {
                requests: pending_details.to_vec(),
            });
        }
    }

    fn plan_nms_scopes(
        &mut self,
        now_utc_s: i64,
        ctx: &SyncContext,
        health: &BTreeMap<String, SourceHealth>,
        actions: &mut Vec<SyncAction>,
    ) {
        let nms_health = health.get(FAA_NMS);
        if nms_health
            .and_then(|h| h.backoff_until_utc_s)
            .is_some_and(|b| now_utc_s < b)
        {
            return;
        }
        if self.scope_due("layers", now_utc_s, NMS_LAYERS_REFRESH_S) {
            let since_utc = self.scopes.get("layers").and_then(|s| s.cursor_utc.clone());
            let if_none_match = self.scopes.get("layers").and_then(|s| s.etag.clone());
            self.record_trigger("layers", now_utc_s);
            actions.push(SyncAction::FetchNmsLayers {
                scope_key: "layers".to_owned(),
                since_utc,
                if_none_match,
            });
        }
        if !ctx.notams_enabled {
            return;
        }
        self.plan_facilities(now_utc_s, ctx, actions);
        self.plan_corridor(now_utc_s, ctx, actions);
        self.plan_viewport_point(now_utc_s, ctx, actions);
    }

    fn plan_facilities(
        &mut self,
        now_utc_s: i64,
        ctx: &SyncContext,
        actions: &mut Vec<SyncAction>,
    ) {
        let mut codes: Vec<String> = Vec::new();
        if let Some(inspected) = &ctx.inspected_facility {
            let up = inspected.trim().to_ascii_uppercase();
            if up.len() >= 3 {
                codes.push(up);
            }
        }
        for code in &ctx.key_airports {
            let up = code.trim().to_ascii_uppercase();
            if up.len() >= 3
                && !codes
                    .iter()
                    .any(|c| normalize_facility_code(c) == normalize_facility_code(&up))
            {
                codes.push(up);
            }
        }
        for code in codes {
            let scope_key = format!("facility:{code}");
            if self.scope_due(&scope_key, now_utc_s, NMS_FACILITY_REFRESH_S) {
                let since_utc = self
                    .scopes
                    .get(&scope_key)
                    .and_then(|s| s.cursor_utc.clone());
                let if_none_match = self.scopes.get(&scope_key).and_then(|s| s.etag.clone());
                self.record_trigger(&scope_key, now_utc_s);
                actions.push(SyncAction::FetchNmsFacility {
                    scope_key,
                    code,
                    since_utc,
                    if_none_match,
                });
            }
        }
    }

    fn plan_corridor(&mut self, now_utc_s: i64, ctx: &SyncContext, actions: &mut Vec<SyncAction>) {
        if ctx.route_waypoints.len() < 2 {
            return;
        }
        let fingerprint = route_scope_hash(&ctx.route_waypoints);
        let scope_key = format!("corridor:{fingerprint:016x}");
        if self.scope_due(&scope_key, now_utc_s, NMS_AREA_REFRESH_S) {
            let since_utc = self
                .scopes
                .get(&scope_key)
                .and_then(|s| s.cursor_utc.clone());
            let if_none_match = self.scopes.get(&scope_key).and_then(|s| s.etag.clone());
            self.record_trigger(&scope_key, now_utc_s);
            actions.push(SyncAction::FetchNmsCorridor {
                scope_key,
                waypoints: ctx.route_waypoints.clone(),
                width_nm: 25.0,
                since_utc,
                if_none_match,
            });
        }
    }

    fn plan_viewport_point(
        &mut self,
        now_utc_s: i64,
        ctx: &SyncContext,
        actions: &mut Vec<SyncAction>,
    ) {
        let viewport_center = ctx
            .viewport_bbox
            .map(|[min_lat, min_lon, max_lat, max_lon]| {
                [(min_lat + max_lat) * 0.5, (min_lon + max_lon) * 0.5]
            });
        let center = match (ctx.ownship, viewport_center) {
            (Some([olat, olon]), Some([vlat, vlon]))
                if (vlat - olat).abs() > 1.5 || (vlon - olon).abs() > 1.5 =>
            {
                Some([vlat, vlon])
            }
            (Some(own), _) => Some(own),
            (None, vp) => vp,
        };
        let Some([lat, lon]) = center else {
            return;
        };
        if !lat.is_finite() || !lon.is_finite() {
            return;
        }
        let (q_lat, q_lon) = quantize_grid(lat, lon);
        let scope_key = format!("point:{q_lat:.1},{q_lon:.1}");
        if self.scope_due(&scope_key, now_utc_s, NMS_AREA_REFRESH_S) {
            let since_utc = self
                .scopes
                .get(&scope_key)
                .and_then(|s| s.cursor_utc.clone());
            let if_none_match = self.scopes.get(&scope_key).and_then(|s| s.etag.clone());
            self.record_trigger(&scope_key, now_utc_s);
            actions.push(SyncAction::FetchNmsPoint {
                scope_key,
                lat: q_lat,
                lon: q_lon,
                radius_nm: 50.0,
                since_utc,
                if_none_match,
            });
        }
    }

    fn scope_due(&self, scope_key: &str, now_utc_s: i64, interval_s: i64) -> bool {
        if !self.can_trigger(scope_key, now_utc_s) {
            return false;
        }
        let Some(state) = self.scopes.get(scope_key) else {
            return true;
        };
        if state
            .backoff_until_utc_s
            .is_some_and(|until| now_utc_s < until)
        {
            return false;
        }
        state
            .last_sync_utc_s
            .is_none_or(|t| now_utc_s.saturating_sub(t) >= interval_s)
    }

    fn can_trigger(&self, key: &str, now_utc_s: i64) -> bool {
        self.last_planned_utc_s
            .get(key)
            .is_none_or(|t| now_utc_s.saturating_sub(*t) >= PLANNER_DEBOUNCE_S)
    }

    fn record_trigger(&mut self, key: &str, now_utc_s: i64) {
        self.last_planned_utc_s.insert(key.to_owned(), now_utc_s);
    }
}

fn quantize_grid(lat: f64, lon: f64) -> (f64, f64) {
    let q_lat = (lat * 2.0).round() * 0.5;
    let q_lon = (lon * 2.0).round() * 0.5;
    (q_lat.clamp(-90.0, 90.0), q_lon.clamp(-180.0, 180.0))
}

fn route_scope_hash(waypoints: &[[f64; 2]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &[lat, lon] in waypoints {
        for byte in lat.to_bits().to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        for byte in lon.to_bits().to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}
