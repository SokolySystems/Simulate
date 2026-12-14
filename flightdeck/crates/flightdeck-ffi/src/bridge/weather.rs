//! Multi-source `Airmass` weather ingress, clock advancement, and stage-aware GeoJSON C-ABI bridge.

use super::FlightDeckByteBuffer;
use core::slice;
use flightdeck_core::FlightDeckSession;

/// Ingests Internet AviationWeather.gov (`AWC`) JSON into the session's `Airmass` store.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `utf8` must point
/// to `len` readable bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_ingest_internet_weather_json(
    session: *mut FlightDeckSession,
    utf8: *const u8,
    len: usize,
    now_utc_ms: i64,
    now_mono_ms: u64,
) -> u32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return 0;
    };
    if utf8.is_null() || len == 0 {
        return 0;
    }
    let bytes = unsafe { slice::from_raw_parts(utf8, len) };
    let Ok(text) = core::str::from_utf8(bytes) else {
        return 0;
    };
    sess.ingest_internet_weather_json(text, now_utc_ms, now_mono_ms)
}

/// Seeds the session's `Airmass` store with preflight Leidos NGB weather JSON.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `utf8` must point
/// to `len` readable bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_ingest_leidos_weather_json(
    session: *mut FlightDeckSession,
    utf8: *const u8,
    len: usize,
    now_utc_ms: i64,
    now_mono_ms: u64,
) -> u32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return 0;
    };
    if utf8.is_null() || len == 0 {
        return 0;
    }
    let bytes = unsafe { slice::from_raw_parts(utf8, len) };
    let Ok(text) = core::str::from_utf8(bytes) else {
        return 0;
    };
    sess.ingest_leidos_weather_json(text, now_utc_ms, now_mono_ms)
}

/// Advances the `Airmass` weather lifecycle clock so expired products drop cleanly.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_advance_weather(
    session: *mut FlightDeckSession,
    now_utc_ms: i64,
    now_mono_ms: u64,
) {
    if let Some(sess) = unsafe { session.as_mut() } {
        sess.advance_weather(now_utc_ms, now_mono_ms);
    }
}

/// Current monotonic `Airmass` snapshot revision (`0` when `session` is `NULL` or empty).
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_weather_snapshot_revision(
    session: *const FlightDeckSession,
) -> u64 {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return 0;
    };
    sess.weather_snapshot_revision()
}

/// Returns compact JSON weather aggregator status (`snapshot_revision`, per-source counts).
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_weather_status_json(
    session: *const FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.weather_status_json().into_bytes())
}

/// Emits stage- and altitude-aware GeoJSON (`FeatureCollection`) for `Airmass` weather advisories.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_weather_advisories_geojson(
    session: *const FlightDeckSession,
    stage_code: u8,
    zoom: f64,
    has_pinned_plate: bool,
    all_altitudes: bool,
    now_utc_ms: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let json = sess.weather_advisories_geojson(
        stage_code,
        zoom,
        has_pinned_plate,
        all_altitudes,
        now_utc_ms,
    );
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

/// Emits stage-aware GeoJSON (`FeatureCollection`) for `Airmass` station weather (`METAR` / `PIREP`).
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_weather_stations_geojson(
    session: *const FlightDeckSession,
    stage_code: u8,
    zoom: f64,
    has_pinned_plate: bool,
    all_altitudes: bool,
    now_utc_ms: i64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let json = sess.weather_stations_geojson(
        stage_code,
        zoom,
        has_pinned_plate,
        all_altitudes,
        now_utc_ms,
    );
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{
        flightdeck_byte_buffer_free, flightdeck_session_free, flightdeck_session_new_on,
    };

    #[test]
    fn c_abi_weather_ingest_and_geojson_roundtrip() {
        let session = flightdeck_session_new_on(0);
        assert!(!session.is_null());
        let payload = br#"{"metars":[{"icaoId":"KTEB","rawOb":"KTEB 12008KT 10SM SKC","fltCat":"VFR","lat":40.85,"lon":-74.06,"obsTime":1797200000}],"advisories":[]}"#;
        let accepted = unsafe {
            flightdeck_session_ingest_internet_weather_json(
                session,
                payload.as_ptr(),
                payload.len(),
                1_797_200_100_000,
                100,
            )
        };
        assert_eq!(accepted, 1);
        assert!(unsafe { flightdeck_session_weather_snapshot_revision(session) } >= 1);

        let stn_buf = unsafe {
            flightdeck_session_weather_stations_geojson(
                session,
                0,
                7.0,
                false,
                false,
                1_797_200_100_000,
            )
        };
        let slice = unsafe { slice::from_raw_parts(stn_buf.ptr, stn_buf.len) };
        let text = core::str::from_utf8(slice).expect("valid utf8");
        assert!(text.contains("KTEB"));
        assert!(text.contains("internet_awc"));
        unsafe { flightdeck_byte_buffer_free(stn_buf) };
        unsafe { flightdeck_session_free(session) };
    }
}
