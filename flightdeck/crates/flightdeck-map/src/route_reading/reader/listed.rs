//! Reads the points that a file lists, such as a Garmin flight plan or a GPX route.

use crate::flight_plan::{
    FlightPlanWaypoint, RouteTextSource, WaypointKind, WaypointTurnDirection, WaypointTurnType,
    parse_altitude_constraint, read_route_words,
};
use crate::navdata::search::RoutePointSearch;
use great_circle::{LatLon, METRES_PER_NM};
use icao_fpl::exchange::{CommentMetadata, ExchangeWaypoint, parse_comment_metadata};

use super::super::RouteReading;
use super::Reader;

/// The position of an airport can be any place on it, and older files are less exact.
const SAME_AIRPORT_M: f64 = 15.0 * METRES_PER_NM;
/// A published point farther away from the listed one only has the same name.
const SAME_POINT_M: f64 = 9.0 * METRES_PER_NM;

impl Reader<'_> {
    /// Reads the points in their order. One without a position and without a known name keeps its
    /// place as an unread word.
    pub(in super::super) fn read_listed(mut self, points: &[ExchangeWaypoint]) -> RouteReading {
        let named: Vec<(String, &ExchangeWaypoint)> = points
            .iter()
            .map(|listed| (listed.identifier.trim().to_ascii_uppercase(), listed))
            .filter(|(name, _)| !name.is_empty())
            .collect();
        let last = named.len().saturating_sub(1);
        for (place, (name, listed)) in named.into_iter().enumerate() {
            match self.listed_point(&name, listed) {
                Some(point) => self.push(point),
                None if is_airport(listed) && place == 0 => self.unread.departure = Some(name),
                None if is_airport(listed) && place == last => {
                    self.unread.destination = Some(name);
                }
                None => self.leave_text(name),
            }
        }
        RouteReading {
            unresolved: self.unread.unresolved(),
            ..self.finish()
        }
    }

    fn listed_point(&self, name: &str, listed: &ExchangeWaypoint) -> Option<FlightPlanWaypoint> {
        let comment = parse_comment_metadata(&listed.comment);
        let mut point = match position(listed) {
            Some(position) => self
                .published_at(name, position, is_airport(listed))
                .unwrap_or_else(|| point_of_file(name, listed, position, &comment)),
            None => self.published_as(name)?,
        };
        if let Some(altitude) = comment
            .altitude_raw
            .as_deref()
            .and_then(parse_altitude_constraint)
        {
            point.altitude_constraint = altitude;
            point.altitude_constraint_tag = altitude.concise_label();
        }
        match comment.turn_type.as_deref() {
            Some("fly_over") => point.turn_type = WaypointTurnType::FlyOver,
            Some("fly_by") => point.turn_type = WaypointTurnType::FlyBy,
            _ => {}
        }
        match comment.turn_direction.as_deref() {
            Some("left") => point.turn_direction = WaypointTurnDirection::Left,
            Some("right") => point.turn_direction = WaypointTurnDirection::Right,
            _ => {}
        }
        Some(point)
    }

    /// The point of that name, when a flight plan can have it.
    fn published_as(&self, name: &str) -> Option<FlightPlanWaypoint> {
        let words = read_route_words(&[name.to_owned()], RouteTextSource::FlightPlan);
        match words.as_slice() {
            [word] if !word.is_refused => self.point(&word.text),
            _ => None,
        }
    }

    /// The published or saved point of that name which is at `position`.
    fn published_at(
        &self,
        name: &str,
        position: (f64, f64),
        is_airport: bool,
    ) -> Option<FlightPlanWaypoint> {
        let is_here = |found: &FlightPlanWaypoint| {
            let apart_m = self
                .sources
                .planet
                .sphere()
                .distance_m(LatLon::new(position.0, position.1), found.position());
            if is_airport {
                found.kind == WaypointKind::Airport && apart_m <= SAME_AIRPORT_M
            } else {
                apart_m <= SAME_POINT_M
            }
        };
        // A navaid can have the code of its airport, which then has a `K` in front.
        let with_k = (is_airport && name.len() == 3).then(|| format!("K{name}"));
        [Some(name), with_k.as_deref()]
            .into_iter()
            .flatten()
            .flat_map(|name| [true, false].map(|is_exact| (name, is_exact)))
            .find_map(|(name, is_exact)| {
                let search = RoutePointSearch {
                    is_exact,
                    ..self.search
                };
                self.sources
                    .navdata
                    .route_point(&self.sources.planet, name, Some(position), &search)
                    .filter(is_here)
            })
    }
}

/// A point that only the file knows.
fn point_of_file(
    name: &str,
    listed: &ExchangeWaypoint,
    (latitude_deg, longitude_deg): (f64, f64),
    comment: &CommentMetadata,
) -> FlightPlanWaypoint {
    FlightPlanWaypoint {
        point_key: format!("fpl:{name}:{latitude_deg:.4},{longitude_deg:.4}"),
        ident: name.to_owned(),
        kind: match listed.garmin_type.trim().to_ascii_uppercase().as_str() {
            "VOR" => WaypointKind::Vor,
            "NDB" => WaypointKind::Ndb,
            "INT" | "FIX" => WaypointKind::Fix,
            "INT-VRP" | "VRP" => WaypointKind::VfrWaypoint,
            _ => WaypointKind::Coordinate,
        },
        name: if comment.clean_name.is_empty() {
            "Imported waypoint".to_owned()
        } else {
            comment.clean_name.clone()
        },
        region: listed.country_code.clone(),
        latitude_deg,
        longitude_deg,
        altitude_datum_m: listed.elevation_m,
        ..FlightPlanWaypoint::default()
    }
}

fn is_airport(listed: &ExchangeWaypoint) -> bool {
    listed.garmin_type.trim().eq_ignore_ascii_case("AIRPORT")
}

fn position(listed: &ExchangeWaypoint) -> Option<(f64, f64)> {
    listed
        .latitude_deg
        .zip(listed.longitude_deg)
        .filter(|(latitude, longitude)| latitude.is_finite() && longitude.is_finite())
}
