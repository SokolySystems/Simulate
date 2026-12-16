//! C-ABI entry points for deterministic Leidos NGB parsing, spatial anchoring, guided tour
//! validation, tool execution, and GeoJSON map overlays via `flightdeck-briefing`.

pub mod summary_ffi;

pub use summary_ffi::{
    flightdeck_briefing_airport_key, flightdeck_briefing_build_panel_summary_json,
    flightdeck_briefing_geometry_polygon_ring_json, flightdeck_briefing_item_filter_json,
    flightdeck_briefing_parse_runway_closures_json,
    flightdeck_briefing_runway_closure_line_on_json, flightdeck_briefing_runway_closure_lines_json,
    flightdeck_briefing_same_airport, flightdeck_briefing_same_runway_end,
};

use super::FlightDeckByteBuffer;
use core::slice;
use flightdeck_briefing::{
    BriefingAirportInfo, BriefingAttentionItem, BriefingFilterGroup, BriefingGeoLookup,
    BriefingItemFilter, BriefingPlanPromptBundle, BriefingProjectedItem, BriefingRouteWaypoint,
    BriefingRunwayClosureLine, BriefingRunwaySegment, BriefingShortKeyMapping,
    BriefingToolExecutor, BriefingToolRequest, BriefingTourProvenance, NgbParseContext,
    RawTourStopDraft, airport_badges, build_geojson_with_sub, build_prompt_bundle_with_runways,
    parse_attention_items, project_items, summarize_deterministic_for_flight,
    validate_and_ground_tour,
};
use flightdeck_core::FlightDeckSession;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub(super) unsafe fn read_utf8_arg<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
    if ptr.is_null() || len == 0 {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` points to `len` readable UTF-8 bytes for this call.
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    core::str::from_utf8(bytes).ok()
}

pub(super) fn json_buffer<T: Serialize>(value: &T) -> FlightDeckByteBuffer {
    match serde_json::to_vec(value) {
        Ok(bytes) => FlightDeckByteBuffer::from_vec(bytes),
        Err(_) => FlightDeckByteBuffer::empty(),
    }
}

/// Navdata lookup adapter over an optional live [`FlightDeckSession`].
pub(super) struct SessionGeoLookup<'a> {
    pub(super) session: Option<&'a FlightDeckSession>,
}

impl BriefingGeoLookup for SessionGeoLookup<'_> {
    fn lookup_airport(&self, code: &str) -> Option<BriefingAirportInfo> {
        let sess = self.session?;
        let raw_json = sess.lookup_airport(code);
        let v: Value = serde_json::from_str(&raw_json).ok()?;
        let obj = v.as_object()?;
        let ap_code = obj.get("code").and_then(Value::as_str)?.to_owned();
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let latitude_deg = obj.get("latitude").and_then(Value::as_f64)?;
        let longitude_deg = obj.get("longitude").and_then(Value::as_f64)?;
        let elevation_m = obj
            .get("elevation_m")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let towered = obj.get("towered").and_then(Value::as_bool).unwrap_or(false);
        let runways = obj
            .get("runways")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let runway_segments = obj
            .get("runway_segments")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|seg| {
                        Some(BriefingRunwaySegment {
                            end_a: seg.get("end_a").and_then(Value::as_str)?.to_owned(),
                            lon_a: seg
                                .get("a_lon")
                                .or_else(|| seg.get("lon_a"))
                                .and_then(Value::as_f64)?,
                            lat_a: seg
                                .get("a_lat")
                                .or_else(|| seg.get("lat_a"))
                                .and_then(Value::as_f64)?,
                            end_b: seg.get("end_b").and_then(Value::as_str)?.to_owned(),
                            lon_b: seg
                                .get("b_lon")
                                .or_else(|| seg.get("lon_b"))
                                .and_then(Value::as_f64)?,
                            lat_b: seg
                                .get("b_lat")
                                .or_else(|| seg.get("lat_b"))
                                .and_then(Value::as_f64)?,
                            length_m: seg.get("length_m").and_then(Value::as_f64).unwrap_or(0.0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Some(BriefingAirportInfo {
            code: ap_code,
            name,
            latitude_deg,
            longitude_deg,
            elevation_m,
            towered,
            runways,
            runway_segments,
        })
    }

    fn lookup_point(&self, code: &str) -> Option<(f64, f64)> {
        let sess = self.session?;
        let clean = code.trim().to_ascii_uppercase();
        if clean.is_empty() {
            return None;
        }
        let raw = sess.search_nav_points_json(&clean, None, 8, 0.0);
        let arr: Vec<Value> = serde_json::from_str(&raw).ok()?;
        let found = arr
            .iter()
            .find(|item| {
                item.get("ident")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id.eq_ignore_ascii_case(&clean))
            })
            .or_else(|| arr.first())?;
        let lat = found
            .get("lat")
            .or_else(|| found.get("latitude"))
            .and_then(Value::as_f64)?;
        let lon = found
            .get("lon")
            .or_else(|| found.get("longitude"))
            .and_then(Value::as_f64)?;
        Some((lat, lon))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanTourRequest {
    briefing_id: String,
    title: String,
    items: Vec<BriefingAttentionItem>,
    #[serde(default)]
    route: Vec<BriefingRouteWaypoint>,
    #[serde(default)]
    key_airports: Vec<String>,
    cruise_altitude_ft: Option<i32>,
    #[serde(default)]
    required_runway_ft: Option<i32>,
    #[serde(default = "default_max_candidates")]
    max_candidates: usize,
}

fn default_max_candidates() -> usize {
    24
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanTourResponse {
    projected: Vec<BriefingProjectedItem>,
    prompt_bundle: BriefingPlanPromptBundle,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ValidateTourRequest {
    briefing_id: String,
    title: String,
    provenance: BriefingTourProvenance,
    overall_briefing: String,
    raw_stops: Vec<RawTourStopDraft>,
    key_mappings: Vec<BriefingShortKeyMapping>,
    projected: Vec<BriefingProjectedItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExecuteToolRequest {
    projected: Vec<BriefingProjectedItem>,
    #[serde(default)]
    key_mappings: Vec<BriefingShortKeyMapping>,
    tool_request: BriefingToolRequest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FallbackQaRequest {
    projected: Vec<BriefingProjectedItem>,
    #[serde(default)]
    key_mappings: Vec<BriefingShortKeyMapping>,
    question: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BuildGeoJsonRequest {
    items: Vec<BriefingAttentionItem>,
    visible_groups: HashSet<BriefingFilterGroup>,
    item_filters: HashSet<BriefingItemFilter>,
    #[serde(default)]
    selected_item_ids: HashSet<String>,
    #[serde(default)]
    sub_selected_item_id: Option<String>,
    #[serde(default)]
    runway_closures: Vec<BriefingRunwayClosureLine>,
    #[serde(default)]
    anchored_coords: Option<HashMap<String, (f64, f64)>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AirportBadgesRequest {
    items: Vec<BriefingAttentionItem>,
    visible_groups: HashSet<BriefingFilterGroup>,
    item_filters: HashSet<BriefingItemFilter>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SummarizeDigestRequest {
    items: Vec<BriefingAttentionItem>,
    title: String,
    tail_number: String,
}

/// Parses a Leidos `ngbweatherBriefing` JSON payload into prioritized [`BriefingAttentionItem`] JSON.
///
/// # Safety
///
/// `session` may be `NULL`; pointer arguments must be valid UTF-8 slices for the declared lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_parse_ngb_json(
    _session: *const FlightDeckSession,
    ngb_utf8: *const u8,
    ngb_len: usize,
    ctx_utf8: *const u8,
    ctx_len: usize,
) -> FlightDeckByteBuffer {
    let Some(ngb_str) = (unsafe { read_utf8_arg(ngb_utf8, ngb_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(ngb_val) = serde_json::from_str::<Value>(ngb_str) else {
        return FlightDeckByteBuffer::empty();
    };
    let ctx: NgbParseContext = unsafe { read_utf8_arg(ctx_utf8, ctx_len) }
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let items = parse_attention_items(&ngb_val, &ctx);
    json_buffer(&items)
}

/// Anchors and projects parsed briefing items onto the route and returns `{projected, promptBundle}` JSON.
///
/// # Safety
///
/// `session` may be `NULL` (uses empty navdata lookup); `request_utf8` must reference `request_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_plan_tour_bundle_json(
    session: *const FlightDeckSession,
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(req_str) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<PlanTourRequest>(req_str) else {
        return FlightDeckByteBuffer::empty();
    };
    let lookup = SessionGeoLookup {
        session: unsafe { session.as_ref() },
    };
    let projected = project_items(
        &req.items,
        &req.route,
        &req.key_airports,
        req.cruise_altitude_ft,
        &lookup,
    );
    let prompt_bundle = build_prompt_bundle_with_runways(
        &req.briefing_id,
        &req.title,
        &projected,
        &req.key_airports,
        req.required_runway_ft,
        &lookup,
        req.max_candidates,
    );
    json_buffer(&PlanTourResponse {
        projected,
        prompt_bundle,
    })
}

/// Validates raw LLM tour stops against authoritative projected items and restores omitted warnings/cautions.
///
/// # Safety
///
/// `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_validate_tour_json(
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(req_str) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<ValidateTourRequest>(req_str) else {
        return FlightDeckByteBuffer::empty();
    };
    let tour = validate_and_ground_tour(
        &req.briefing_id,
        &req.title,
        req.provenance,
        &req.overall_briefing,
        &req.raw_stops,
        &req.key_mappings,
        &req.projected,
    );
    json_buffer(&tour)
}

/// Executes a model tool call (`query_briefing_items`, `focus_briefing_item`, `inspect_airport_runways`).
///
/// # Safety
///
/// `session` may be `NULL`; `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_execute_tool_json(
    session: *const FlightDeckSession,
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(req_str) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<ExecuteToolRequest>(req_str) else {
        return FlightDeckByteBuffer::empty();
    };
    let lookup = SessionGeoLookup {
        session: unsafe { session.as_ref() },
    };
    let exec = BriefingToolExecutor::new(&req.projected, &req.key_mappings, &lookup);
    json_buffer(&exec.execute(&req.tool_request))
}

/// Answers a pilot question deterministically when no AI backend is active or available.
///
/// # Safety
///
/// `session` may be `NULL`; `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_fallback_qa_json(
    session: *const FlightDeckSession,
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(req_str) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<FallbackQaRequest>(req_str) else {
        return FlightDeckByteBuffer::empty();
    };
    let lookup = SessionGeoLookup {
        session: unsafe { session.as_ref() },
    };
    let exec = BriefingToolExecutor::new(&req.projected, &req.key_mappings, &lookup);
    json_buffer(&exec.deterministic_qa(&req.question))
}

/// Builds an RFC 7946 `FeatureCollection` GeoJSON string for briefing hazards and selection highlights.
///
/// # Safety
///
/// `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_build_geojson_json(
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(req_str) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<BuildGeoJsonRequest>(req_str) else {
        return FlightDeckByteBuffer::empty();
    };
    let geojson = build_geojson_with_sub(
        &req.items,
        &req.visible_groups,
        &req.item_filters,
        &req.selected_item_ids,
        req.sub_selected_item_id.as_deref(),
        &req.runway_closures,
        req.anchored_coords.as_ref(),
    );
    FlightDeckByteBuffer::from_vec(geojson.into_bytes())
}

/// Computes airport map badges shared by 2D MapLibre and SVS 3D overlays.
///
/// # Safety
///
/// `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_airport_badges_json(
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(req_str) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<AirportBadgesRequest>(req_str) else {
        return FlightDeckByteBuffer::empty();
    };
    let badges = airport_badges(&req.items, &req.visible_groups, &req.item_filters);
    json_buffer(&badges)
}

/// Computes deterministic [`BriefingDigest`] JSON shared across iOS/macOS and Web EFBs.
///
/// # Safety
///
/// `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_summarize_deterministic_json(
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(req_str) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<SummarizeDigestRequest>(req_str) else {
        return FlightDeckByteBuffer::empty();
    };
    let digest = summarize_deterministic_for_flight(&req.items, &req.title, &req.tail_number);
    json_buffer(&digest)
}
