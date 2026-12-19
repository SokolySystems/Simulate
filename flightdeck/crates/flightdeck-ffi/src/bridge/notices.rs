//! Stateful C-ABI notice coordinator, `CacheStore`, and sync-planner entry points on [`FlightDeckSession`].

use super::{FlightDeckByteBuffer, fpl::read_str};
use core::ffi::c_char;
use core::slice;
use flightdeck_core::{BriefingArchiveEntry, FlightDeckSession, SyncContext};
use serde::Serialize;
use std::collections::BTreeMap;

fn encode_json(value: &impl Serialize) -> FlightDeckByteBuffer {
    serde_json::to_vec(value).map_or_else(
        |_| FlightDeckByteBuffer::empty(),
        FlightDeckByteBuffer::from_vec,
    )
}

/// Opens `Caches/flightdeck-cache.redb` at `path_utf8`, restoring cached notices and 3D SVS state.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `path_utf8` must be a
/// NUL-terminated UTF-8 string valid for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_open_cache_store(
    session: *mut FlightDeckSession,
    path_utf8: *const c_char,
    now_utc_s: i64,
) -> bool {
    let (Some(sess), Some(path)) = (unsafe { session.as_mut() }, unsafe { read_str(path_utf8) })
    else {
        return false;
    };
    if path.trim().is_empty() {
        return false;
    }
    sess.open_cache_store(path.trim(), now_utc_s).is_ok()
}

/// Exports the session's `CacheStore` tables as a portable binary snapshot buffer.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_export_cache_bytes(
    session: *mut FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return FlightDeckByteBuffer::empty();
    };
    sess.export_cache_bytes().map_or_else(
        |_| FlightDeckByteBuffer::empty(),
        FlightDeckByteBuffer::from_vec,
    )
}

/// Imports a portable `CacheStore` binary snapshot buffer and updates 3D SVS notices.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `data_ptr` must
/// point to `data_len` readable bytes when `data_len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_import_cache_bytes(
    session: *mut FlightDeckSession,
    data_ptr: *const u8,
    data_len: usize,
    now_utc_s: i64,
) -> bool {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return false;
    };
    if data_ptr.is_null() || data_len == 0 {
        return false;
    }
    let bytes = unsafe { slice::from_raw_parts(data_ptr, data_len) };
    sess.import_cache_bytes(bytes, now_utc_s).is_ok()
}

/// Updates the host map, route, airport, and authentication context JSON on `session`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `context_json` must
/// be a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_update_context_json(
    session: *mut FlightDeckSession,
    context_json: *const c_char,
) -> bool {
    let (Some(sess), Some(raw)) = (unsafe { session.as_mut() }, unsafe {
        read_str(context_json)
    }) else {
        return false;
    };
    let Ok(ctx) = serde_json::from_str::<SyncContext>(raw) else {
        return false;
    };
    sess.update_notice_context(ctx);
    true
}

/// Computes debounced sync actions as JSON (`Vec<SyncAction>`) for thin Swift network fetchers.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_plan_sync_json(
    session: *mut FlightDeckSession,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.plan_notice_sync(now_utc_s))
}

/// Ingests FAA `/tfrapi/getTfrList` index JSON, flushes `CacheStore`, and returns delta JSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `index_json` must be
/// a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_ingest_tfr_index_json(
    session: *mut FlightDeckSession,
    index_json: *const c_char,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let (Some(sess), Some(raw)) = (unsafe { session.as_mut() }, unsafe { read_str(index_json) })
    else {
        return FlightDeckByteBuffer::empty();
    };
    match sess.ingest_graphic_tfr_index(raw, now_utc_s) {
        Ok(delta) => encode_json(&delta),
        Err(_) => FlightDeckByteBuffer::empty(),
    }
}

/// Ingests downloaded Graphic TFR XNOTAM XML details map JSON (`{"6/3491": "<xml..."}`).
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `details_json` must
/// be a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_ingest_tfr_details_json(
    session: *mut FlightDeckSession,
    details_json: *const c_char,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let (Some(sess), Some(raw)) = (unsafe { session.as_mut() }, unsafe {
        read_str(details_json)
    }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(map) = serde_json::from_str::<BTreeMap<String, String>>(raw) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.ingest_graphic_tfr_details(&map, now_utc_s))
}

/// Records a Graphic TFR fetch error without wiping cached TFRs.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `reason_utf8` may
/// be `NULL` or a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_ingest_tfr_error(
    session: *mut FlightDeckSession,
    status_code: u16,
    has_retry_after: bool,
    retry_after_s: i64,
    reason_utf8: *const c_char,
    now_utc_s: i64,
) {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    let reason = unsafe { read_str(reason_utf8) }.unwrap_or("");
    let retry = has_retry_after.then_some(retry_after_s);
    sess.ingest_graphic_tfr_error(status_code, retry, reason, now_utc_s);
}

/// Ingests an `nms-relay` JSON envelope for `(source_id, scope_key)` and returns delta JSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; non-NULL string
/// pointers must be valid NUL-terminated UTF-8 strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_ingest_nms_json(
    session: *mut FlightDeckSession,
    source_id: *const c_char,
    scope_key: *const c_char,
    envelope_json: *const c_char,
    etag_utf8: *const c_char,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let (Some(sess), Some(src), Some(scope), Some(body)) = (
        unsafe { session.as_mut() },
        unsafe { read_str(source_id) },
        unsafe { read_str(scope_key) },
        unsafe { read_str(envelope_json) },
    ) else {
        return FlightDeckByteBuffer::empty();
    };
    let etag = unsafe { read_str(etag_utf8) }
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    match sess.ingest_nms_json(src, scope, body, etag, now_utc_s) {
        Ok(delta) => encode_json(&delta),
        Err(_) => FlightDeckByteBuffer::empty(),
    }
}

/// Records an HTTP `304 Not Modified` confirmation for an NMS scope.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; non-NULL strings must
/// be valid NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_ingest_nms_not_modified(
    session: *mut FlightDeckSession,
    source_id: *const c_char,
    scope_key: *const c_char,
    etag_utf8: *const c_char,
    cursor_utc_utf8: *const c_char,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let (Some(sess), Some(src), Some(scope)) = (
        unsafe { session.as_mut() },
        unsafe { read_str(source_id) },
        unsafe { read_str(scope_key) },
    ) else {
        return FlightDeckByteBuffer::empty();
    };
    let etag = unsafe { read_str(etag_utf8) }
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let cursor = unsafe { read_str(cursor_utc_utf8) }
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    encode_json(&sess.ingest_nms_not_modified(src, scope, etag, cursor, now_utc_s))
}

/// Records an NMS error (`429`/`503`/offline) without discarding cached NOTAMs.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; non-NULL strings must
/// be valid NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_ingest_nms_error(
    session: *mut FlightDeckSession,
    source_id: *const c_char,
    scope_key: *const c_char,
    status_code: u16,
    has_retry_after: bool,
    retry_after_s: i64,
    reason_utf8: *const c_char,
    now_utc_s: i64,
) {
    let (Some(sess), Some(src), Some(scope)) = (
        unsafe { session.as_mut() },
        unsafe { read_str(source_id) },
        unsafe { read_str(scope_key) },
    ) else {
        return;
    };
    let reason = unsafe { read_str(reason_utf8) }.unwrap_or("");
    let retry = has_retry_after.then_some(retry_after_s);
    sess.ingest_nms_error(src, scope, status_code, retry, reason, now_utc_s);
}

/// Clears persisted backoff/error state and planner debounces for `source_id` (e.g. `"faa_nms"`).
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `source_id` must be
/// a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_clear_backoff(
    session: *mut FlightDeckSession,
    source_id: *const c_char,
) {
    let (Some(sess), Some(src)) = (unsafe { session.as_mut() }, unsafe { read_str(source_id) })
    else {
        return;
    };
    sess.clear_notice_backoff(src);
}

/// Archives a serialized [`BriefingArchiveEntry`] JSON payload (retaining max 3 / 24h) and returns delta JSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `entry_json` must be
/// a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_ingest_briefing_json(
    session: *mut FlightDeckSession,
    entry_json: *const c_char,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let (Some(sess), Some(raw)) = (unsafe { session.as_mut() }, unsafe { read_str(entry_json) })
    else {
        return FlightDeckByteBuffer::empty();
    };
    let Ok(entry) = serde_json::from_str::<BriefingArchiveEntry>(raw) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.ingest_briefing_archive(entry, now_utc_s))
}

/// Advances offline time evaluation, prunes expired entries, refreshes 3D SVS, and returns status JSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_advance_time_json(
    session: *mut FlightDeckSession,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.advance_notices_time(now_utc_s))
}

/// Returns current coordinator freshness & health status JSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_status_json(
    session: *const FlightDeckSession,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.notice_status(now_utc_s))
}

/// Returns unified Graphic + non-graphic TFR overlay JSON (`TfrOverlay`).
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_tfr_overlay_json(
    session: *const FlightDeckSession,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.tfr_overlay(now_utc_s))
}

/// Returns unified 2D MapLibre GeoJSON for SUAs, runway closures, airport & non-duplicate briefing NOTAMs.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_hazards_geojson(
    session: *const FlightDeckSession,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.notice_hazards_geojson(now_utc_s).into_bytes())
}

/// Returns unified TFR & notice tap hits JSON (`Vec<InspectedAirspaceHit>`) at `(lat_deg, lon_deg)`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_hits_json(
    session: *const FlightDeckSession,
    now_utc_s: i64,
    lat_deg: f64,
    lon_deg: f64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.notice_hits_at(now_utc_s, lat_deg, lon_deg))
}

/// Returns live deduplicated airport NOTAMs JSON (`FacilityNotamSummary`) for `facility_code_utf8`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer; `facility_code_utf8` must be
/// a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_facility_json(
    session: *const FlightDeckSession,
    facility_code_utf8: *const c_char,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let (Some(sess), Some(code)) = (unsafe { session.as_ref() }, unsafe {
        read_str(facility_code_utf8)
    }) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.facility_notams(code, now_utc_s))
}

/// Returns live NMS status badges JSON (`Vec<BriefingItemBadgeEntry>`) for `briefing_id_utf8`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer; `briefing_id_utf8` must be
/// a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_notices_briefing_badges_json(
    session: *const FlightDeckSession,
    briefing_id_utf8: *const c_char,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let (Some(sess), Some(id)) = (unsafe { session.as_ref() }, unsafe {
        read_str(briefing_id_utf8)
    }) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_json(&sess.briefing_status_badges(id, now_utc_s))
}
