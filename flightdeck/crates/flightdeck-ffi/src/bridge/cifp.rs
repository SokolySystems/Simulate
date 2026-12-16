//! C-ABI entry points for [`flightdeck_map::cifp`] (`FBCIFP01` database, airways,
//! terminal procedure assembly, route dot-chain tokenization, and SID/STAR/IAP splicing).

use core::ffi::c_char;
use core::slice;
use std::path::Path;

use flightdeck_map::cifp::{
    AssembleProcedureRequest, CifpDatabase, SpliceProcedureRequest, splice_procedure_waypoints,
    tokenize_route_tokens,
};

use super::FlightDeckByteBuffer;
use super::fpl::{json_err, json_ok, read_str};

/// Opaque heap-owned [`CifpDatabase`] handle transferred across the C ABI.
pub struct FlightDeckCifpDb {
    db: CifpDatabase,
}

/// Opens and validates a `FBCIFP01` binary file from disk, returning `null` if missing or corrupt.
///
/// # Safety
///
/// `path_utf8` must be null or a valid NUL-terminated UTF-8 filesystem path.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_open_file(
    path_utf8: *const c_char,
) -> *mut FlightDeckCifpDb {
    let Some(path_str) = (unsafe { read_str(path_utf8) }) else {
        return core::ptr::null_mut();
    };
    let Some(db) = CifpDatabase::from_file(Path::new(path_str)) else {
        return core::ptr::null_mut();
    };
    Box::into_raw(Box::new(FlightDeckCifpDb { db }))
}

/// Validates and opens a `FBCIFP01` binary buffer from memory, returning `null` if invalid.
///
/// # Safety
///
/// `data_ptr` must be valid for reads of `data_len` bytes when `data_len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_open_bytes(
    data_ptr: *const u8,
    data_len: usize,
) -> *mut FlightDeckCifpDb {
    if data_ptr.is_null() || data_len == 0 {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller guarantees `data_ptr` covers `data_len` initialized bytes for this call.
    let bytes = unsafe { slice::from_raw_parts(data_ptr, data_len) }.to_vec();
    let Some(db) = CifpDatabase::from_bytes(bytes) else {
        return core::ptr::null_mut();
    };
    Box::into_raw(Box::new(FlightDeckCifpDb { db }))
}

/// Frees a [`FlightDeckCifpDb`] previously returned by `flightdeck_cifp_open_*`.
///
/// # Safety
///
/// `handle` must be `NULL` or a valid pointer returned by `flightdeck_cifp_open_*` not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_free(handle: *mut FlightDeckCifpDb) {
    if !handle.is_null() {
        // SAFETY: Reconstructs the `Box<FlightDeckCifpDb>` created via `Box::into_raw`.
        unsafe { drop(Box::from_raw(handle)) };
    }
}

/// Returns archive header metadata JSON for `handle`.
///
/// # Safety
///
/// `handle` must be `NULL` or a valid pointer returned by `flightdeck_cifp_open_*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_metadata_json(
    handle: *const FlightDeckCifpDb,
) -> FlightDeckByteBuffer {
    let Some(inner) = (unsafe { handle.as_ref() }) else {
        return json_err("NullHandle", "CIFP handle is null");
    };
    json_ok(&inner.db.metadata())
}

/// Looks up one airway entry by identifier (`"V3"`, `"J60"`), returning `null` JSON if absent.
///
/// # Safety
///
/// `handle` must be valid or `NULL`; `route_ident` must be null or NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_lookup_airway_json(
    handle: *const FlightDeckCifpDb,
    route_ident: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(inner) = (unsafe { handle.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Some(ident) = (unsafe { read_str(route_ident) }) else {
        return FlightDeckByteBuffer::empty();
    };
    json_ok(&inner.db.lookup_airway(ident))
}

/// Expands an airway segment from `entry_ident` to `exit_ident` into `FlightPlanWaypoint` JSON.
///
/// # Safety
///
/// `handle` must be valid or `NULL`; string pointers must be null or NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_expand_airway_json(
    handle: *const FlightDeckCifpDb,
    route_ident: *const c_char,
    entry_ident: *const c_char,
    exit_ident: *const c_char,
    include_entry: bool,
) -> FlightDeckByteBuffer {
    let Some(inner) = (unsafe { handle.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let (Some(route), Some(from), Some(to)) = (
        unsafe { read_str(route_ident) },
        unsafe { read_str(entry_ident) },
        unsafe { read_str(exit_ident) },
    ) else {
        return FlightDeckByteBuffer::empty();
    };
    json_ok(&inner.db.expand_airway(route, from, to, include_entry))
}

/// Exports CIFP enroute airways overlapping the viewport bounding box as RFC 7946 GeoJSON.
///
/// # Safety
///
/// `handle` must be `NULL` or a valid pointer returned by `flightdeck_cifp_open_*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_airways_geojson(
    handle: *const FlightDeckCifpDb,
    min_lat: f64,
    min_lon: f64,
    max_lat: f64,
    max_lon: f64,
    include_low: bool,
    include_high: bool,
) -> FlightDeckByteBuffer {
    let Some(inner) = (unsafe { handle.as_ref() }) else {
        return FlightDeckByteBuffer::from_vec(
            b"{\"type\":\"FeatureCollection\",\"features\":[]}".to_vec(),
        );
    };
    let raw = inner.db.airways_geojson(
        min_lat,
        min_lon,
        max_lat,
        max_lon,
        include_low,
        include_high,
    );
    FlightDeckByteBuffer::from_vec(raw.into_bytes())
}

/// Queries all terminal procedures for `airport_code`, optionally filtered by `kind_code`.
///
/// # Safety
///
/// `handle` must be valid or `NULL`; `airport_code` must be null or NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_procedures_json(
    handle: *const FlightDeckCifpDb,
    airport_code: *const c_char,
    has_kind_filter: bool,
    kind_code: u8,
) -> FlightDeckByteBuffer {
    let Some(inner) = (unsafe { handle.as_ref() }) else {
        return json_ok(&Vec::<flightdeck_map::cifp::CifpProcedureSummary>::new());
    };
    let Some(code) = (unsafe { read_str(airport_code) }) else {
        return json_ok(&Vec::<flightdeck_map::cifp::CifpProcedureSummary>::new());
    };
    let filter = has_kind_filter.then_some(kind_code);
    json_ok(&inner.db.procedures_for_airport(code, filter))
}

/// Decodes all legs belonging to a single transition span (`first_leg_index..first_leg_index+leg_count`).
///
/// # Safety
///
/// `handle` must be `NULL` or a valid pointer returned by `flightdeck_cifp_open_*`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_transition_legs_json(
    handle: *const FlightDeckCifpDb,
    first_leg_index: usize,
    leg_count: usize,
) -> FlightDeckByteBuffer {
    let Some(inner) = (unsafe { handle.as_ref() }) else {
        return json_ok(&Vec::<flightdeck_map::cifp::CifpLegSummary>::new());
    };
    json_ok(&inner.db.legs_for_transition(first_leg_index, leg_count))
}

/// Assembles ordered waypoints, preview legs, VTF geometry, and partial slices for a procedure.
///
/// # Safety
///
/// `handle` must be valid or `NULL`; `request_json` must be null or NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_assemble_procedure_json(
    handle: *const FlightDeckCifpDb,
    request_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(inner) = (unsafe { handle.as_ref() }) else {
        return json_err("NullHandle", "CIFP handle is null");
    };
    let Some(raw) = (unsafe { read_str(request_json) }) else {
        return json_err("InvalidInput", "request_json is null or invalid UTF-8");
    };
    let req: AssembleProcedureRequest = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&inner.db.assemble_procedure(&req))
}

/// Normalizes route tokens and splits dot-chained airway tokens (`SBJ.V3.MXE` -> `["SBJ", "V3", "MXE"]`).
///
/// # Safety
///
/// `tokens_json` must be null or a valid NUL-terminated UTF-8 JSON array of strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_tokenize_route_json(
    tokens_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(tokens_json) }) else {
        return json_err("InvalidInput", "tokens_json is null or invalid UTF-8");
    };
    let tokens: Vec<String> = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&tokenize_route_tokens(&tokens))
}

/// Splices assembled SID/STAR/Approach legs into an existing route waypoint list.
///
/// # Safety
///
/// `request_json` must be null or a valid NUL-terminated UTF-8 JSON payload.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cifp_splice_procedure_json(
    request_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(request_json) }) else {
        return json_err("InvalidInput", "request_json is null or invalid UTF-8");
    };
    let req: SpliceProcedureRequest = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&splice_procedure_waypoints(&req))
}
