//! C-ABI entry points for the playback of a recorded flight track.

use core::slice;

use super::FlightDeckByteBuffer;
use flightdeck_core::FlightDeckSession;

/// Zero-allocation C-ABI status snapshot of active KML/GPX flight track replay.
#[repr(C)]
pub struct FlightDeckKmlStatus {
    /// Whether a KML or GPX flight track is currently loaded.
    pub has_track: bool,
    /// Whether replay progression is paused.
    pub paused: bool,
    /// Playback speed multiplier (`1.0` = real-time).
    pub speed_multiplier: f32,
    /// Current playback offset in seconds (`0.0..=duration_s`).
    pub elapsed_s: f64,
    /// Total track duration in seconds.
    pub duration_s: f64,
    /// Number of decoded track vertices.
    pub point_count: u32,
}

/// Loads UTF-8 KML (`<gx:Track>`, `<LineString>`) or GPX (`<trkpt>`) flight track bytes and
/// switches [`FlightDeckSession`] into `TelemetrySourceMode::KmlReplay` (`6`), returning `true` on success.
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `len > 0`, `bytes` must reference `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_load_kml(
    session: *mut FlightDeckSession,
    bytes: *const u8,
    len: usize,
    now_ms: u64,
) -> bool {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return false;
    };
    if len == 0 || bytes.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `bytes` points to `len` valid bytes.
    let slice = unsafe { slice::from_raw_parts(bytes, len) };
    sess.load_kml_bytes(slice, now_ms).is_ok()
}

/// Updates KML replay pause state and speed multiplier (`0.25x..=30.0x`) at `now_ms`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_set_kml_playback(
    session: *mut FlightDeckSession,
    paused: bool,
    speed_multiplier: f32,
    now_ms: u64,
) {
    // SAFETY: Checked for non-null by `as_mut`.
    if let Some(sess) = unsafe { session.as_mut() } {
        sess.set_kml_playback(paused, f64::from(speed_multiplier), now_ms);
    }
}

/// Seeks KML replay cursor to normalized `fraction` (`0.0..=1.0`) at `now_ms`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_seek_kml(
    session: *mut FlightDeckSession,
    fraction: f64,
    now_ms: u64,
) {
    // SAFETY: Checked for non-null by `as_mut`.
    if let Some(sess) = unsafe { session.as_mut() } {
        sess.seek_kml_fraction(fraction, now_ms);
    }
}

/// Returns current KML replay progress, speed, and point count.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_kml_status(
    session: *const FlightDeckSession,
) -> FlightDeckKmlStatus {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckKmlStatus {
            has_track: false,
            paused: true,
            speed_multiplier: 1.0,
            elapsed_s: 0.0,
            duration_s: 0.0,
            point_count: 0,
        };
    };
    let st = sess.kml_status();
    FlightDeckKmlStatus {
        has_track: st.has_track,
        paused: st.paused,
        speed_multiplier: st.speed_multiplier as f32,
        elapsed_s: st.elapsed_s,
        duration_s: st.duration_s,
        point_count: st.point_count as u32,
    }
}

/// Returns UTF-8 JSON containing loaded KML track metadata and `[lon, lat, alt_m]` coordinates.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_kml_track_json(
    session: *const FlightDeckSession,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(sess.kml_track_json().into_bytes())
}
