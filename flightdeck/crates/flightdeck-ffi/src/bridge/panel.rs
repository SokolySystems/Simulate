//! C-ABI entry points for multi-source `world-surveillance` (`Internet ADS-B` + `GDL-90` +
//! `Garmin Panel`), ownship ADS-B shadow omission, CXP auth, and bidirectional `FPN/RP` / `FPN/RI` sync.

use super::{FlightDeckByteBuffer, encode_write_batch};
use core::slice;
use flightdeck_core::FlightDeckSession;

/// Resets per-connection Garmin Connext framing, handshake phase, and cached panel route state
/// while preserving configured authorization credentials.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_reset_connext(session: *mut FlightDeckSession) {
    // SAFETY: Checked for non-null by `as_mut`.
    if let Some(sess) = unsafe { session.as_mut() } {
        sess.reset_connext();
    }
}

/// Configures Garmin Connext (`com.garmin.connext`) challenge-response authorization material.
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `seed_len > 0` / `blob_len > 0`, pointers must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_configure_connext_auth(
    session: *mut FlightDeckSession,
    key_slot: u32,
    seed_ptr: *const u8,
    seed_len: usize,
    blob_ptr: *const u8,
    blob_len: usize,
) {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    let seed = if seed_len == 0 || seed_ptr.is_null() {
        &[]
    } else {
        // SAFETY: Caller guarantees `seed_ptr` points to `seed_len` readable bytes.
        unsafe { slice::from_raw_parts(seed_ptr, seed_len) }
    };
    let blob = if blob_len == 0 || blob_ptr.is_null() {
        &[]
    } else {
        // SAFETY: Caller guarantees `blob_ptr` points to `blob_len` readable bytes.
        unsafe { slice::from_raw_parts(blob_ptr, blob_len) }
    };
    sess.configure_connext_auth(key_slot, seed, blob);
}

/// Immediately requests the active route (`0x5002`) and active leg (`0x5010`) from a Garmin panel,
/// returning framed outbound transport writes (`u32 count` + `[u32 len, bytes]`).
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_request_panel_fpl(
    session: *const FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    encode_write_batch(&sess.request_panel_flight_plan())
}

/// Encodes EFB waypoints JSON (`[{"ident":"KEWR","lat":40.6925,"lon":-74.1687},...]`) into an
/// outbound Garmin `FPN/RI:F:...` flight-plan write batch (`svc 0x50, src 0x01, sub 0x1000`).
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `json_len > 0`, `json_utf8` must reference `json_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_write_panel_fpl_json(
    session: *mut FlightDeckSession,
    json_utf8: *const u8,
    json_len: usize,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return FlightDeckByteBuffer::empty();
    };
    if json_len == 0 || json_utf8.is_null() {
        return FlightDeckByteBuffer::empty();
    }
    // SAFETY: Caller guarantees `json_utf8` points to `json_len` readable bytes.
    let bytes = unsafe { slice::from_raw_parts(json_utf8, json_len) };
    let Ok(text) = core::str::from_utf8(bytes) else {
        return FlightDeckByteBuffer::empty();
    };
    match sess.write_panel_flight_plan_json(text) {
        Ok(writes) => encode_write_batch(&writes),
        Err(_) => FlightDeckByteBuffer::empty(),
    }
}

/// Ingests an Internet ADS-B `readsb` v2 JSON payload (`adsb.lol` / `airplanes.live`) at `now_ms`,
/// returning the number of observations fused into `world-surveillance`.
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `len > 0`, `bytes` must reference `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_ingest_internet_adsb_json(
    session: *mut FlightDeckSession,
    bytes: *const u8,
    len: usize,
    now_ms: u64,
) -> u32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return 0;
    };
    if len == 0 || bytes.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees `bytes` points to `len` readable bytes.
    let slice = unsafe { slice::from_raw_parts(bytes, len) };
    sess.ingest_internet_adsb_json(slice, now_ms)
}

/// Configures whether ownship's ADS-B shadow is omitted (`omit_ownship`) and sets an optional
/// manual 6-hex ICAO24 (`"AD99B0"`) or US N-number (`"N9758H"`) override.
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `query_len > 0`, `query_utf8` must reference readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_set_ownship_filter(
    session: *mut FlightDeckSession,
    omit_ownship: bool,
    query_utf8: *const u8,
    query_len: usize,
) {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    let query_opt = if query_len == 0 || query_utf8.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `query_utf8` points to `query_len` readable bytes.
        let slice = unsafe { slice::from_raw_parts(query_utf8, query_len) };
        core::str::from_utf8(slice).ok()
    };
    sess.set_ownship_adsb_filter(omit_ownship, query_opt);
}

/// Returns UTF-8 JSON describing `world-surveillance` source counts, ownship identity/omission,
/// and connected Garmin panel status + `FPN/RP` route.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_panel_surveillance_json(
    session: *const FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.surveillance_and_panel_status_json().into_bytes())
}

/// Returns the shared UDP discovery beacon port (`63093`) used across all EFB platforms.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_discovery_beacon_port() -> u16 {
    flightdeck_core::panel_discovery::DISCOVERY_BEACON_PORT
}

/// Ingests one UDP `:63093` simulator discovery beacon from `sender_utf8` at `now_ms`,
/// returning `true` when the datagram decoded as a reachable simulator panel endpoint.
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `len > 0` / `sender_len > 0`, pointers must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_ingest_discovery_beacon(
    session: *mut FlightDeckSession,
    bytes: *const u8,
    len: usize,
    sender_utf8: *const u8,
    sender_len: usize,
    now_ms: u64,
) -> bool {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return false;
    };
    if len == 0 || bytes.is_null() || sender_len == 0 || sender_utf8.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `bytes` references `len` readable bytes.
    let datagram = unsafe { slice::from_raw_parts(bytes, len) };
    // SAFETY: Caller guarantees `sender_utf8` references `sender_len` readable bytes.
    let sender_bytes = unsafe { slice::from_raw_parts(sender_utf8, sender_len) };
    let Ok(sender_addr) = core::str::from_utf8(sender_bytes) else {
        return false;
    };
    sess.ingest_discovery_beacon(datagram, sender_addr, now_ms)
}

/// Prunes stale entries at `now_ms` and returns UTF-8 JSON of active discovered simulators.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_discovered_panels_json(
    session: *mut FlightDeckSession,
    now_ms: u64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.discovered_panels_json(now_ms).into_bytes())
}

/// Clears all discovered simulator endpoints from `session`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_clear_discovered_panels(session: *mut FlightDeckSession) {
    // SAFETY: Checked for non-null by `as_mut`.
    if let Some(sess) = unsafe { session.as_mut() } {
        sess.clear_discovered_panels();
    }
}

/// Returns the standard X-Plane / MSFS ForeFlight-protocol UDP receiver port (`49002`).
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_xplane_udp_port() -> u16 {
    flightdeck_core::xplane_udp::XPLANE_FOREFLIGHT_UDP_PORT
}

/// Ingests one X-Plane / MSFS ForeFlight UDP (`:49002`) datagram (`XGPS`, `XATT`, `XTRA`),
/// returning the count of decoded messages applied.
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `len > 0`, `bytes` must reference `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_ingest_xplane_udp(
    session: *mut FlightDeckSession,
    bytes: *const u8,
    len: usize,
    now_ms: u64,
) -> u32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return 0;
    };
    if len == 0 || bytes.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees `bytes` points to `len` valid bytes.
    let slice = unsafe { slice::from_raw_parts(bytes, len) };
    sess.ingest_xplane_udp_bytes(slice, now_ms)
}

/// Computes the minimal-detour EFB insertion index using shared [`flightdeck_core::route_editor`] math.
///
/// # Safety
///
/// When `count > 0`, `lats_ptr` and `lons_ptr` must reference `count` readable `f64` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_route_optimal_insertion_index(
    lats_ptr: *const f64,
    lons_ptr: *const f64,
    count: usize,
    active_index: usize,
    new_lat_deg: f64,
    new_lon_deg: f64,
    is_airport: bool,
    planet_radius_m: f64,
) -> usize {
    if count == 0 || lats_ptr.is_null() || lons_ptr.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees both coordinate arrays hold `count` valid `f64` entries.
    let lats = unsafe { slice::from_raw_parts(lats_ptr, count) };
    // SAFETY: Caller guarantees both coordinate arrays hold `count` valid `f64` entries.
    let lons = unsafe { slice::from_raw_parts(lons_ptr, count) };
    let coords: Vec<flightdeck_core::route_editor::RoutePointCoord> = lats
        .iter()
        .zip(lons.iter())
        .map(|(&lat_deg, &lon_deg)| flightdeck_core::route_editor::RoutePointCoord {
            lat_deg,
            lon_deg,
        })
        .collect();
    flightdeck_core::route_editor::optimal_insertion_index(
        &coords,
        active_index,
        new_lat_deg,
        new_lon_deg,
        is_airport,
        planet_radius_m,
    )
    .0
}
