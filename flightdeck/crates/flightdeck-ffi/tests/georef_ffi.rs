//! Integration tests for [`flightdeck_ffi`] plate georeferencing C-ABI entry points.

use std::ffi::CString;

use flightdeck_ffi::{
    flightdeck_byte_buffer_free, flightdeck_georef_solve_apd_graticule_json,
    flightdeck_georef_solve_apd_thresholds_json, flightdeck_georef_solve_apd_vectors_json,
    flightdeck_georef_solve_geopdf_vp_json,
};
use serde_json::Value;

fn call_json(
    func: unsafe extern "C" fn(*const core::ffi::c_char) -> flightdeck_ffi::FlightDeckByteBuffer,
    body: &str,
) -> Value {
    let c_body = CString::new(body).unwrap_or_default();
    // SAFETY: `c_body` is a valid NUL-terminated UTF-8 C string; returned buffer is freed below.
    let buf = unsafe { func(c_body.as_ptr()) };
    // SAFETY: `buf.ptr` and `buf.len` describe a valid byte slice owned by `buf`.
    let bytes = unsafe { std::slice::from_raw_parts(buf.ptr, buf.len) }.to_vec();
    // SAFETY: `buf` was returned by a `flightdeck_*` FFI call above.
    unsafe { flightdeck_byte_buffer_free(buf) };
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

#[test]
fn geopdf_and_graticule_ffi_solve_round_trip() {
    let vp_req = r#"{
        "bbox": [0.0, 0.0, 400.0, 600.0],
        "lpts": [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
        "gpts": [40.50, -74.80, 40.50, -74.60, 40.70, -74.60, 40.70, -74.80]
    }"#;
    let vp_res = call_json(flightdeck_georef_solve_geopdf_vp_json, vp_req);
    assert!(
        vp_res
            .get("centerLatitudeDeg")
            .and_then(Value::as_f64)
            .is_some()
    );

    let grat_req = r#"{
        "latTicks": [{"pos": 100.0, "deg": 40.68}, {"pos": 500.0, "deg": 40.70}],
        "lonTicks": [{"pos": 100.0, "deg": -74.19}, {"pos": 500.0, "deg": -74.1636}],
        "mediaBox": {"xMin": 0.0, "yMin": 0.0, "xMax": 600.0, "yMax": 800.0}
    }"#;
    let grat_res = call_json(flightdeck_georef_solve_apd_graticule_json, grat_req);
    assert!(
        grat_res
            .get("cornersLonLat")
            .and_then(Value::as_array)
            .is_some_and(|a| a.len() == 8)
    );

    let empty_vec = call_json(
        flightdeck_georef_solve_apd_vectors_json,
        r#"{"pdfRunways":[],"runwaySegments":[],"tokenPoints":[],"refLatDeg":40.0,"refLonDeg":-74.0,"mediaBox":{"xMin":0,"yMin":0,"xMax":600,"yMax":800}}"#,
    );
    assert_eq!(empty_vec, Value::Null);

    let empty_thr = call_json(
        flightdeck_georef_solve_apd_thresholds_json,
        r#"{"candidates":[],"refLatDeg":40.0,"refLonDeg":-74.0,"mediaBox":{"xMin":0,"yMin":0,"xMax":600,"yMax":800}}"#,
    );
    assert_eq!(empty_thr, Value::Null);
}
