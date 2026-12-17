//! Host device IMU & internal GPS/baro C-ABI entry points (`CoreMotion`, `CoreLocation`, `ARKit`).

use flightdeck_core::fusion::math::Vec3;
use flightdeck_core::{
    AttitudeFusionMode, DeviceGnssSample, DeviceImuSample, FlightDeckSession,
};

/// Sets the active attitude fusion mode (`0 = Auto`, `1 = Panel + Gyro`, `2 = Own IMU Primary`).
///
/// # Safety
///
/// `session` must be a valid non-null pointer returned by `flightdeck_session_new_on`, or null (no-op).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_set_attitude_fusion_mode(
    session: *mut FlightDeckSession,
    mode_code: u8,
) {
    // SAFETY: Caller upholds pointer validity for `session`.
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    sess.set_attitude_fusion_mode(AttitudeFusionMode::from_code(mode_code));
}

/// Configures whether internal device GPS/baro may drive SVS navigation when Garmin/GDL-90 is offline.
///
/// # Safety
///
/// `session` must be a valid non-null pointer returned by `flightdeck_session_new_on`, or null (no-op).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_set_allow_device_gnss(
    session: *mut FlightDeckSession,
    allow: bool,
) {
    // SAFETY: Caller upholds pointer validity for `session`.
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    sess.set_allow_device_gnss_fallback(allow);
}

/// Ingests a `60–100 Hz` screen-aligned host device IMU sample (`rad/s`, `g`, optional compass `deg`).
///
/// # Safety
///
/// `session` must be a valid non-null pointer returned by `flightdeck_session_new_on`, or null (no-op).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_ingest_device_imu(
    session: *mut FlightDeckSession,
    gx_rps: f64,
    gy_rps: f64,
    gz_rps: f64,
    fx_g: f64,
    fy_g: f64,
    fz_g: f64,
    has_mag_hdg: bool,
    mag_hdg_deg: f64,
    now_ms: u64,
) {
    // SAFETY: Caller upholds pointer validity for `session`.
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    sess.ingest_device_imu(
        DeviceImuSample {
            gyro_screen_rps: Vec3::new(gx_rps, gy_rps, gz_rps),
            specific_force_screen_g: Vec3::new(fx_g, fy_g, fz_g),
            magnetic_heading_deg: has_mag_hdg.then_some(mag_hdg_deg),
        },
        now_ms,
    );
}

/// Ingests a fallback internal device GPS/baro sample (`CoreLocation` + `CMAltimeter`).
/// Pass NaN for `alt_msl_m` when only the horizontal GNSS solution is available.
///
/// # Safety
///
/// `session` must be a valid non-null pointer returned by `flightdeck_session_new_on`, or null (no-op).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_ingest_device_gnss(
    session: *mut FlightDeckSession,
    lat_deg: f64,
    lon_deg: f64,
    alt_msl_m: f64,
    has_pa_ft: bool,
    pa_ft: f64,
    has_gs_kt: bool,
    gs_kt: f64,
    has_trk_deg: bool,
    trk_deg: f64,
    has_vsi_fpm: bool,
    vsi_fpm: f64,
    now_ms: u64,
) {
    // SAFETY: Caller upholds pointer validity for `session`.
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    sess.ingest_device_gnss(
        DeviceGnssSample {
            latitude_deg: lat_deg,
            longitude_deg: lon_deg,
            gnss_altitude_m: alt_msl_m,
            pressure_altitude_ft: has_pa_ft.then_some(pa_ft),
            ground_speed_kt: has_gs_kt.then_some(gs_kt),
            ground_track_true_deg: has_trk_deg.then_some(trk_deg),
            vertical_speed_fpm: has_vsi_fpm.then_some(vsi_fpm),
        },
        now_ms,
    );
}

/// Cages (`Zero Pitch & Roll`) the `SO(3)` device mount matrix to the current gravity vector.
///
/// # Safety
///
/// `session` must be a valid non-null pointer returned by `flightdeck_session_new_on`, or null (`false`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_cage_attitude_zero(
    session: *mut FlightDeckSession,
) -> bool {
    // SAFETY: Caller upholds pointer validity for `session`.
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return false;
    };
    sess.cage_attitude_zero()
}

/// Resets the device mount matrix to default panel/yoke geometry.
///
/// # Safety
///
/// `session` must be a valid non-null pointer returned by `flightdeck_session_new_on`, or null (no-op).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_reset_attitude_cage(session: *mut FlightDeckSession) {
    // SAFETY: Caller upholds pointer validity for `session`.
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return;
    };
    sess.reset_attitude_cage();
}
