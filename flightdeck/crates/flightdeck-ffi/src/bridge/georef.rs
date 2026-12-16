//! C-ABI entry points for [`flightdeck_map::georef`] (`/VP` affine & APD georeferencing).

use core::ffi::c_char;

use flightdeck_map::georef::{
    ApdGraticuleSolveInput, ApdThresholdSolveInput, ApdVectorSolveInput, GeoPdfViewportInput,
    solve_apd_from_graticule, solve_apd_from_thresholds, solve_apd_from_vector_runways,
    solve_geopdf_viewport,
};

use super::FlightDeckByteBuffer;
use super::fpl::{json_err, json_ok, read_str};

/// Solves an ISO 32000-1 GeoPDF `/VP` dictionary from serialized `GeoPdfViewportInput` JSON.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 JSON string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_georef_solve_geopdf_vp_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidInput", "input_json is null or invalid UTF-8");
    };
    let input: GeoPdfViewportInput = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&solve_geopdf_viewport(&input))
}

/// Solves FAA `APD` corner registration from PDF vector runway polygons JSON.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 JSON string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_georef_solve_apd_vectors_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidInput", "input_json is null or invalid UTF-8");
    };
    let input: ApdVectorSolveInput = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&solve_apd_from_vector_runways(&input))
}

/// Solves FAA `APD` corner registration from surveyed runway threshold RANSAC JSON.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 JSON string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_georef_solve_apd_thresholds_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidInput", "input_json is null or invalid UTF-8");
    };
    let input: ApdThresholdSolveInput = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&solve_apd_from_thresholds(&input))
}

/// Solves FAA `APD` corner registration from neatline graticule ticks JSON.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 JSON string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_georef_solve_apd_graticule_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidInput", "input_json is null or invalid UTF-8");
    };
    let input: ApdGraticuleSolveInput = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&solve_apd_from_graticule(&input))
}
