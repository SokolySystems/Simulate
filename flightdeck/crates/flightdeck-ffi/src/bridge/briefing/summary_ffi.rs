//! C-ABI entry points for runway closure map parsing, panel summary/grouping, and airport code normalization.

use super::{SessionGeoLookup, json_buffer, read_utf8_arg};
use crate::bridge::FlightDeckByteBuffer;
use flightdeck_briefing::{
    BriefingAttentionItem, BriefingGeometry, BriefingItemFilter, BriefingKind,
    BriefingMapRunwayClosure, BriefingRunwaySegment, airport_key, build_panel_summary,
    compute_runway_closure_lines, same_airport, same_runway_end,
};
use flightdeck_core::FlightDeckSession;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClosureLinesRequest {
    items: Vec<BriefingAttentionItem>,
    departure_unix_secs: f64,
    #[serde(default)]
    show_all: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClosureLineOnRequest {
    closure: BriefingMapRunwayClosure,
    segment: BriefingRunwaySegment,
    departure_unix_secs: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PanelSummaryRequest {
    kind: BriefingKind,
    fetched_at_unix: f64,
    now_unix: f64,
    #[serde(default)]
    current_route: Option<[String; 2]>,
    items: Vec<BriefingAttentionItem>,
    #[serde(default)]
    item_filters: HashSet<BriefingItemFilter>,
}

/// True when `lhs` and `rhs` refer to the same airport (`KEWR` == `EWR`, empty inputs return `false`).
///
/// # Safety
///
/// `lhs_utf8` and `rhs_utf8` must reference `lhs_len` and `rhs_len` readable UTF-8 bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_same_airport(
    lhs_utf8: *const u8,
    lhs_len: usize,
    rhs_utf8: *const u8,
    rhs_len: usize,
) -> bool {
    let Some(lhs) = (unsafe { read_utf8_arg(lhs_utf8, lhs_len) }) else {
        return false;
    };
    let Some(rhs) = (unsafe { read_utf8_arg(rhs_utf8, rhs_len) }) else {
        return false;
    };
    same_airport(lhs, rhs)
}

/// Normalizes `KEWR` / `EWR` -> `EWR` as UTF-8 bytes in a [`FlightDeckByteBuffer`].
///
/// # Safety
///
/// `code_utf8` must reference `code_len` readable UTF-8 bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_airport_key(
    code_utf8: *const u8,
    code_len: usize,
) -> FlightDeckByteBuffer {
    let Some(code) = (unsafe { read_utf8_arg(code_utf8, code_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(airport_key(code).into_bytes())
}

/// True when `lhs` and `rhs` identify the same runway end (`"06"` == `"6"`, `"6L"` != `"6R"`).
///
/// # Safety
///
/// `lhs_utf8` and `rhs_utf8` must reference `lhs_len` and `rhs_len` readable UTF-8 bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_same_runway_end(
    lhs_utf8: *const u8,
    lhs_len: usize,
    rhs_utf8: *const u8,
    rhs_len: usize,
) -> bool {
    let Some(lhs) = (unsafe { read_utf8_arg(lhs_utf8, lhs_len) }) else {
        return false;
    };
    let Some(rhs) = (unsafe { read_utf8_arg(rhs_utf8, rhs_len) }) else {
        return false;
    };
    same_runway_end(lhs, rhs)
}

/// Parses `[BriefingAttentionItem]` JSON into `[BriefingMapRunwayClosure]` JSON.
///
/// # Safety
///
/// `items_utf8` must reference `items_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_parse_runway_closures_json(
    items_utf8: *const u8,
    items_len: usize,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_utf8_arg(items_utf8, items_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(items) = serde_json::from_str::<Vec<BriefingAttentionItem>>(raw) else {
        return FlightDeckByteBuffer::empty();
    };
    let parsed: Vec<BriefingMapRunwayClosure> = items
        .iter()
        .filter_map(BriefingMapRunwayClosure::parse)
        .collect();
    json_buffer(&parsed)
}

/// Projects one [`BriefingMapRunwayClosure`] onto a [`BriefingRunwaySegment`] at `departureUnixSecs`.
///
/// # Safety
///
/// `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_runway_closure_line_on_json(
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<ClosureLineOnRequest>(raw) else {
        return FlightDeckByteBuffer::empty();
    };
    let line = req.closure.line_on(&req.segment, req.departure_unix_secs);
    json_buffer(&line)
}

/// Computes placed [`flightdeck_briefing::BriefingRunwayClosureLine`]s across a briefing via `session`.
///
/// # Safety
///
/// `session` may be `NULL`; `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_runway_closure_lines_json(
    session: *const FlightDeckSession,
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<ClosureLinesRequest>(raw) else {
        return FlightDeckByteBuffer::empty();
    };
    let lookup = SessionGeoLookup {
        session: unsafe { session.as_ref() },
    };
    let lines =
        compute_runway_closure_lines(&req.items, req.departure_unix_secs, req.show_all, &lookup);
    json_buffer(&lines)
}

/// Builds deterministic [`flightdeck_briefing::BriefingPanelSummary`] JSON from bundle items,
/// timestamps, route ends, and active filter chips.
///
/// # Safety
///
/// `request_utf8` must reference `request_len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_build_panel_summary_json(
    request_utf8: *const u8,
    request_len: usize,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_utf8_arg(request_utf8, request_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(req) = serde_json::from_str::<PanelSummaryRequest>(raw) else {
        return FlightDeckByteBuffer::empty();
    };
    let route = req
        .current_route
        .as_ref()
        .map(|[d, a]| (d.as_str(), a.as_str()));
    let summary = build_panel_summary(
        &req.kind,
        req.fetched_at_unix,
        req.now_unix,
        route,
        &req.items,
        &req.item_filters,
    );
    json_buffer(&summary)
}

/// Classifies a [`BriefingAttentionItem`] into its canonical [`BriefingItemFilter`] JSON string.
///
/// # Safety
///
/// `item_utf8` must reference `item_len` readable UTF-8 bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_item_filter_json(
    item_utf8: *const u8,
    item_len: usize,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_utf8_arg(item_utf8, item_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(item) = serde_json::from_str::<BriefingAttentionItem>(raw) else {
        return FlightDeckByteBuffer::empty();
    };
    json_buffer(&item.item_filter())
}

/// Expands a [`BriefingGeometry`] circle or polygon into closed `[[lon, lat], ...]` coordinates JSON.
///
/// Returns an empty buffer for point geometries or invalid polygons.
///
/// # Safety
///
/// `geom_utf8` must reference `geom_len` readable UTF-8 bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_briefing_geometry_polygon_ring_json(
    geom_utf8: *const u8,
    geom_len: usize,
    circle_segments: usize,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_utf8_arg(geom_utf8, geom_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(geom) = serde_json::from_str::<BriefingGeometry>(raw) else {
        return FlightDeckByteBuffer::empty();
    };
    match geom.closed_polygon_ring_lon_lat(circle_segments) {
        Some(ring) => json_buffer(&ring),
        None => FlightDeckByteBuffer::empty(),
    }
}
