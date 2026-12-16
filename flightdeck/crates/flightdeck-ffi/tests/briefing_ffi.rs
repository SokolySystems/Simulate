//! Integration tests for `flightdeck-ffi` briefing C-ABI entry points.

use core::{ptr, slice};
use flightdeck_ffi::{
    FlightDeckByteBuffer, flightdeck_airac_code_at_unix, flightdeck_briefing_airport_badges_json,
    flightdeck_briefing_airport_key, flightdeck_briefing_build_geojson_json,
    flightdeck_briefing_build_panel_summary_json, flightdeck_briefing_execute_tool_json,
    flightdeck_briefing_fallback_qa_json, flightdeck_briefing_geometry_polygon_ring_json,
    flightdeck_briefing_item_filter_json, flightdeck_briefing_parse_ngb_json,
    flightdeck_briefing_parse_runway_closures_json, flightdeck_briefing_plan_tour_bundle_json,
    flightdeck_briefing_runway_closure_line_on_json, flightdeck_briefing_runway_closure_lines_json,
    flightdeck_briefing_same_airport, flightdeck_briefing_same_runway_end,
    flightdeck_briefing_validate_tour_json, flightdeck_byte_buffer_free,
    flightdeck_chart_56day_cycle_json, flightdeck_decode_aviation_text_json,
    flightdeck_fpl_parse_comment_metadata_json, flightdeck_session_free, flightdeck_session_new_on,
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

fn sample_ewr_ddntm_json() -> String {
    json!({
        "ddntm": {
            "closedUnsafeNotam": [{
                "location": "EWR",
                "notamRecord": [{
                    "notamLocation": "EWR",
                    "notamNumber": "12/069",
                    "notamKeyword": "RWY_NOTAM_KEYWORD",
                    "encodedText": "!EWR 12/069 EWR RWY 11/29 CLSD",
                    "plainText": "Newark RWY 11/29 closed"
                }]
            }]
        }
    })
    .to_string()
}

#[test]
fn parse_geojson_and_badges_work_with_null_session() {
    let ngb = json!({
        "ddntm": {
            "closedUnsafeNotam": [{
                "location": "EWR",
                "notamRecord": [{
                    "notamLocation": "EWR",
                    "notamNumber": "12/069",
                    "notamKeyword": "RWY_NOTAM_KEYWORD",
                    "encodedText": "!EWR 12/069 EWR RWY 11/29 CLSD",
                    "plainText": "Newark RWY 11/29 closed"
                }]
            }]
        },
        "metar": {
            "isEmpty": false,
            "metarSection": [{
                "metars": [{
                    "airportId": "KAGC",
                    "geometry": { "location": { "latitude": 40.3544, "longitude": -79.9302 } },
                    "currentMetar": {
                        "condition": "LIFR",
                        "text": { "encodedText": "KAGC 141853Z 27010KT 1/2SM FG OVC002" }
                    }
                }]
            }]
        }
    })
    .to_string();
    let ctx = json!({ "keyAirports": ["KEWR", "KAGC"], "flightRules": "IFR" }).to_string();

    let items_json = unsafe {
        take_utf8_and_free(flightdeck_briefing_parse_ngb_json(
            ptr::null(),
            ngb.as_ptr(),
            ngb.len(),
            ctx.as_ptr(),
            ctx.len(),
        ))
    };
    let items: Value = serde_json::from_str(&items_json).unwrap_or_default();
    assert_eq!(items.as_array().map_or(0, Vec::len), 2);

    let geo_req = json!({
        "items": items,
        "visibleGroups": ["TFR", "NOTAM", "WX", "METAR"],
        "itemFilters": ["Closed", "TFR", "Areas", "Airport", "Obstacles", "Weather"],
        "selectedItemIds": ["metar-KAGC"],
        "runwayClosures": []
    })
    .to_string();
    let geo_json = unsafe {
        take_utf8_and_free(flightdeck_briefing_build_geojson_json(
            geo_req.as_ptr(),
            geo_req.len(),
        ))
    };
    let geo: Value = serde_json::from_str(&geo_json).unwrap_or_default();
    assert!(
        geo.get("features")
            .and_then(|v| v.as_array())
            .is_some_and(|f| !f.is_empty())
    );

    let badge_req = json!({
        "items": items,
        "visibleGroups": ["TFR", "NOTAM", "WX", "METAR"],
        "itemFilters": ["Closed", "TFR", "Areas", "Airport", "Obstacles", "Weather"]
    })
    .to_string();
    let badges_json = unsafe {
        take_utf8_and_free(flightdeck_briefing_airport_badges_json(
            badge_req.as_ptr(),
            badge_req.len(),
        ))
    };
    assert!(badges_json.starts_with('['));
}

#[test]
fn live_session_anchors_runway_notam_and_validates_tour_and_tools() {
    let sess = flightdeck_session_new_on(0);
    assert!(!sess.is_null());

    let ngb = sample_ewr_ddntm_json();
    let ctx = json!({ "keyAirports": ["KEWR"], "flightRules": "IFR" }).to_string();
    let items_json = unsafe {
        take_utf8_and_free(flightdeck_briefing_parse_ngb_json(
            sess,
            ngb.as_ptr(),
            ngb.len(),
            ctx.as_ptr(),
            ctx.len(),
        ))
    };
    let items: Value = serde_json::from_str(&items_json).unwrap_or_default();
    let plan_req = json!({
        "briefingId": "b-ffi-1",
        "title": "KEWR Area",
        "items": items,
        "route": [],
        "keyAirports": ["KEWR"],
        "cruiseAltitudeFt": 5500,
        "maxCandidates": 16
    })
    .to_string();
    let plan_json = unsafe {
        take_utf8_and_free(flightdeck_briefing_plan_tour_bundle_json(
            sess,
            plan_req.as_ptr(),
            plan_req.len(),
        ))
    };
    let plan: Value = serde_json::from_str(&plan_json).unwrap_or_default();
    let projected = plan.get("projected").cloned().unwrap_or(Value::Null);
    let key_mappings = plan
        .get("promptBundle")
        .and_then(|p| p.get("keyMappings"))
        .cloned()
        .unwrap_or(Value::Null);
    let first_is_runway = projected
        .as_array()
        .and_then(|a| a.first())
        .and_then(|p| p.get("anchor"))
        .and_then(|a| a.get("isRunwayAnchor"))
        .and_then(|v| v.as_bool());
    assert_eq!(first_is_runway, Some(true));

    verify_validate_and_tools(sess, &projected, &key_mappings);
    unsafe { flightdeck_session_free(sess) };
}

fn verify_validate_and_tools(
    sess: *mut flightdeck_core::FlightDeckSession,
    projected: &Value,
    key_mappings: &Value,
) {
    let val_req = json!({
        "briefingId": "b-ffi-1",
        "title": "KEWR Area",
        "provenance": "appleFoundationModel",
        "overallBriefing": "Newark runway closure active.",
        "rawStops": [{
            "phase": "departure",
            "title": "Newark Runway 11/29",
            "pilotTakeaway": "Runway 11/29 is closed at KEWR.",
            "itemIds": ["B1", "HALLUCINATED"],
            "cameraPreset": "runwayDetail"
        }],
        "keyMappings": key_mappings,
        "projected": projected
    })
    .to_string();
    let val_json = unsafe {
        take_utf8_and_free(flightdeck_briefing_validate_tour_json(
            val_req.as_ptr(),
            val_req.len(),
        ))
    };
    let tour: Value = serde_json::from_str(&val_json).unwrap_or_default();
    let stop_ids = tour
        .get("stops")
        .and_then(|s| s.as_array())
        .and_then(|a| a.first())
        .and_then(|s| s.get("itemIds"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    assert_eq!(stop_ids, vec![json!("!EWR 12/069")]);

    let tool_req = json!({
        "projected": projected,
        "keyMappings": key_mappings,
        "toolRequest": { "tool": "focus_briefing_item", "itemId": "B1", "cameraPreset": "runwayDetail" }
    })
    .to_string();
    let tool_json = unsafe {
        take_utf8_and_free(flightdeck_briefing_execute_tool_json(
            sess,
            tool_req.as_ptr(),
            tool_req.len(),
        ))
    };
    let tool_resp: Value = serde_json::from_str(&tool_json).unwrap_or_default();
    assert_eq!(
        tool_resp.get("focusedItemId").and_then(|v| v.as_str()),
        Some("!EWR 12/069")
    );

    let qa_req = json!({
        "projected": projected,
        "keyMappings": key_mappings,
        "question": "Which runway is closed at EWR?"
    })
    .to_string();
    let qa_json = unsafe {
        take_utf8_and_free(flightdeck_briefing_fallback_qa_json(
            sess,
            qa_req.as_ptr(),
            qa_req.len(),
        ))
    };
    let qa_resp: Value = serde_json::from_str(&qa_json).unwrap_or_default();
    assert_eq!(
        qa_resp.get("focusedItemId").and_then(|v| v.as_str()),
        Some("!EWR 12/069")
    );
}

#[test]
fn decode_aviation_text_json_handles_metar_and_taf() {
    let kind_m = "metar";
    let metar = "KBWI 150254Z 00000KT 2SM BR FEW002 OVC003 14/14 A2959";
    let fcat = "LIFR";
    let metar_json = unsafe {
        take_utf8_and_free(flightdeck_decode_aviation_text_json(
            kind_m.as_ptr(),
            kind_m.len(),
            metar.as_ptr(),
            metar.len(),
            fcat.as_ptr(),
            fcat.len(),
        ))
    };
    let m_val: Value = serde_json::from_str(&metar_json).unwrap_or_default();
    assert!(
        m_val
            .get("decodedText")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.contains("Calm") && s.contains("Mist"))
    );

    let kind_t = "taf";
    let taf = "TAF KBWI 150000Z 1500/1606 18008KT P6SM SCT040 FM150600 22012KT 3SM BR OVC012";
    let taf_json = unsafe {
        take_utf8_and_free(flightdeck_decode_aviation_text_json(
            kind_t.as_ptr(),
            kind_t.len(),
            taf.as_ptr(),
            taf.len(),
            ptr::null(),
            0,
        ))
    };
    let t_val: Value = serde_json::from_str(&taf_json).unwrap_or_default();
    let empty: Vec<Value> = Vec::new();
    let fields = t_val
        .get("fields")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty);
    assert!(
        fields
            .iter()
            .any(|f| f.get("label").and_then(|v| v.as_str()) == Some("From 15/06:00Z"))
    );
}

fn sample_teb_rwy_items() -> Value {
    json!([{
        "id": "!TEB 12/054",
        "category": "notam",
        "severity": "warning",
        "code": "KTEB",
        "title": "KTEB RWY 06/24",
        "summary": "",
        "encodedText": "!TEB 12/054 KTEB RWY 06/24 CLSD 202612161100-202612161700",
        "plainText": "",
        "notamKeyword": "RWY",
        "sections": ["ntmdep"]
    }])
}

#[test]
fn closure_c_abi_round_trip() {
    let items = sample_teb_rwy_items();
    let items_str = items.to_string();
    let closures_str = unsafe {
        take_utf8_and_free(flightdeck_briefing_parse_runway_closures_json(
            items_str.as_ptr(),
            items_str.len(),
        ))
    };
    let closures: Value = serde_json::from_str(&closures_str).unwrap_or_default();
    let first = closures
        .as_array()
        .and_then(|a| a.first())
        .cloned()
        .unwrap_or_default();
    assert_eq!(first.get("endA").and_then(Value::as_str), Some("06"));

    let line_req = json!({
        "closure": first,
        "segment": { "endA": "6", "endB": "24", "lonA": -74.06, "latA": 40.85, "lonB": -74.05, "latB": 40.86, "lengthM": 1500.0 },
        "departureUnixSecs": 1797238000.0
    })
    .to_string();
    let line_str = unsafe {
        take_utf8_and_free(flightdeck_briefing_runway_closure_line_on_json(
            line_req.as_ptr(),
            line_req.len(),
        ))
    };
    let line_val: Value = serde_json::from_str(&line_str).unwrap_or_default();
    assert_eq!(
        line_val.get("markEnds").and_then(Value::as_bool),
        Some(true)
    );

    let sess = flightdeck_session_new_on(0);
    let lines_req =
        json!({ "items": items, "departureUnixSecs": 1797238000.0, "showAll": true }).to_string();
    let lines_str = unsafe {
        take_utf8_and_free(flightdeck_briefing_runway_closure_lines_json(
            sess,
            lines_req.as_ptr(),
            lines_req.len(),
        ))
    };
    unsafe { flightdeck_session_free(sess) };
    let lines_arr: Value = serde_json::from_str(&lines_str).unwrap_or_default();
    assert!(!lines_arr.as_array().is_none_or(Vec::is_empty));
}

#[test]
fn panel_summary_and_airport_key_c_abi_round_trip() {
    let kewr = "KEWR";
    let ewr = "ewr";
    assert!(unsafe {
        flightdeck_briefing_same_airport(kewr.as_ptr(), kewr.len(), ewr.as_ptr(), ewr.len())
    });
    assert!(unsafe { flightdeck_briefing_same_runway_end("06".as_ptr(), 2, "6".as_ptr(), 1) });
    assert!(!unsafe { flightdeck_briefing_same_runway_end("6L".as_ptr(), 2, "6R".as_ptr(), 2) });
    let key = unsafe { take_utf8_and_free(flightdeck_briefing_airport_key(kewr.as_ptr(), 4)) };
    assert_eq!(key, "EWR");

    let sum_req = json!({
        "kind": { "kind": "route", "departure": "KTEB", "destination": "N51", "routeString": "DCT", "corridorWidthNm": 25 },
        "fetchedAtUnix": 1797238000.0,
        "nowUnix": 1797238060.0,
        "currentRoute": ["KTEB", "N51"],
        "items": sample_teb_rwy_items(),
        "itemFilters": ["Closed", "TFR", "Areas", "Airport", "Obstacles", "Weather"]
    })
    .to_string();
    let sum_str = unsafe {
        take_utf8_and_free(flightdeck_briefing_build_panel_summary_json(
            sum_req.as_ptr(),
            sum_req.len(),
        ))
    };
    let sum_val: Value = serde_json::from_str(&sum_str).unwrap_or_default();
    assert_eq!(
        sum_val.get("title").and_then(Value::as_str),
        Some("KTEB→N51")
    );
    assert_eq!(
        sum_val.get("runwayClosureCount").and_then(Value::as_u64),
        Some(1)
    );
}

#[test]
fn filter_geometry_airac_and_comment_metadata_c_abi_round_trip() {
    let items_val = sample_teb_rwy_items();
    let item = items_val
        .as_array()
        .and_then(|a| a.first())
        .cloned()
        .unwrap_or_default()
        .to_string();
    let filter_str = unsafe {
        take_utf8_and_free(flightdeck_briefing_item_filter_json(
            item.as_ptr(),
            item.len(),
        ))
    };
    assert_eq!(filter_str, "\"Airport\"");

    let circle = json!({"circle": {"centerLatitudeDeg": 40.7, "centerLongitudeDeg": -74.2, "radiusNm": 5.0}}).to_string();
    let ring_str = unsafe {
        take_utf8_and_free(flightdeck_briefing_geometry_polygon_ring_json(
            circle.as_ptr(),
            circle.len(),
            12,
        ))
    };
    let ring_val: Value = serde_json::from_str(&ring_str).unwrap_or_default();
    assert_eq!(ring_val.as_array().map(Vec::len), Some(13));

    let airac = unsafe { take_utf8_and_free(flightdeck_airac_code_at_unix(1_793_264_460)) };
    assert_eq!(airac, "2611");
    let chart_str = unsafe { take_utf8_and_free(flightdeck_chart_56day_cycle_json(1_793_264_460)) };
    let chart_val: Value = serde_json::from_str(&chart_str).unwrap_or_default();
    assert_eq!(
        chart_val.get("effectiveDate").and_then(Value::as_str),
        Some("2026-10-29")
    );

    let comment = std::ffi::CString::new("Fix | ALT:>=3000 | TURN:FO·L").unwrap_or_default();
    let meta_str =
        unsafe { take_utf8_and_free(flightdeck_fpl_parse_comment_metadata_json(comment.as_ptr())) };
    let meta_val: Value = serde_json::from_str(&meta_str).unwrap_or_default();
    assert_eq!(
        meta_val.get("cleanName").and_then(Value::as_str),
        Some("Fix")
    );
    assert_eq!(
        meta_val.get("altitudeRaw").and_then(Value::as_str),
        Some(">=3000")
    );
    assert_eq!(
        meta_val.get("turnType").and_then(Value::as_str),
        Some("fly_over")
    );
    assert_eq!(
        meta_val.get("turnDirection").and_then(Value::as_str),
        Some("left")
    );
}
