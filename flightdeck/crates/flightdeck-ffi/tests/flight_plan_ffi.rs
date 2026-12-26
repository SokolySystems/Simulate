//! Integration tests for `flightdeck-ffi` flight-plan, leg-metric, constraint, and GeoJSON entry points.

use core::{ptr, slice};
use std::ffi::CString;

use flightdeck_ffi::{
    FlightDeckByteBuffer, flightdeck_along_track_samples_json,
    flightdeck_build_vertical_profile_snapshot_json, flightdeck_byte_buffer_free,
    flightdeck_courses_meet, flightdeck_flight_plan_geojson, flightdeck_flight_plan_normalize_json,
    flightdeck_flight_plan_reduce_json, flightdeck_great_circle_destination,
    flightdeck_parse_altitude_constraint_feet_json, flightdeck_parse_altitude_constraint_json,
    flightdeck_route_gc_samples_json, flightdeck_route_leg_metrics,
};
use serde_json::{Value, json};

unsafe fn take_utf8_and_free(buf: FlightDeckByteBuffer) -> String {
    if buf.ptr.is_null() || buf.len == 0 {
        return String::new();
    }
    let bytes = unsafe { slice::from_raw_parts(buf.ptr, buf.len) }.to_vec();
    unsafe { flightdeck_byte_buffer_free(buf) };
    String::from_utf8(bytes).unwrap_or_default()
}

fn cstr(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}

#[test]
fn route_leg_metrics_and_gc_samples_work() {
    let m = flightdeck_route_leg_metrics(40.6925, -74.1687, 40.6398, -73.7789, 6_371_000.0);
    assert!(m.distance_meters > 30_000.0 && m.distance_meters < 40_000.0);
    assert!(m.initial_bearing_true_deg > 90.0 && m.initial_bearing_true_deg < 120.0);

    let buf = flightdeck_route_gc_samples_json(
        40.6925,
        -74.1687,
        47.4502,
        -122.3088,
        6_371_000.0,
        250.0,
        2,
        32,
    );
    let raw = unsafe { take_utf8_and_free(buf) };
    let pts: Vec<[f64; 2]> = serde_json::from_str(&raw).unwrap_or_default();
    assert!(pts.len() >= 3);
}

#[test]
fn a_destination_and_a_crossing_agree_with_the_leg_metrics() {
    let radius_m = 6_371_008.8;
    let there = flightdeck_great_circle_destination(40.6925, -74.1687, 281.0, 500_000.0, radius_m);
    let leg = flightdeck_route_leg_metrics(
        40.6925,
        -74.1687,
        there.latitude_deg,
        there.longitude_deg,
        radius_m,
    );
    assert!((leg.distance_meters - 500_000.0).abs() < 1e-3);
    assert!((leg.initial_bearing_true_deg - 281.0).abs() < 1e-6);

    let from = flightdeck_route_leg_metrics(
        37.6188,
        -122.375,
        there.latitude_deg,
        there.longitude_deg,
        radius_m,
    );
    let meet = |bearing_deg: f64| {
        flightdeck_courses_meet(
            40.6925,
            -74.1687,
            281.0,
            37.6188,
            -122.375,
            bearing_deg,
            45.0,
        )
    };
    let met = meet(from.initial_bearing_true_deg);
    assert!((met.latitude_deg - there.latitude_deg).abs() < 1e-6);
    assert!((met.longitude_deg - there.longitude_deg).abs() < 1e-6);
    let apart = meet(from.initial_bearing_true_deg + 180.0);
    assert!(apart.latitude_deg.is_nan() && apart.longitude_deg.is_nan());
}

#[test]
fn altitude_constraint_parsers_and_null_safety_work() {
    let null_c = unsafe { flightdeck_parse_altitude_constraint_json(ptr::null()) };
    let null_raw = unsafe { take_utf8_and_free(null_c) };
    assert!(null_raw.contains("null"));

    let raw = cstr("FL180+");
    let parsed_buf = unsafe { flightdeck_parse_altitude_constraint_json(raw.as_ptr()) };
    let parsed: Value =
        serde_json::from_str(&unsafe { take_utf8_and_free(parsed_buf) }).unwrap_or_default();
    assert_eq!(parsed["constraint"]["kind"], "atOrAbove");
    assert_eq!(parsed["constraint"]["feet"], 18000);

    let tag = cstr("6200 FT-10000 FT · FAF");
    let range_buf = unsafe { flightdeck_parse_altitude_constraint_feet_json(tag.as_ptr()) };
    let range: Value =
        serde_json::from_str(&unsafe { take_utf8_and_free(range_buf) }).unwrap_or_default();
    assert_eq!(range["minFt"], 6200.0);
    assert_eq!(range["maxFt"], 10000.0);
}

#[test]
fn reduce_normalize_and_geojson_work() {
    let err_buf = unsafe { flightdeck_flight_plan_reduce_json(ptr::null(), ptr::null()) };
    let err_raw = unsafe { take_utf8_and_free(err_buf) };
    assert!(err_raw.contains("InvalidInput"));

    let state = json!({
        "waypoints": [],
        "activeWaypointIndex": 0,
        "routeRevision": 0,
        "bodyRadiusMeters": 6_371_000.0
    });
    let wp_ewr = json!({
        "id": "00000000-0000-0000-0000-000000000001",
        "ident": "KEWR",
        "name": "Newark",
        "latitudeDeg": 40.6925,
        "longitudeDeg": -74.1687,
        "kind": "airport",
        "runways": ["04R"],
        "altitudeConstraintTag": "",
        "airwayOrProcedureTag": "",
        "procedureRoleTag": "",
        "isMissedApproach": false,
        "pointKey": "",
        "altitudeConstraint": { "kind": "none" },
        "turnType": "Fly-By",
        "turnDirection": "Auto"
    });
    let action = json!({ "kind": "appendWaypoint", "waypoint": wp_ewr });
    let s_c = cstr(&state.to_string());
    let a_c = cstr(&action.to_string());
    let out_buf = unsafe { flightdeck_flight_plan_reduce_json(s_c.as_ptr(), a_c.as_ptr()) };
    let out: Value =
        serde_json::from_str(&unsafe { take_utf8_and_free(out_buf) }).unwrap_or_default();
    assert_eq!(out["mutated"], true);
    assert_eq!(out["state"]["routeRevision"], 1);

    let norm_in = cstr(&out["state"].to_string());
    let norm_buf = unsafe { flightdeck_flight_plan_normalize_json(norm_in.as_ptr()) };
    let norm: Value =
        serde_json::from_str(&unsafe { take_utf8_and_free(norm_buf) }).unwrap_or_default();
    assert_eq!(norm["activeWaypointIndex"], 0);

    let geo_in = cstr(
        &json!({
            "kmlCoords": [],
            "waypoints": out["state"]["waypoints"],
            "activeWaypointIndex": 0,
            "bodyRadiusMeters": 6_371_000.0,
            "previewPrimary": [],
            "previewMissed": [],
            "previewPoints": []
        })
        .to_string(),
    );
    let geo_buf = unsafe { flightdeck_flight_plan_geojson(geo_in.as_ptr()) };
    let geo: Value =
        serde_json::from_str(&unsafe { take_utf8_and_free(geo_buf) }).unwrap_or_default();
    assert_eq!(geo["type"], "FeatureCollection");
    assert_eq!(geo["features"].as_array().map(Vec::len), Some(1));
}

#[test]
fn along_track_and_vertical_profile_ffi_work() {
    let wps = json!([
        {
            "id": "00000000-0000-0000-0000-000000000001",
            "pointKey": "cifp:N51:R12:BONIE",
            "ident": "BONIE",
            "kind": "fix",
            "name": "BONIE",
            "region": "",
            "latitudeDeg": 40.55,
            "longitudeDeg": -74.55,
            "altitudeDatumM": 0.0,
            "runways": [],
            "airwayOrProcedureTag": "RNAV 12",
            "altitudeConstraintTag": "+3000 FT",
            "altitudeConstraint": { "kind": "atOrAbove", "feet": 3000 },
            "turnType": "Fly-By",
            "turnDirection": "Auto",
            "procedureRoleTag": "IAF",
            "isMissedApproach": false
        },
        {
            "id": "00000000-0000-0000-0000-000000000002",
            "pointKey": "apt:N51",
            "ident": "N51",
            "kind": "airport",
            "name": "Solberg",
            "region": "",
            "latitudeDeg": 40.6259,
            "longitudeDeg": -74.7364,
            "altitudeDatumM": 32.0,
            "runways": ["12"],
            "airwayOrProcedureTag": "",
            "altitudeConstraintTag": "",
            "altitudeConstraint": { "kind": "none" },
            "turnType": "Fly-By",
            "turnDirection": "Auto",
            "procedureRoleTag": "",
            "isMissedApproach": false
        }
    ]);

    let samp_in = cstr(
        &json!({ "waypoints": wps, "bodyRadiusMeters": 6_371_000.0, "sampleCount": 8 }).to_string(),
    );
    let samp_raw =
        unsafe { take_utf8_and_free(flightdeck_along_track_samples_json(samp_in.as_ptr())) };
    let samp: Value = serde_json::from_str(&samp_raw).unwrap_or(Value::Null);
    assert_eq!(samp.as_array().map(Vec::len), Some(8));

    let prof_in = cstr(
        &json!({
            "title": "N51 RNAV 12",
            "airportElevFt": 105.0,
            "waypoints": wps,
            "activeIdent": "BONIE",
            "bodyRadiusMeters": 6_371_000.0,
            "ownshipLatDeg": 40.58,
            "ownshipLonDeg": -74.62,
            "ownshipAltitudeMslM": 900.0,
            "terrainSamples": [],
            "precisionGlideslope": true,
            "isPreview": false
        })
        .to_string(),
    );
    let prof_raw = unsafe {
        take_utf8_and_free(flightdeck_build_vertical_profile_snapshot_json(
            prof_in.as_ptr(),
        ))
    };
    let prof: Value = serde_json::from_str(&prof_raw).unwrap_or(Value::Null);
    assert_eq!(prof["title"], "N51 RNAV 12");
    assert_eq!(prof["fixes"].as_array().map(Vec::len), Some(2));
}
