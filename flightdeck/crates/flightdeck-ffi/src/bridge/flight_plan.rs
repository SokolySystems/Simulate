//! C-ABI entry points for [`flightdeck_map::flight_plan`] (state machine, leg metrics,
//! great-circle sampling, altitude constraints, and RFC 7946 route/corridor GeoJSON).

use core::ffi::c_char;

use flightdeck_map::flight_plan::{
    AlongTrackSamplesInput, FlightPlanAction, FlightPlanGeoJsonInput, FlightPlanState,
    FlightPlanWaypoint, LegDivision, LoadedProcedureSelection, UnreadRouteText,
    VerticalProfileInput, along_track_sample_coordinates, approx_magnetic_variation_deg,
    build_flight_plan_geojson, build_vertical_profile_snapshot, divide_leg, format_icao_route,
    normalized_state, parse_altitude_constraint, parse_altitude_constraint_feet, reduce,
};
use great_circle::{LatLon, METRES_PER_NM, Sphere};
use serde::{Deserialize, Serialize};

use super::FlightDeckByteBuffer;
use super::fpl::{json_err, json_ok, read_str};

/// Zero-allocation C-ABI spherical leg metrics returned by [`flightdeck_route_leg_metrics`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightDeckRouteLegMetrics {
    /// Great-circle surface distance in metres.
    pub distance_meters: f64,
    /// Initial true course in `[0, 360)` degrees.
    pub initial_bearing_true_deg: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ParsedConstraintEnvelope {
    constraint: Option<flightdeck_map::flight_plan::WaypointAltitudeConstraint>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ParsedFeetRangeEnvelope {
    min_ft: Option<f64>,
    max_ft: Option<f64>,
}

/// Computes spherical haversine distance and true initial bearing between two surface points.
// SAFETY: Pure value function with no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_route_leg_metrics(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
    radius_meters: f64,
) -> FlightDeckRouteLegMetrics {
    let leg = Sphere::new(radius_meters).leg(
        LatLon::new(lat1_deg, lon1_deg),
        LatLon::new(lat2_deg, lon2_deg),
    );
    FlightDeckRouteLegMetrics {
        distance_meters: leg.distance_m,
        initial_bearing_true_deg: leg.initial_bearing_deg,
    }
}

/// Computes signed spherical cross-track error in NM (positive = right, negative = left).
// SAFETY: Pure value function with no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_compute_cross_track_nm(
    from_lat_deg: f64,
    from_lon_deg: f64,
    to_lat_deg: f64,
    to_lon_deg: f64,
    own_lat_deg: f64,
    own_lon_deg: f64,
    radius_meters: f64,
) -> f64 {
    Sphere::new(radius_meters).cross_track_m(
        LatLon::new(from_lat_deg, from_lon_deg),
        LatLon::new(to_lat_deg, to_lon_deg),
        LatLon::new(own_lat_deg, own_lon_deg),
    ) / METRES_PER_NM
}

/// Returns WMM2025 magnetic declination in degrees (East positive, so `mag = true - variation`).
// SAFETY: Pure value function with no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_approx_magnetic_variation_deg(lat_deg: f64, lon_deg: f64) -> f64 {
    approx_magnetic_variation_deg(lat_deg, lon_deg)
}

/// Samples intermediate `[lat_deg, lon_deg]` coordinates along the shortest great-circle arc.
// SAFETY: Pure value function returning an owned byte buffer freed via `flightdeck_byte_buffer_free`.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_route_gc_samples_json(
    from_lat_deg: f64,
    from_lon_deg: f64,
    to_lat_deg: f64,
    to_lon_deg: f64,
    radius_meters: f64,
    step_nm: f64,
    min_steps: usize,
    max_steps: usize,
) -> FlightDeckByteBuffer {
    let ends: Vec<[f64; 2]> = divide_leg(
        Sphere::new(radius_meters),
        LatLon::new(from_lat_deg, from_lon_deg),
        LatLon::new(to_lat_deg, to_lon_deg),
        LegDivision {
            longest_nm: step_nm,
            min_parts: min_steps,
            max_parts: max_steps,
        },
    )
    .into_iter()
    .map(|place| [place.lat_deg, place.lon_deg])
    .collect();
    json_ok(&ends)
}

/// Parses a pilot-entered or wire altitude constraint string (`>=2000`, `3000..5000`, `FL180+`).
///
/// # Safety
///
/// `raw_utf8` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_parse_altitude_constraint_json(
    raw_utf8: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(raw_utf8) }) else {
        return json_ok(&ParsedConstraintEnvelope { constraint: None });
    };
    json_ok(&ParsedConstraintEnvelope {
        constraint: parse_altitude_constraint(raw),
    })
}

/// Extracts `(minFt, maxFt)` bounds from a CIFP `altitude_constraint_tag` string.
///
/// # Safety
///
/// `tag_utf8` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_parse_altitude_constraint_feet_json(
    tag_utf8: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(tag) = (unsafe { read_str(tag_utf8) }) else {
        return json_ok(&ParsedFeetRangeEnvelope {
            min_ft: None,
            max_ft: None,
        });
    };
    let (min_ft, max_ft) = parse_altitude_constraint_feet(tag);
    json_ok(&ParsedFeetRangeEnvelope { min_ft, max_ft })
}

/// Applies one serialized `FlightPlanAction` to `FlightPlanState` and returns `{ state, mutated }`.
///
/// # Safety
///
/// Both pointers must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_flight_plan_reduce_json(
    state_json: *const c_char,
    action_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw_state) = (unsafe { read_str(state_json) }) else {
        return json_err("InvalidInput", "state_json is null or invalid UTF-8");
    };
    let Some(raw_action) = (unsafe { read_str(action_json) }) else {
        return json_err("InvalidInput", "action_json is null or invalid UTF-8");
    };
    let state: FlightPlanState = match serde_json::from_str(raw_state) {
        Ok(s) => s,
        Err(err) => return json_err("ParseError", err),
    };
    let action: FlightPlanAction = match serde_json::from_str(raw_action) {
        Ok(a) => a,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&reduce(state, action))
}

/// Enforces F1–F8 invariants on a serialized `FlightPlanState`.
///
/// # Safety
///
/// `state_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_flight_plan_normalize_json(
    state_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw_state) = (unsafe { read_str(state_json) }) else {
        return json_err("InvalidInput", "state_json is null or invalid UTF-8");
    };
    let state: FlightPlanState = match serde_json::from_str(raw_state) {
        Ok(s) => s,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&normalized_state(state))
}

/// Builds an RFC 7946 `FeatureCollection` JSON buffer from `FlightPlanGeoJsonInput`.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_flight_plan_geojson(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw_input) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidInput", "input_json is null or invalid UTF-8");
    };
    let input: FlightPlanGeoJsonInput = match serde_json::from_str(raw_input) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    FlightDeckByteBuffer::from_vec(build_flight_plan_geojson(&input).into_bytes())
}

/// Computes evenly spaced along-track corridor coordinates for terrain DEM elevation sampling.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 JSON `AlongTrackSamplesInput`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_along_track_samples_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw_input) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidInput", "input_json is null or invalid UTF-8");
    };
    let input: AlongTrackSamplesInput = match serde_json::from_str(raw_input) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&along_track_sample_coordinates(
        &input.waypoints,
        input.body_radius_meters,
        input.sample_count,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormatIcaoRouteInput {
    #[serde(default)]
    waypoints: Vec<FlightPlanWaypoint>,
    #[serde(default)]
    departure_procedure: Option<LoadedProcedureSelection>,
    #[serde(default)]
    arrival_procedure: Option<LoadedProcedureSelection>,
    #[serde(default)]
    unread: UnreadRouteText,
}

/// Formats flight-plan waypoints, active SID/STAR selections and the unread parts of the route into
/// canonical ICAO Field 15 strings.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 JSON object containing
/// `{ waypoints, departureProcedure?, arrivalProcedure?, unread? }`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_flight_plan_format_icao_route_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw_input) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidInput", "input_json is null or invalid UTF-8");
    };
    let input: FormatIcaoRouteInput = match serde_json::from_str(raw_input) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&format_icao_route(
        &input.waypoints,
        input.departure_procedure.as_ref(),
        input.arrival_procedure.as_ref(),
        &input.unread,
    ))
}

/// Builds a 2D [`flightdeck_map::flight_plan::VerticalProfileSnapshot`] from serialized `VerticalProfileInput`.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 JSON `VerticalProfileInput`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_build_vertical_profile_snapshot_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(raw_input) = (unsafe { read_str(input_json) }) else {
        return json_err("InvalidInput", "input_json is null or invalid UTF-8");
    };
    let input: VerticalProfileInput = match serde_json::from_str(raw_input) {
        Ok(v) => v,
        Err(err) => return json_err("ParseError", err),
    };
    json_ok(&build_vertical_profile_snapshot(&input))
}
