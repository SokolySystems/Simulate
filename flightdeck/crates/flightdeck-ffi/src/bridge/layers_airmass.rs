//! Canonical LayerConfiguration, Airmass weather ingestion/snapshot, FlightStore, and map viewport C-ABI entry points.

use super::FlightDeckByteBuffer;
use super::navdata::FlightDeckMapSymbologyScale;
use core::slice;
use flightdeck_core::navdata::style_layers::build_aero_nav_symbol_style_layers_for_preset;
use flightdeck_core::navdata::{MapStylePresetId, ResolvedMapStyleConfig};
use flightdeck_core::{FlightDeckSession, MapSymbologyScale};

unsafe fn read_utf8_arg<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
    if ptr.is_null() || len == 0 {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` points to `len` readable bytes for this call.
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    core::str::from_utf8(bytes).ok()
}

/// Serializes the session's active `LayerConfiguration` as UTF-8 JSON inside a `FlightDeckByteBuffer`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_get_layers_json(
    session: *const FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.layer_config_json().into_bytes())
}

/// Updates the session's `LayerConfiguration` from UTF-8 JSON, returning `0` on success or `-1` on error.
///
/// # Safety
///
/// `session` must be `NULL` or valid; `json_utf8` must reference `json_len` readable bytes when `json_len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_set_layers_json(
    session: *mut FlightDeckSession,
    json_utf8: *const u8,
    json_len: usize,
) -> i32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return -1;
    };
    let Some(json_str) = (unsafe { read_utf8_arg(json_utf8, json_len) }) else {
        return -1;
    };
    if sess.set_layer_config_json(json_str).is_ok() {
        0
    } else {
        -1
    }
}

/// Updates the active map viewport center/zoom anchor inside `FlightDeckSession`, returning `0` on success.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_set_map_viewport(
    session: *mut FlightDeckSession,
    lat_deg: f64,
    lon_deg: f64,
    span_nm: f64,
    zoom: f32,
) -> i32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return -1;
    };
    sess.set_map_viewport(lat_deg, lon_deg, span_nm, zoom);
    0
}

/// Ingests an AWC JSON payload (`"metar"`, `"taf"`, `"sigmet"`, `"airmet"`) into Airmass, returning accepted count or `-1`.
///
/// # Safety
///
/// `session` must be valid; byte pointers must reference their declared byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_airmass_ingest_awc_json(
    session: *mut FlightDeckSession,
    kind_utf8: *const u8,
    kind_len: usize,
    data_ptr: *const u8,
    data_len: usize,
    now_utc_s: i64,
    now_ms: u64,
) -> i32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return -1;
    };
    let Some(kind) = (unsafe { read_utf8_arg(kind_utf8, kind_len) }) else {
        return -1;
    };
    if data_ptr.is_null() || data_len == 0 {
        return 0;
    }
    // SAFETY: Caller guarantees `data_ptr` references `data_len` readable bytes.
    let data = unsafe { slice::from_raw_parts(data_ptr, data_len) };
    match sess.ingest_awc_json(kind, data, now_utc_s, now_ms) {
        Ok(n) => i32::try_from(n).unwrap_or(i32::MAX),
        Err(_) => -1,
    }
}

/// Returns all active Airmass weather products encoded as an RFC 7946 GeoJSON `FeatureCollection`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_airmass_geojson(
    session: *const FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.airmass_geojson().into_bytes())
}

/// Returns active `AirmassSummary` provenance & counts as compact UTF-8 JSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_airmass_summary_json(
    session: *const FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.airmass_summary_json().into_bytes())
}

/// Returns the session's `FlightStore` serialized as UTF-8 JSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_flights_json(
    session: *const FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.flight_store_json().into_bytes())
}

/// Inserts or updates a `FlightRecord` from UTF-8 JSON, returning the updated `FlightStore` JSON.
///
/// # Safety
///
/// `session` must be valid; `json_utf8` must reference `json_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_flight_upsert_json(
    session: *mut FlightDeckSession,
    json_utf8: *const u8,
    json_len: usize,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Some(json_str) = (unsafe { read_utf8_arg(json_utf8, json_len) }) else {
        return FlightDeckByteBuffer::empty();
    };
    match sess.upsert_flight_json(json_str) {
        Ok(out) => FlightDeckByteBuffer::from_vec(out.into_bytes()),
        Err(_) => FlightDeckByteBuffer::empty(),
    }
}

/// Restores a previously persisted `FlightStore` JSON snapshot, returning `0` on success.
///
/// # Safety
///
/// `session` must be valid; `json_utf8` must reference `json_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_flights_restore_json(
    session: *mut FlightDeckSession,
    json_utf8: *const u8,
    json_len: usize,
) -> i32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return -1;
    };
    let Some(json_str) = (unsafe { read_utf8_arg(json_utf8, json_len) }) else {
        return -1;
    };
    if sess.restore_flight_store_json(json_str).is_ok() {
        0
    } else {
        -1
    }
}

/// Binds a `briefing_id` 1:1 onto `flight_id` inside `FlightStore`, returning `0` on success.
///
/// # Safety
///
/// `session` must be valid; UTF-8 pointers must reference their declared byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_flight_bind_briefing(
    session: *mut FlightDeckSession,
    flight_id_utf8: *const u8,
    flight_id_len: usize,
    briefing_id_utf8: *const u8,
    briefing_id_len: usize,
) -> i32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return -1;
    };
    let Some(flight_id) = (unsafe { read_utf8_arg(flight_id_utf8, flight_id_len) }) else {
        return -1;
    };
    let briefing_id = unsafe { read_utf8_arg(briefing_id_utf8, briefing_id_len) }.unwrap_or("");
    if sess.bind_flight_briefing(flight_id, briefing_id) {
        0
    } else {
        -1
    }
}

/// Evaluates along-track vertical weather hazards (`ProfileSlice`) for the active route.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_profile_slice_json(
    session: *const FlightDeckSession,
    cruise_alt_ft: i32,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.profile_slice_json(cruise_alt_ft, now_utc_s).into_bytes())
}

/// Resolves canonical `ResolvedMapStyleConfig` JSON for `preset_code` (`0=vfr,1=ifr_low,2=ifr_high,3=briefing`)
/// merged with optional JSON `overrides_utf8`.
///
/// # Safety
///
/// When `overrides_len > 0`, `overrides_utf8` must reference `overrides_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_resolve_style_config_json(
    preset_code: u8,
    overrides_utf8: *const u8,
    overrides_len: usize,
) -> FlightDeckByteBuffer {
    let overrides = unsafe { read_utf8_arg(overrides_utf8, overrides_len) }.unwrap_or("");
    let preset = MapStylePresetId::from_code(preset_code);
    let resolved = ResolvedMapStyleConfig::resolve_from_overrides_json(preset, overrides);
    FlightDeckByteBuffer::from_vec(resolved.to_json().into_bytes())
}

/// Builds aeronautical symbol style layers JSON for a centralized preset and optional overrides.
///
/// # Safety
///
/// Byte pointers must reference their declared readable byte lengths when non-zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_aero_symbol_layers_for_preset_json(
    source_name_utf8: *const u8,
    source_name_len: usize,
    source_layer_utf8: *const u8,
    source_layer_len: usize,
    on_paper: u8,
    scale: FlightDeckMapSymbologyScale,
    preset_code: u8,
    overrides_utf8: *const u8,
    overrides_len: usize,
) -> FlightDeckByteBuffer {
    let source_name = unsafe { read_utf8_arg(source_name_utf8, source_name_len) }.unwrap_or("");
    let source_layer = unsafe { read_utf8_arg(source_layer_utf8, source_layer_len) }
        .filter(|s| !s.is_empty());
    let overrides = unsafe { read_utf8_arg(overrides_utf8, overrides_len) }.unwrap_or("");
    let resolved = ResolvedMapStyleConfig::resolve_from_overrides_json(
        MapStylePresetId::from_code(preset_code),
        overrides,
    );
    let layers = build_aero_nav_symbol_style_layers_for_preset(
        source_name,
        source_layer,
        on_paper != 0,
        MapSymbologyScale::from(scale),
        &resolved,
    );
    let json = serde_json::to_string(&layers).unwrap_or_else(|_| "[]".to_owned());
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

/// Derives FAA AIM 7-1-7 flight category from raw METAR/SPECI text, failing closed to `"UNKNOWN"`.
///
/// # Safety
///
/// `metar_utf8` must reference `metar_len` readable bytes when `metar_len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_metar_flight_category(
    metar_utf8: *const u8,
    metar_len: usize,
) -> FlightDeckByteBuffer {
    let text = unsafe { read_utf8_arg(metar_utf8, metar_len) }.unwrap_or("");
    let label = FlightDeckSession::metar_flight_category_label(text);
    FlightDeckByteBuffer::from_vec(label.as_bytes().to_vec())
}

/// Decodes raw METAR, SPECI, TAF, or NOTAM text via the shared `flightdeck-briefing` decoder.
///
/// # Safety
///
/// Each pointer must be `NULL` (when its length is `0`) or reference `len` readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_decode_aviation_text_json(
    kind_utf8: *const u8,
    kind_len: usize,
    text_utf8: *const u8,
    text_len: usize,
    flight_category_utf8: *const u8,
    flight_category_len: usize,
) -> FlightDeckByteBuffer {
    let kind = unsafe { read_utf8_arg(kind_utf8, kind_len) }.unwrap_or("metar");
    let text = unsafe { read_utf8_arg(text_utf8, text_len) }.unwrap_or("");
    let fcat = unsafe { read_utf8_arg(flight_category_utf8, flight_category_len) }
        .filter(|s| !s.trim().is_empty());
    let report = flightdeck_briefing::decode_aviation_text(kind, text, fcat);
    let json = serde_json::to_string(&report)
        .unwrap_or_else(|_| r#"{"decodedText":"","fields":[]}"#.to_owned());
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

/// Ingests preflight Leidos NGB weather JSON (`{"metars":[...],"advisories":[...]}`) into Airmass.
///
/// # Safety
///
/// `session` must be valid; `json_utf8` must reference `json_len` readable bytes when `json_len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_airmass_ingest_leidos_json(
    session: *mut FlightDeckSession,
    json_utf8: *const u8,
    json_len: usize,
    now_utc_s: i64,
    now_ms: u64,
) -> i32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return -1;
    };
    let Some(json_str) = (unsafe { read_utf8_arg(json_utf8, json_len) }) else {
        return 0;
    };
    let count = sess.ingest_leidos_weather_json(json_str, now_utc_s, now_ms);
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// Returns active Airmass station weather (`METAR` / `SPECI` / `PIREP`) as fail-closed MapLibre GeoJSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_airmass_stations_geojson(
    session: *const FlightDeckSession,
    now_utc_s: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.airmass_stations_geojson(now_utc_s).into_bytes())
}

/// Returns active Airmass advisories (`AIRMET`/`SIGMET`/`G-AIRMET`/`CWA`) as altitude-aware GeoJSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_airmass_advisories_geojson(
    session: *const FlightDeckSession,
    now_utc_s: i64,
    zoom: f64,
    has_pinned_plate: bool,
    all_altitudes: bool,
    airborne_stage: bool,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let json = sess.airmass_advisories_geojson(
        now_utc_s,
        zoom,
        has_pinned_plate,
        all_altitudes,
        airborne_stage,
    );
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

/// Ingests raw GDL-90 bytes (`:4000`) with explicit civil UTC seconds for `0x07` FIS-B timestamps.
///
/// # Safety
///
/// `session` must be valid; `bytes` must reference `len` readable bytes when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_ingest_gdl90_at(
    session: *mut FlightDeckSession,
    bytes: *const u8,
    len: usize,
    now_utc_s: i64,
    now_ms: u64,
) {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    if bytes.is_null() || len == 0 {
        return;
    }
    // SAFETY: Caller guarantees `bytes` points to `len` readable bytes for this call.
    let slice = unsafe { slice::from_raw_parts(bytes, len) };
    sess.ingest_gdl90_bytes_at(slice, now_utc_s, now_ms);
}
