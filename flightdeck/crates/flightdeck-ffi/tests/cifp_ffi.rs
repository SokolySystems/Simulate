//! Integration tests for `flightdeck-ffi` `FBCIFP01` C-ABI entry points.

use core::{ptr, slice};
use std::ffi::CString;

use flightdeck_ffi::{
    FlightDeckByteBuffer, flightdeck_byte_buffer_free, flightdeck_cifp_airways_geojson,
    flightdeck_cifp_assemble_procedure_json, flightdeck_cifp_expand_airway_json,
    flightdeck_cifp_free, flightdeck_cifp_lookup_airway_json, flightdeck_cifp_metadata_json,
    flightdeck_cifp_open_bytes, flightdeck_cifp_open_file, flightdeck_cifp_procedures_json,
    flightdeck_cifp_splice_procedure_json, flightdeck_cifp_tokenize_route_json,
    flightdeck_cifp_transition_legs_json,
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

fn pad8(s: &str) -> [u8; 8] {
    let mut out = [0_u8; 8];
    for (d, b) in out.iter_mut().zip(s.as_bytes().iter().copied()) {
        *d = b;
    }
    out
}

fn sample_fbcifp01() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"FBCIFP01");
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(b"2612");
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&[0_u8; 12]);

    out.extend_from_slice(&pad8("V3"));
    out.push(b'V');
    out.push(0);
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());

    for (id, lat, lon) in [
        ("SBJ", 40.5830_f64, -74.7418_f64),
        ("MXE", 39.9181, -75.6708),
    ] {
        out.extend_from_slice(&pad8(id));
        out.extend_from_slice(b"K6");
        out.push(1);
        out.push(0);
        out.extend_from_slice(&((lat * 1_000_000.0).round() as i32).to_le_bytes());
        out.extend_from_slice(&((lon * 1_000_000.0).round() as i32).to_le_bytes());
        out.extend_from_slice(&25_u16.to_le_bytes());
        out.extend_from_slice(&180_u16.to_le_bytes());
    }

    out.extend_from_slice(&pad8("KEWR"));
    out.extend_from_slice(&pad8("I22L"));
    out.push(2);
    out.push(b'I');
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());

    out.extend_from_slice(&pad8(""));
    out.push(1);
    out.push(b'I');
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());

    for (id, pt, fl, lat, lon, alt) in [
        (
            "DANDY",
            b"CF",
            (1_u8 << 0) | (1_u8 << 3),
            40.76_f64,
            -74.12_f64,
            2200_u32,
        ),
        ("RW22L", b"CF", (1_u8 << 0) | (1_u8 << 4), 40.70, -74.16, 65),
    ] {
        out.extend_from_slice(&pad8(id));
        out.extend_from_slice(pt);
        out.push(3);
        out.push(1);
        out.push(fl);
        out.push(0);
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&((lat * 1_000_000.0).round() as i32).to_le_bytes());
        out.extend_from_slice(&((lon * 1_000_000.0).round() as i32).to_le_bytes());
        out.extend_from_slice(&alt.to_le_bytes());
        out.extend_from_slice(&0_u32.to_le_bytes());
    }
    out
}

#[test]
fn cifp_ffi_open_and_airways_work() {
    let missing = unsafe { flightdeck_cifp_open_file(ptr::null()) };
    assert!(missing.is_null());

    let data = sample_fbcifp01();
    let db = unsafe { flightdeck_cifp_open_bytes(data.as_ptr(), data.len()) };
    assert!(!db.is_null());

    let meta: Value =
        serde_json::from_str(&unsafe { take_utf8_and_free(flightdeck_cifp_metadata_json(db)) })
            .unwrap_or(Value::Null);
    assert_eq!(meta["airacCode"], "2612");

    let awy_c = cstr("V3");
    let awy: Value = serde_json::from_str(&unsafe {
        take_utf8_and_free(flightdeck_cifp_lookup_airway_json(db, awy_c.as_ptr()))
    })
    .unwrap_or(Value::Null);
    assert_eq!(awy["fixCount"], 2);

    let sbj = cstr("SBJ");
    let mxe = cstr("MXE");
    let exp: Value = serde_json::from_str(&unsafe {
        take_utf8_and_free(flightdeck_cifp_expand_airway_json(
            db,
            awy_c.as_ptr(),
            sbj.as_ptr(),
            mxe.as_ptr(),
            false,
        ))
    })
    .unwrap_or(Value::Null);
    assert_eq!(
        exp.as_array()
            .and_then(|a| a.first())
            .and_then(|v| v["ident"].as_str()),
        Some("MXE")
    );

    let geo: Value = serde_json::from_str(&unsafe {
        take_utf8_and_free(flightdeck_cifp_airways_geojson(
            db, 39.0, -76.5, 41.0, -74.0, true, false,
        ))
    })
    .unwrap_or(Value::Null);
    assert_eq!(geo["features"].as_array().map(Vec::len), Some(1));
    unsafe { flightdeck_cifp_free(db) };
}

#[test]
fn cifp_ffi_procedures_assemble_and_splice_work() {
    let data = sample_fbcifp01();
    let db = unsafe { flightdeck_cifp_open_bytes(data.as_ptr(), data.len()) };
    assert!(!db.is_null());

    let ewr = cstr("KEWR");
    let procs: Value = serde_json::from_str(&unsafe {
        take_utf8_and_free(flightdeck_cifp_procedures_json(db, ewr.as_ptr(), true, 2))
    })
    .unwrap_or(Value::Null);
    assert_eq!(
        procs
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| v["shortBadge"].as_str()),
        Some("ILS 22L")
    );

    let legs: Value = serde_json::from_str(&unsafe {
        take_utf8_and_free(flightdeck_cifp_transition_legs_json(db, 0, 2))
    })
    .unwrap_or(Value::Null);
    assert_eq!(legs.as_array().map(Vec::len), Some(2));

    let req = cstr(
        &json!({ "airportIdent": "KEWR", "kind": 2, "procedureIdent": "I22L", "isVectorsToFinal": true })
            .to_string(),
    );
    let assembled: Value = serde_json::from_str(&unsafe {
        take_utf8_and_free(flightdeck_cifp_assemble_procedure_json(db, req.as_ptr()))
    })
    .unwrap_or(Value::Null);
    assert_eq!(assembled["vtfFafIdent"], "DANDY");

    let tok_in = cstr(&json!(["SBJ.V3.MXE"]).to_string());
    let tok_out: Value = serde_json::from_str(&unsafe {
        take_utf8_and_free(flightdeck_cifp_tokenize_route_json(tok_in.as_ptr()))
    })
    .unwrap_or(Value::Null);
    assert_eq!(tok_out, json!(["SBJ", "V3", "MXE"]));

    let splice_req = cstr(
        &json!({
            "currentWaypoints": [],
            "kind": 2,
            "airportIdent": "KEWR",
            "shortBadge": "ILS 22L",
            "associatedRunwayDesignator": "22L",
            "rawLegs": assembled["waypoints"],
        })
        .to_string(),
    );
    let spliced: Value = serde_json::from_str(&unsafe {
        take_utf8_and_free(flightdeck_cifp_splice_procedure_json(splice_req.as_ptr()))
    })
    .unwrap_or(Value::Null);
    assert_eq!(spliced["waypoints"].as_array().map(Vec::len), Some(2));
    unsafe { flightdeck_cifp_free(db) };
}
