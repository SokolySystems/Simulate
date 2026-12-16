//! Phase 2 C-ABI entry points: briefing request payloads, `.fpl`/`.gpx` exchange, and Connext FPN dedup.

use core::ffi::c_char;
use core::slice;

use flightdeck_link::connext::plan::{
    decode_fpn_route, encode_fpn_coord, encode_fpn_ri_body, validate_fpn_ri_body,
};
use flightdeck_link::telemetry::RouteWaypoint;
use icao_fpl::briefing_payload::{build_area_briefing_payload, build_route_briefing_payload};
use icao_fpl::exchange::{
    ExportWaypoint, export_garmin_fpl_xml, parse_comment_metadata, parse_route_text_or_url,
};
use icao_fpl::plan::IcaoFlightPlan;
use icao_fpl::vehicle::UserVehicle;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{json_err, json_ok, read_str};
use crate::bridge::FlightDeckByteBuffer;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum BriefingPayloadRequest {
    Route {
        plan: Box<IcaoFlightPlan>,
        corridor_width_nm: u16,
        not_a_briefing: bool,
        web_user_name: String,
        include_ngb_type: bool,
        now_unix: i64,
    },
    Area {
        fix_name: String,
        radius_nm: u16,
        vehicle: Box<UserVehicle>,
        not_a_briefing: bool,
        web_user_name: String,
        include_ngb_type: bool,
        departure_utc_unix: i64,
    },
}

/// Builds a Flight Service briefing payload JSON from [`IcaoFlightPlan`] or [`UserVehicle`].
///
/// # Safety
///
/// `request_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_build_briefing_payload_json(
    request_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(request_json) }) else {
        return json_err("InvalidArgument", "request_json is null or invalid UTF-8");
    };
    let req: BriefingPayloadRequest = match serde_json::from_str(raw) {
        Ok(r) => r,
        Err(err) => return json_err("InvalidJson", err),
    };
    let body = match req {
        BriefingPayloadRequest::Route {
            plan,
            corridor_width_nm,
            not_a_briefing,
            web_user_name,
            include_ngb_type,
            now_unix,
        } => build_route_briefing_payload(
            &plan,
            corridor_width_nm,
            not_a_briefing,
            &web_user_name,
            include_ngb_type,
            now_unix,
        ),
        BriefingPayloadRequest::Area {
            fix_name,
            radius_nm,
            vehicle,
            not_a_briefing,
            web_user_name,
            include_ngb_type,
            departure_utc_unix,
        } => build_area_briefing_payload(
            &fix_name,
            radius_nm,
            &vehicle,
            not_a_briefing,
            &web_user_name,
            include_ngb_type,
            departure_utc_unix,
        ),
    };
    json_ok(&body)
}

/// Imports `.fpl` XML, `.gpx` route, ForeFlight/Garmin URL, Connext `FPN/` string, or ICAO route text.
///
/// # Safety
///
/// If `data_len > 0`, `data_ptr` must reference `data_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_exchange_import_json(
    data_ptr: *const u8,
    data_len: usize,
) -> FlightDeckByteBuffer {
    if data_ptr.is_null() || data_len == 0 {
        return json_err("InvalidArgument", "empty exchange payload");
    }
    // SAFETY: Caller guarantees `data_len` readable bytes at `data_ptr`.
    let bytes = unsafe { slice::from_raw_parts(data_ptr, data_len) };
    let Ok(text) = core::str::from_utf8(bytes) else {
        return json_err(
            "InvalidUtf8",
            "Flight plan exchange payload is not valid UTF-8",
        );
    };
    let trimmed = text.trim();
    if trimmed.to_ascii_uppercase().starts_with("FPN/") {
        let parsed = decode_fpn_route(trimmed.as_bytes());
        if !parsed.waypoints.is_empty() {
            let explicit: Vec<Value> = parsed
                .waypoints
                .into_iter()
                .map(|w| {
                    json!({
                        "identifier": w.ident,
                        "garminType": "INT",
                        "countryCode": "",
                        "latitudeDeg": w.latitude_deg,
                        "longitudeDeg": w.longitude_deg,
                        "elevationM": 0.0,
                        "comment": w.altitude_constraint.map(|a| format!("ALT:{a}")).unwrap_or_default(),
                    })
                })
                .collect();
            return json_ok(&json!({
                "formatLabel": "Garmin Connext FPN",
                "routeName": "",
                "tokens": [],
                "explicitWaypoints": explicit,
            }));
        }
    }
    match parse_route_text_or_url(trimmed) {
        Some(parsed) => json_ok(&parsed),
        None => json_err("UnrecognizedFormat", "No valid flight plan waypoints found"),
    }
}

/// Exports waypoints JSON into Garmin/ForeFlight `.fpl` v1 XML bytes (`{"xml":"..."}`).
///
/// # Safety
///
/// Pointers must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_exchange_export_fpl_xml(
    waypoints_json: *const c_char,
    route_name: *const c_char,
    created_iso_utc: *const c_char,
) -> FlightDeckByteBuffer {
    let (Some(wps_s), Some(created_s)) = (unsafe { read_str(waypoints_json) }, unsafe {
        read_str(created_iso_utc)
    }) else {
        return json_err("InvalidArgument", "null or invalid UTF-8 argument");
    };
    let wps: Vec<ExportWaypoint> = match serde_json::from_str(wps_s) {
        Ok(w) => w,
        Err(err) => return json_err("InvalidJson", err),
    };
    let name_opt = unsafe { read_str(route_name) };
    match export_garmin_fpl_xml(&wps, name_opt, created_s) {
        Some(xml) => json_ok(&json!({ "xml": xml })),
        None => json_err("EmptyRoute", "Cannot export empty route to .fpl XML"),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EncodeFpnInput {
    mode: String,
    waypoints: Vec<EncodeFpnWaypoint>,
    departure_procedure: Option<EncodeProcTag>,
    arrival_procedure: Option<EncodeProcTag>,
    approach_procedure: Option<EncodeProcTag>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EncodeFpnWaypoint {
    ident: String,
    latitude_deg: f64,
    longitude_deg: f64,
    is_airport: bool,
    is_cifp: bool,
    airway_or_procedure_tag: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EncodeProcTag {
    airport_ident: String,
    procedure_ident: String,
    runway_transition_ident: Option<String>,
    enroute_or_feeder_transition_ident: Option<String>,
    is_partial: bool,
    is_vectors_to_final: bool,
}

/// Encodes route waypoints and optional CIFP procedures into a validated Garmin `FPN/RI:...` string.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_connext_encode_fpn_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidArgument", "input_json is null or invalid UTF-8");
    };
    let input: EncodeFpnInput = match serde_json::from_str(raw) {
        Ok(i) => i,
        Err(err) => return json_err("InvalidJson", err),
    };
    if input.waypoints.is_empty() {
        return json_ok(&json!({ "fpnBody": "", "note": "Empty route" }));
    }
    let has_proc = input.departure_procedure.is_some()
        || input.arrival_procedure.is_some()
        || input.approach_procedure.is_some();
    if input.mode != "garminGfpProcedures" || !has_proc {
        let route_wps: Vec<RouteWaypoint> = input
            .waypoints
            .iter()
            .map(|w| RouteWaypoint {
                ident: w.ident.clone(),
                latitude_deg: w.latitude_deg,
                longitude_deg: w.longitude_deg,
                has_coords: true,
                altitude_constraint: None,
            })
            .collect();
        return match encode_fpn_ri_body(&route_wps) {
            Ok(bytes) => json_ok(&json!({
                "fpnBody": String::from_utf8_lossy(&bytes),
                "note": "Fixes Only (:F:)"
            })),
            Err(err) => json_err("ConnextError", err),
        };
    }
    build_gfp_fpn_response(&input)
}

fn build_gfp_fpn_response(input: &EncodeFpnInput) -> FlightDeckByteBuffer {
    let mut segs = vec!["FPN/RI".to_owned()];
    let mut notes = vec!["GFP 190-01007".to_owned()];
    let dep_idx = input.waypoints.iter().position(|w| w.is_airport);
    let arr_idx = input
        .waypoints
        .iter()
        .rposition(|w| w.is_airport)
        .filter(|&i| Some(i) != dep_idx);
    if let Some(d_i) = dep_idx
        && let Some(wp) = input.waypoints.get(d_i)
    {
        segs.push(format!(":DA:{}", wp.ident));
    } else if let Some(sid) = &input.departure_procedure {
        segs.push(format!(":DA:{}", sid.airport_ident));
    }
    let skip_sid = append_sid_tags(&mut segs, &mut notes, input.departure_procedure.as_ref());
    let skip_star = input.arrival_procedure.is_some();
    let skip_app = input.approach_procedure.is_some();
    for (idx, wp) in input.waypoints.iter().enumerate() {
        if Some(idx) == dep_idx || Some(idx) == arr_idx {
            continue;
        }
        if wp.is_cifp {
            let is_sid = wp.airway_or_procedure_tag.starts_with("SID ");
            let is_star = wp.airway_or_procedure_tag.starts_with("STAR ");
            if (is_sid && skip_sid) || (is_star && skip_star) || (!is_sid && !is_star && skip_app) {
                continue;
            }
        }
        let Ok(coord) = encode_fpn_coord(wp.latitude_deg, wp.longitude_deg) else {
            return json_err("ConnextError", "Invalid waypoint coordinate");
        };
        let alnum: String = wp
            .ident
            .trim()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if wp.ident.contains(['/', '.']) || alnum.is_empty() || alnum.len() > 6 {
            segs.push(format!(":F:{coord}"));
        } else {
            segs.push(format!(":F:{alnum},{coord}"));
        }
    }
    append_arrival_tags(&mut segs, &mut notes, input, arr_idx);
    let body = segs.concat();
    if let Err(err) = validate_fpn_ri_body(&body) {
        return json_err("ConnextError", err);
    }
    json_ok(&json!({ "fpnBody": body, "note": notes.join(" · ") }))
}

fn append_sid_tags(
    segs: &mut Vec<String>,
    notes: &mut Vec<String>,
    sid: Option<&EncodeProcTag>,
) -> bool {
    let Some(s) = sid else { return false };
    if s.is_partial {
        notes.push("partial SID expanded as :F: fixes".to_owned());
        return false;
    }
    let mut tag = s.procedure_ident.clone();
    if let Some(enr) = s
        .enroute_or_feeder_transition_ident
        .as_deref()
        .filter(|v| !v.is_empty())
    {
        tag.push('.');
        tag.push_str(enr);
    }
    segs.push(format!(":D:{tag}"));
    if let Some(rwy) = s
        .runway_transition_ident
        .as_deref()
        .filter(|v| !v.is_empty())
    {
        let clean = rwy.replace("RWY", "").replace("RW", "");
        segs.push(format!(":R:{clean}"));
    }
    true
}

fn append_arrival_tags(
    segs: &mut Vec<String>,
    notes: &mut Vec<String>,
    input: &EncodeFpnInput,
    arr_idx: Option<usize>,
) {
    if let Some(a_i) = arr_idx
        && let Some(wp) = input.waypoints.get(a_i)
    {
        segs.push(format!(":AA:{}", wp.ident));
    } else if let Some(apt) = input
        .approach_procedure
        .as_ref()
        .or(input.arrival_procedure.as_ref())
        .map(|p| &p.airport_ident)
    {
        segs.push(format!(":AA:{apt}"));
    }
    if let Some(star) = &input.arrival_procedure {
        let mut tag = star.procedure_ident.clone();
        if let Some(enr) = star
            .enroute_or_feeder_transition_ident
            .as_deref()
            .filter(|v| !v.is_empty())
        {
            tag.push('.');
            tag.push_str(enr);
        }
        if let Some(rwy) = star
            .runway_transition_ident
            .as_deref()
            .filter(|v| !v.is_empty())
        {
            let clean = rwy.replace("RWY", "").replace("RW", "");
            tag.push_str(&format!("({clean})"));
        }
        segs.push(format!(":A:{tag}"));
    }
    if let Some(app) = &input.approach_procedure {
        let mut tag = app.procedure_ident.clone();
        if app.is_vectors_to_final {
            notes.push(format!("VTF (:AP:{tag})"));
        } else if let Some(iaf) = app
            .enroute_or_feeder_transition_ident
            .as_deref()
            .filter(|v| !v.is_empty())
        {
            tag.push('.');
            tag.push_str(iaf);
        }
        segs.push(format!(":AP:{tag}"));
    }
}

/// Decodes a Garmin `FPN/RI:` or `FPN/RP:` string via [`flightdeck_link::connext::plan::decode_fpn_route`].
///
/// # Safety
///
/// `fpn_utf8` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_connext_decode_fpn_json(
    fpn_utf8: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(fpn_utf8) }) else {
        return json_err("InvalidArgument", "fpn_utf8 is null or invalid UTF-8");
    };
    let parsed = decode_fpn_route(raw.as_bytes());
    let wps: Vec<Value> = parsed
        .waypoints
        .into_iter()
        .map(|w| {
            json!({
                "ident": w.ident,
                "latitudeDeg": w.latitude_deg,
                "longitudeDeg": w.longitude_deg,
                "hasCoords": w.has_coords,
                "altitudeConstraint": w.altitude_constraint,
            })
        })
        .collect();
    json_ok(&json!({
        "waypoints": wps,
        "departureTag": parsed.departure_tag,
        "arrivalTag": parsed.arrival_tag,
        "approachTag": parsed.approach_tag,
    }))
}

/// Parses `.fpl` waypoint `<comment>` metadata (`Name | ALT:... | TURN:...`) via `icao-fpl`.
///
/// # Safety
///
/// `raw_utf8` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_parse_comment_metadata_json(
    raw_utf8: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(raw_utf8) }) else {
        return json_err("InvalidArgument", "raw_utf8 is null or invalid UTF-8");
    };
    json_ok(&parse_comment_metadata(raw))
}
