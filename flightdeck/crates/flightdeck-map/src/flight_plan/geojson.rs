//! RFC 7946 `FeatureCollection` builder for flight-plan legs, typed waypoints, KML replay tracks,
//! procedure previews, and 3D approach corridors.

use super::corridor::append_corridor_features;
use super::metrics::great_circle_samples;
use super::models::{FlightPlanWaypoint, WaypointTurnType};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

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
    /// Optional 3D approach corridor extrusion payload.
    #[serde(default)]
    pub corridor: Option<CorridorGeoInput>,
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
    append_route_waypoints(&mut features, input);
    append_preview_features(
        &mut features,
        &input.preview_primary,
        &input.preview_missed,
        &input.preview_points,
    );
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
    for idx in 1..wps.len() {
        let Some(a) = wps.get(idx - 1) else { continue };
        let Some(b) = wps.get(idx) else { continue };
        let kind = if b.is_missed_approach || a.is_missed_approach {
            "missed_leg"
        } else if idx < leg_active_idx {
            "past_leg"
        } else if idx == leg_active_idx {
            "active_leg"
        } else {
            "planned_leg"
        };
        let coords: Vec<[f64; 2]> = great_circle_samples(
            a.latitude_deg,
            a.longitude_deg,
            b.latitude_deg,
            b.longitude_deg,
            input.body_radius_meters,
            15.0,
            1,
            128,
        )
        .into_iter()
        .map(|[lat, lon]| [lon, lat])
        .collect();
        let id_key = format!("leg:{idx}:{}:{}", a.ident, b.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&id_key),
            "properties": { "kind": kind },
            "geometry": { "type": "LineString", "coordinates": coords },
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

fn append_preview_features(
    features: &mut Vec<Value>,
    primary: &[FlightPlanWaypoint],
    missed: &[FlightPlanWaypoint],
    points: &[FlightPlanWaypoint],
) {
    for idx in 1..primary.len() {
        let Some(a) = primary.get(idx - 1) else {
            continue;
        };
        let Some(b) = primary.get(idx) else { continue };
        let key = format!("preview_leg:{idx}:{}:{}", a.ident, b.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&key),
            "properties": { "kind": "preview_leg" },
            "geometry": {
                "type": "LineString",
                "coordinates": [[a.longitude_deg, a.latitude_deg], [b.longitude_deg, b.latitude_deg]],
            },
        }));
    }
    if !missed.is_empty() {
        let mut chain: Vec<&FlightPlanWaypoint> = Vec::with_capacity(missed.len().wrapping_add(1));
        if let Some(last_p) = primary.last() {
            chain.push(last_p);
        }
        chain.extend(missed.iter());
        for idx in 1..chain.len() {
            let Some(a) = chain.get(idx - 1) else {
                continue;
            };
            let Some(b) = chain.get(idx) else { continue };
            let key = format!("preview_missed:{idx}:{}:{}", a.ident, b.ident);
            features.push(json!({
                "type": "Feature",
                "id": stable_feature_id(&key),
                "properties": { "kind": "preview_missed_leg" },
                "geometry": {
                    "type": "LineString",
                    "coordinates": [[a.longitude_deg, a.latitude_deg], [b.longitude_deg, b.latitude_deg]],
                },
            }));
        }
    }
    for (idx, wp) in points.iter().enumerate() {
        let key = format!("preview_wp:{idx}:{}", wp.ident);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&key),
            "properties": {
                "kind": "preview_waypoint",
                "ident": wp.ident,
                "label": wp.ident,
                "is_missed": wp.is_missed_approach,
            },
            "geometry": {
                "type": "Point",
                "coordinates": [wp.longitude_deg, wp.latitude_deg],
            },
        }));
    }
}
