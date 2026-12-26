//! RFC 7946 `FeatureCollection` builder for flight-plan legs, typed waypoints, KML replay tracks,
//! procedure previews, and 3D approach corridors.

use super::corridor::append_corridor_features;
use super::metrics::{LegDivision, divide_leg};
use super::models::{ActiveHoldPattern, FlightPlanWaypoint, WaypointTurnType};
use crate::cross_bearing::CrossBearingLeg;
use great_circle::{LatLon, METRES_PER_NM, Sphere};
use preview::{append_crossing_preview, append_preview_features};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use times::append_time_labels;

mod preview;
mod times;

/// Corridor 3D extrusion inputs resolved by the host controller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorridorGeoInput {
    /// Airport datum elevation in feet MSL.
    pub airport_elev_ft: f64,
    /// Ordered corridor waypoints starting at approach entry/IAF through destination.
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// True for precision glideslope ramp, false for non-precision stepdown blocks.
    pub precision_glideslope: bool,
}

/// Complete input bundle serialized from Swift `FlightDeckController.flightPlanGeoJson()`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightPlanGeoJsonInput {
    /// Downsampled `[lon, lat]` coordinates when KML replay/preview is active.
    #[serde(default)]
    pub kml_coords: Vec<[f64; 2]>,
    /// Committed flight-plan waypoints.
    #[serde(default)]
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// Active TO waypoint index.
    pub active_waypoint_index: usize,
    /// Planetary body render radius in metres.
    pub body_radius_meters: f64,
    /// Primary waypoints for non-destructive procedure preview (with airport appended if applicable).
    #[serde(default)]
    pub preview_primary: Vec<FlightPlanWaypoint>,
    /// Missed-approach preview waypoints.
    #[serde(default)]
    pub preview_missed: Vec<FlightPlanWaypoint>,
    /// All preview waypoints (primary raw + missed) for point symbol emission.
    #[serde(default)]
    pub preview_points: Vec<FlightPlanWaypoint>,
    /// Inbound leg the pilot is setting up to cross a point on a bearing.
    #[serde(default)]
    pub crossing_preview: Option<CrossBearingLeg>,
    /// Optional standby (draft/inactive) flight-plan waypoints rendered with distinct style.
    #[serde(default)]
    pub standby_waypoints: Vec<FlightPlanWaypoint>,
    /// Optional primary alternate (`ALTN 1`) waypoints rendered as dashed alternate overlay.
    #[serde(default)]
    pub alternate1_waypoints: Vec<FlightPlanWaypoint>,
    /// Optional secondary alternate (`ALTN 2`) waypoints rendered as dashed alternate overlay.
    #[serde(default)]
    pub alternate2_waypoints: Vec<FlightPlanWaypoint>,
    /// Optional 3D approach corridor extrusion payload.
    #[serde(default)]
    pub corridor: Option<CorridorGeoInput>,
    /// Synthetic origin waypoint during Direct-To (draws active magenta leg from PPOS).
    #[serde(default)]
    pub direct_to_origin: Option<FlightPlanWaypoint>,
    /// Optional inbound true intercept course (`[0, 360)`) for Direct-To ray overlay.
    #[serde(default)]
    pub direct_to_intercept_deg: Option<f64>,
    /// Optional active holding pattern rendered as a racetrack polyline.
    #[serde(default)]
    pub active_hold: Option<ActiveHoldPattern>,
    /// Lateral parallel offset in nautical miles (`-20.0..=20.0`; `0.0` disables offset).
    #[serde(default)]
    pub parallel_offset_nm: f64,
}

/// FNV-1a 53-bit stable MapLibre numeric feature ID matching Swift `stableGeoJsonFeatureId`.
#[must_use]
pub fn stable_feature_id(key: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash & 0x001F_FFFF_FFFF_FFFF) | 1
}

/// Builds an RFC 7946 `FeatureCollection` JSON string for the flight plan, preview, and 3D corridor.
#[must_use]
pub fn build_flight_plan_geojson(input: &FlightPlanGeoJsonInput) -> String {
    let mut features: Vec<Value> = Vec::new();
    append_kml_track(&mut features, &input.kml_coords);
    append_route_legs(&mut features, input);
    append_tactical_features(&mut features, input);
    append_route_waypoints(&mut features, input);
    append_time_labels(&mut features, &input.waypoints);
    append_standby_features(
        &mut features,
        &input.standby_waypoints,
        input.body_radius_meters,
    );
    append_alternate_features(
        &mut features,
        &input.alternate1_waypoints,
        1,
        input.body_radius_meters,
    );
    append_alternate_features(
        &mut features,
        &input.alternate2_waypoints,
        2,
        input.body_radius_meters,
    );
    append_preview_features(
        &mut features,
        &input.preview_primary,
        &input.preview_missed,
        &input.preview_points,
    );
    if let Some(leg) = &input.crossing_preview {
        append_crossing_preview(&mut features, leg);
    }
    if let Some(corridor) = &input.corridor {
        append_corridor_features(&mut features, corridor, input.body_radius_meters);
    }
    let fc = json!({
        "type": "FeatureCollection",
        "features": features,
    });
    serde_json::to_string(&fc)
        .unwrap_or_else(|_| "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned())
}

fn append_kml_track(features: &mut Vec<Value>, kml_coords: &[[f64; 2]]) {
    if kml_coords.len() < 2 {
        return;
    }
    features.push(json!({
        "type": "Feature",
        "id": stable_feature_id("kml_track"),
        "properties": { "kind": "kml_track" },
        "geometry": { "type": "LineString", "coordinates": kml_coords },
    }));
}

fn append_route_legs(features: &mut Vec<Value>, input: &FlightPlanGeoJsonInput) {
    let wps = &input.waypoints;
    if wps.len() < 2 {
        return;
    }
    let primary_count = wps.iter().take_while(|w| !w.is_missed_approach).count();
    let max_idx = wps.len().saturating_sub(1);
    let leg_active_idx = if primary_count >= 2 {
        input.active_waypoint_index.max(1).min(primary_count - 1)
    } else {
        input.active_waypoint_index.max(1).min(max_idx)
    };
    let has_dto_origin = input.direct_to_origin.is_some();
    for idx in 1..wps.len() {
        let Some(a) = wps.get(idx - 1) else { continue };
        let Some(b) = wps.get(idx) else { continue };
        let kind = if b.is_missed_approach || a.is_missed_approach {
            "missed_leg"
        } else if idx < leg_active_idx {
            "past_leg"
        } else if idx == leg_active_idx && !has_dto_origin {
            "active_leg"
        } else {
            "planned_leg"
        };
        let coords = leg_coords(a, b, input.body_radius_meters);
        let id_key = format!("leg:{idx}:{}:{}", a.ident, b.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&id_key),
            "properties": { "kind": kind },
            "geometry": { "type": "LineString", "coordinates": coords },
        }));
    }
    if let (Some(origin), Some(target)) = (
        &input.direct_to_origin,
        wps.get(input.active_waypoint_index),
    ) {
        let coords = leg_coords(origin, target, input.body_radius_meters);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&format!("dto_leg:{}", target.ident)),
            "properties": { "kind": "active_leg" },
            "geometry": { "type": "LineString", "coordinates": coords },
        }));
    }
}

fn leg_coords(a: &FlightPlanWaypoint, b: &FlightPlanWaypoint, radius_m: f64) -> Vec<[f64; 2]> {
    let division = LegDivision {
        longest_nm: 15.0,
        min_parts: 1,
        max_parts: 128,
    };
    divide_leg(Sphere::new(radius_m), a.position(), b.position(), division)
        .into_iter()
        .map(LatLon::lon_lat)
        .collect()
}

fn append_tactical_features(features: &mut Vec<Value>, input: &FlightPlanGeoJsonInput) {
    let sphere = Sphere::new(input.body_radius_meters);
    if let (Some(course), Some(target)) = (
        input.direct_to_intercept_deg.filter(|c| c.is_finite()),
        input.waypoints.get(input.active_waypoint_index),
    ) {
        let norm_c = course.rem_euclid(360.0);
        let start = sphere.destination(target.position(), norm_c + 180.0, 25.0 * METRES_PER_NM);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&format!("dto_intercept:{}", target.ident)),
            "properties": { "kind": "direct_to_intercept", "course_true_deg": norm_c },
            "geometry": { "type": "LineString", "coordinates": [start.lon_lat(), target.position().lon_lat()] },
        }));
    }
    if let Some(hold) = &input.active_hold {
        append_hold_pattern(features, hold, sphere);
    }
    if input.parallel_offset_nm.is_finite() && input.parallel_offset_nm.abs() >= 0.05 {
        append_parallel_offset(features, input);
    }
}

fn append_hold_pattern(features: &mut Vec<Value>, hold: &ActiveHoldPattern, sphere: Sphere) {
    if !(hold.latitude_deg.is_finite()
        && hold.longitude_deg.is_finite()
        && hold.inbound_course_true_deg.is_finite()
        && hold.leg_length_nm.is_finite())
    {
        return;
    }
    let inb = hold.inbound_course_true_deg.rem_euclid(360.0);
    let outb = (inb + 180.0).rem_euclid(360.0);
    let sign = if hold.right_turns { 1.0 } else { -1.0 };
    let leg_nm = hold.leg_length_nm.clamp(1.0, 20.0);
    let turn_m = (leg_nm * 0.28).clamp(0.6, 2.5) * METRES_PER_NM;
    let fix = LatLon::new(hold.latitude_deg, hold.longitude_deg);
    let c1 = sphere.destination(fix, inb + sign * 90.0, turn_m);
    let c2 = sphere.destination(c1, outb, leg_nm * METRES_PER_NM);
    let mut coords: Vec<[f64; 2]> = Vec::with_capacity(23);
    for (center, start_brg) in [(c1, inb - sign * 90.0), (c2, inb + sign * 90.0)] {
        for step in 0..=10 {
            let brg = start_brg + sign * (step as f64) * 18.0;
            coords.push(sphere.destination(center, brg, turn_m).lon_lat());
        }
    }
    coords.push(fix.lon_lat());
    features.push(json!({
        "type": "Feature",
        "id": stable_feature_id(&format!("hold:{}", hold.fix_ident)),
        "properties": { "kind": "hold_pattern", "fix_ident": hold.fix_ident, "inbound_course_true_deg": inb, "right_turns": hold.right_turns },
        "geometry": { "type": "LineString", "coordinates": coords },
    }));
}

fn append_parallel_offset(features: &mut Vec<Value>, input: &FlightPlanGeoJsonInput) {
    let offset_nm = input.parallel_offset_nm.clamp(-20.0, 20.0);
    let side = if offset_nm >= 0.0 { 90.0 } else { -90.0 };
    let aside_m = offset_nm.abs() * METRES_PER_NM;
    let sphere = Sphere::new(input.body_radius_meters);
    let primary = input
        .waypoints
        .iter()
        .take_while(|w| !w.is_missed_approach)
        .count();
    for idx in 1..primary {
        let (Some(a), Some(b)) = (input.waypoints.get(idx - 1), input.waypoints.get(idx)) else {
            continue;
        };
        let abeam = a.position().initial_bearing_deg(b.position()) + side;
        let p1 = sphere.destination(a.position(), abeam, aside_m);
        let p2 = sphere.destination(b.position(), abeam, aside_m);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&format!("offset:{idx}:{}:{}", a.ident, b.ident)),
            "properties": { "kind": "parallel_offset", "offset_nm": offset_nm },
            "geometry": { "type": "LineString", "coordinates": [p1.lon_lat(), p2.lon_lat()] },
        }));
    }
}

fn append_route_waypoints(features: &mut Vec<Value>, input: &FlightPlanGeoJsonInput) {
    let wps = &input.waypoints;
    let primary_count = wps.iter().take_while(|w| !w.is_missed_approach).count();
    let clamped_active_idx = if primary_count >= 2 {
        input.active_waypoint_index.max(1).min(primary_count - 1)
    } else {
        input.active_waypoint_index
    };
    for (idx, wp) in wps.iter().enumerate() {
        let is_active = idx == input.active_waypoint_index;
        let seq_state = if wp.is_missed_approach {
            "missed"
        } else if is_active {
            "active"
        } else if primary_count >= 2 && idx.wrapping_add(1) < clamped_active_idx {
            "past"
        } else {
            "upcoming"
        };
        let lat_e6 = (wp.latitude_deg * 1_000_000.0).round() as i64;
        let lon_e6 = (wp.longitude_deg * 1_000_000.0).round() as i64;
        let id_key = format!("wp:{idx}:{}:{lat_e6}:{lon_e6}", wp.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&id_key),
            "properties": {
                "kind": if is_active { "active_waypoint" } else { "waypoint" },
                "seq_state": seq_state,
                "wp_kind": wp.kind,
                "is_fly_over": matches!(wp.turn_type, WaypointTurnType::FlyOver),
                "badge": wp.kind.badge(),
                "ident": wp.ident,
                "label": wp.ident,
            },
            "geometry": {
                "type": "Point",
                "coordinates": [wp.longitude_deg, wp.latitude_deg],
            },
        }));
    }
}

fn append_alternate_features(
    features: &mut Vec<Value>,
    waypoints: &[FlightPlanWaypoint],
    alternate_index: u8,
    body_radius_meters: f64,
) {
    let prefix = format!("alt{alternate_index}");
    for idx in 1..waypoints.len() {
        let Some(a) = waypoints.get(idx - 1) else {
            continue;
        };
        let Some(b) = waypoints.get(idx) else {
            continue;
        };
        let coords = leg_coords(a, b, body_radius_meters);
        let id_key = format!("{prefix}_leg:{idx}:{}:{}", a.ident, b.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&id_key),
            "properties": {
                "kind": "alternate_leg",
                "alternate_index": alternate_index,
            },
            "geometry": { "type": "LineString", "coordinates": coords },
        }));
    }
    for (idx, wp) in waypoints.iter().enumerate() {
        let lat_e6 = (wp.latitude_deg * 1_000_000.0).round() as i64;
        let lon_e6 = (wp.longitude_deg * 1_000_000.0).round() as i64;
        let id_key = format!("{prefix}_wp:{idx}:{}:{lat_e6}:{lon_e6}", wp.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&id_key),
            "properties": {
                "kind": "alternate_waypoint",
                "alternate_index": alternate_index,
                "ident": wp.ident,
                "label": wp.ident,
            },
            "geometry": {
                "type": "Point",
                "coordinates": [wp.longitude_deg, wp.latitude_deg],
            },
        }));
    }
}

fn append_standby_features(
    features: &mut Vec<Value>,
    waypoints: &[FlightPlanWaypoint],
    body_radius_meters: f64,
) {
    for idx in 1..waypoints.len() {
        let Some(a) = waypoints.get(idx - 1) else {
            continue;
        };
        let Some(b) = waypoints.get(idx) else {
            continue;
        };
        let coords = leg_coords(a, b, body_radius_meters);
        let id_key = format!("standby_leg:{idx}:{}:{}", a.ident, b.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&id_key),
            "properties": { "kind": "standby_leg" },
            "geometry": { "type": "LineString", "coordinates": coords },
        }));
    }
    for (idx, wp) in waypoints.iter().enumerate() {
        let lat_e6 = (wp.latitude_deg * 1_000_000.0).round() as i64;
        let lon_e6 = (wp.longitude_deg * 1_000_000.0).round() as i64;
        let id_key = format!("standby_wp:{idx}:{}:{lat_e6}:{lon_e6}", wp.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&id_key),
            "properties": {
                "kind": "standby_waypoint",
                "ident": wp.ident,
                "label": wp.ident,
            },
            "geometry": {
                "type": "Point",
                "coordinates": [wp.longitude_deg, wp.latitude_deg],
            },
        }));
    }
}
