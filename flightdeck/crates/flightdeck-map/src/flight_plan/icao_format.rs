//! Writes a route as Field 15 of an ICAO flight plan.
//!
//! What is written reads back as the same route: an airway is named only where it leads from one
//! point to the next, every point where something changes is named, and the parts that have no point
//! stand where they stood.

mod writer;

use great_circle::LatLon;
use serde::{Deserialize, Serialize};

use crate::coords::normalize_longitude_deg;

use super::models::{FlightPlanWaypoint, LoadedProcedureSelection, UnreadRouteText, WaypointKind};
use writer::RouteWriter;

/// Formatted ICAO departure, destination, and Field 15 route string.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormattedIcaoRoute {
    /// Departure, or `None` when the route does not start with one.
    pub departure: Option<String>,
    /// Destination, or `None` when the route does not end with one.
    pub destination: Option<String>,
    /// The route between them (`DCT` when there is nothing between them).
    pub route_raw: String,
}

/// Writes the points of a route, its procedures, and the parts without a point as ICAO text.
#[must_use]
pub fn format_icao_route(
    waypoints: &[FlightPlanWaypoint],
    dep_proc: Option<&LoadedProcedureSelection>,
    arr_proc: Option<&LoadedProcedureSelection>,
    unread: &UnreadRouteText,
) -> FormattedIcaoRoute {
    let points: Vec<&FlightPlanWaypoint> = waypoints
        .iter()
        .filter(|wp| !wp.is_missed_approach)
        .collect();
    let starts_at_point = unread.departure.is_none() && unread.words_after(None).next().is_none();
    let last_id = points.last().map(|wp| wp.id.as_str());
    let ends_at_point = unread.destination.is_none()
        && points.len() > usize::from(starts_at_point)
        && unread.words_after(last_id).next().is_none();
    let departure = if starts_at_point {
        points.first().map(|wp| icao_point_text(wp))
    } else {
        unread.departure.clone()
    };
    let destination = if ends_at_point {
        points.last().map(|wp| icao_point_text(wp))
    } else {
        unread.destination.clone()
    };
    let writer = RouteWriter::new(&points, unread, dep_proc, arr_proc);
    let words = writer.write(starts_at_point, ends_at_point);
    FormattedIcaoRoute {
        departure,
        destination,
        route_raw: if words.is_empty() {
            "DCT".to_owned()
        } else {
            words.join(" ")
        },
    }
}

/// Writes one waypoint as Field 15 names it, without its speed and level.
#[must_use]
pub fn icao_point_text(wp: &FlightPlanWaypoint) -> String {
    if let Some(def) = wp
        .icao_definition
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return def.to_owned();
    }
    if wp.kind == WaypointKind::Coordinate {
        return format_icao_coordinate(wp.latitude_deg, wp.longitude_deg);
    }
    wp.ident.trim().to_owned()
}

/// Writes a position for Field 15 so that it differs from the text of its neighbours.
///
/// Field 15 has whole minutes only. Two points a mile apart can round to the same text, which
/// reads as one point; the next closest minute keeps them apart.
pub(super) fn distinct_icao_coordinate(
    lat_deg: f64,
    lon_deg: f64,
    neighbours: &[&FlightPlanWaypoint],
) -> String {
    let taken: Vec<String> = neighbours.iter().map(|w| icao_point_text(w)).collect();
    let exact = LatLon::new(lat_deg, lon_deg);
    let mut cells: Vec<(f64, String)> = Vec::new();
    for lat_step in [0.0, -1.0, 1.0] {
        for lon_step in [0.0, -1.0, 1.0] {
            let lat = (((lat_deg * 60.0).round() + lat_step) / 60.0).clamp(-90.0, 90.0);
            let lon = ((lon_deg * 60.0).round() + lon_step) / 60.0;
            let miss = exact.central_angle_rad(LatLon::new(lat, lon));
            cells.push((
                miss,
                format_icao_coordinate(lat, normalize_longitude_deg(lon)),
            ));
        }
    }
    cells.sort_by(|a, b| a.0.total_cmp(&b.0));
    cells
        .into_iter()
        .map(|(_, text)| text)
        .find(|text| !taken.contains(text))
        .unwrap_or_else(|| format_icao_coordinate(lat_deg, lon_deg))
}

/// Writes a position as Field 15 does, in whole minutes: `DDMM[N|S]DDDMM[E|W]`.
#[must_use]
pub fn format_icao_coordinate(lat_deg: f64, lon_deg: f64) -> String {
    let lat_clamped = lat_deg.clamp(-90.0, 90.0);
    let lon_clamped = lon_deg.clamp(-180.0, 180.0);
    let lat_h = if lat_clamped < 0.0 { 'S' } else { 'N' };
    let lon_h = if lon_clamped < 0.0 { 'W' } else { 'E' };
    let lat_total_min = (lat_clamped.abs() * 60.0).round() as u32;
    let lon_total_min = (lon_clamped.abs() * 60.0).round() as u32;
    let lat_d = lat_total_min / 60;
    let lat_m = lat_total_min % 60;
    let lon_d = lon_total_min / 60;
    let lon_m = lon_total_min % 60;
    format!("{lat_d:02}{lat_m:02}{lat_h}{lon_d:03}{lon_m:02}{lon_h}")
}
