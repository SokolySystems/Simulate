//! Reads route text into the points of a route.
//!
//! Text comes from a pilot who types it, or from a flight plan. A pilot is helped along: an airline
//! code finds its airport, and words that cannot be read yet stay in the field. The text of a flight
//! plan is what somebody has filed or cleared. Only published designators count there. In a route of
//! its own, whoever wrote it, every word without a point keeps its place.

mod ends;
mod point_ids;
mod reader;
mod word_parts;

use crate::cifp::{CifpDatabase, RouteProcedureRequest};
use crate::flight_plan::{FlightPlanWaypoint, RouteTextSource, UnreadRouteText, WaypointKind};
use crate::navdata::NavdataStore;
use crate::navdata::search::UserPoint;
use flightdeck_ownship::planet::PlanetaryReference;
use icao_fpl::exchange::ExchangeWaypoint;
use serde::{Deserialize, Serialize};

pub use point_ids::PointIds;
use reader::Reader;

/// Two points with one name and this little between them are the same.
const SAME_POINT_M: f64 = 926.0;

/// Route text with what it takes to read it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteReadRequest {
    /// The text.
    pub text: RouteText,
    /// A UUID of the caller, from which the new points get theirs.
    pub point_ids: PointIds,
    /// Points that the pilot has saved on this body.
    #[serde(default)]
    pub user_points: Vec<UserPoint>,
    /// Latitude and longitude in degrees that the first point is likely to be near to.
    #[serde(default)]
    pub near: Option<(f64, f64)>,
    /// Whether airports, navaids and fixes may be looked up.
    pub can_use_navdata: bool,
    /// Unix time that the navigation data has to be valid at.
    pub now_utc_s: f64,
}

/// Where route text comes from.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "source"
)]
pub enum RouteText {
    /// Words that a pilot typed into a route.
    Typed {
        /// The words.
        words: Vec<String>,
        /// The route they go into.
        route: Vec<FlightPlanWaypoint>,
        /// How many points of the route stand before them.
        place: usize,
        /// Departure of the flight, when the route may not have it.
        #[serde(default)]
        departure: Option<String>,
    },
    /// A point that a pilot picked from a list, with words typed before it that may lead to it.
    Picked {
        /// The point.
        point: Box<FlightPlanWaypoint>,
        /// The words before it.
        words: Vec<String>,
        /// The route they go into.
        route: Vec<FlightPlanWaypoint>,
        /// How many points of the route stand before them.
        place: usize,
    },
    /// The fields of a flight plan that hold its route.
    FlightPlan {
        /// Departure aerodrome.
        #[serde(default)]
        departure: Option<String>,
        /// The route between them.
        route: String,
        /// Destination aerodrome.
        #[serde(default)]
        destination: Option<String>,
    },
    /// A route in one piece, with its aerodromes at the ends if it has them.
    Pasted {
        /// The words.
        words: Vec<String>,
    },
    /// A whole route that a pilot types, with its aerodromes at the ends if it has them.
    Whole {
        /// The words.
        words: Vec<String>,
    },
    /// The points that a file lists.
    Listed {
        /// The points.
        points: Vec<ExchangeWaypoint>,
    },
}

/// What route text says.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteReading {
    /// The whole route.
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// Parts of a text of its own that no point stands for, in their place.
    pub unread: UnreadRouteText,
    /// Words that the pilot has to look at.
    pub unresolved: Vec<String>,
    /// Which airways and procedures were followed, if any were.
    pub note: Option<String>,
    /// Which points of the followed procedures have no position and so are not in the route, in
    /// words. A panel that gets this route would fly past them without a word.
    pub missing_points_note: Option<String>,
}

/// The data that words are looked up in.
#[derive(Clone, Copy, Debug)]
pub struct RouteSources<'a> {
    /// Airports, navaids and fixes.
    pub navdata: &'a NavdataStore,
    /// Airways and procedures, when they are current.
    pub procedures: Option<&'a CifpDatabase>,
    /// The body of the flight.
    pub planet: PlanetaryReference,
}

impl RouteSources<'_> {
    /// Reads route text.
    #[must_use]
    pub fn read(self, request: &RouteReadRequest) -> RouteReading {
        match &request.text {
            RouteText::Typed {
                words,
                route,
                place,
                departure,
            } => self.read_typed(request, words, route, *place, departure.as_deref()),
            RouteText::Picked {
                point,
                words,
                route,
                place,
            } => self.read_picked(request, point, words, route, *place),
            RouteText::FlightPlan {
                departure,
                route,
                destination,
            } => Reader::of_plan(self, request).read_plan(
                route,
                departure.as_deref(),
                destination.as_deref(),
            ),
            RouteText::Pasted { words } => {
                Reader::of_plan(self, request).read_whole(words, RouteTextSource::FlightPlan)
            }
            RouteText::Whole { words } => {
                Reader::of_route(self, request).read_whole(words, RouteTextSource::Typed)
            }
            RouteText::Listed { points } => Reader::of_route(self, request).read_listed(points),
        }
    }

    /// Reads words into the route at their place. A departure or an arrival that is typed alone goes to
    /// its own airport, wherever the cursor is.
    fn read_typed(
        self,
        request: &RouteReadRequest,
        words: &[String],
        route: &[FlightPlanWaypoint],
        place: usize,
        departure: Option<&str>,
    ) -> RouteReading {
        let (before, rest) = route.split_at_checked(place).unwrap_or((route, &[]));
        if let [word] = words
            && !rest.is_empty()
            && let Some(reading) = self.read_procedure(request, word, route, departure)
        {
            return reading;
        }
        let destination = rest.iter().rfind(|w| w.kind == WaypointKind::Airport);
        let mut reading = Reader::of_typing(self, request, before)
            .toward(departure, destination.map(|w| w.ident.as_str()))
            .read_typed(words);
        let mut rest = rest.to_vec();
        if reading.waypoints.len() > before.len() {
            meet(&mut reading.waypoints, &mut rest);
        }
        reading.waypoints.extend(rest);
        reading
    }

    fn read_procedure(
        self,
        request: &RouteReadRequest,
        word: &str,
        route: &[FlightPlanWaypoint],
        departure: Option<&str>,
    ) -> Option<RouteReading> {
        let followed = self
            .procedures?
            .follow_route_procedure(&RouteProcedureRequest {
                waypoints: route.to_vec(),
                word: word.to_owned(),
                next_words: Vec::new(),
                departure: departure.map(str::to_owned),
                destination: None,
            })?;
        let mut waypoints = followed.waypoints;
        request.point_ids.clone().name_new_points(&mut waypoints);
        Some(RouteReading {
            waypoints,
            note: Some(format!("Expanded {}", followed.title)),
            missing_points_note: followed.missing_points_note,
            ..RouteReading::default()
        })
    }

    /// Puts the picked point into the route, along the words before it if they lead there. Words that
    /// do not are returned, and the point stands alone.
    fn read_picked(
        self,
        request: &RouteReadRequest,
        point: &FlightPlanWaypoint,
        words: &[String],
        route: &[FlightPlanWaypoint],
        place: usize,
    ) -> RouteReading {
        // Other points can have the same name, and the picked one counts.
        let is_picked = |other: &FlightPlanWaypoint| {
            other.ident == point.ident
                && self
                    .planet
                    .sphere()
                    .distance_m(point.position(), other.position())
                    < SAME_POINT_M
        };
        let count = |route: &[FlightPlanWaypoint]| route.iter().filter(|w| is_picked(w)).count();
        if !words.is_empty() {
            let mut all = words.to_vec();
            all.push(point.ident.clone());
            let mut reading = self.read_typed(request, &all, route, place, None);
            if reading.unresolved.is_empty() && count(&reading.waypoints) > count(route) {
                if point.altitude_constraint.is_assigned()
                    && let Some(end) = reading.waypoints.iter_mut().rfind(|w| is_picked(w))
                {
                    end.altitude_constraint = point.altitude_constraint;
                    end.altitude_constraint_tag
                        .clone_from(&point.altitude_constraint_tag);
                }
                return reading;
            }
        }
        let mut waypoints = route.to_vec();
        waypoints.insert(place.min(route.len()), point.clone());
        RouteReading {
            waypoints,
            unresolved: words.to_vec(),
            ..RouteReading::default()
        }
    }
}

/// Lets the new points end at the first point of `rest` when they lead there, so that the route does
/// not fly to it twice.
fn meet(new: &mut Vec<FlightPlanWaypoint>, rest: &mut [FlightPlanWaypoint]) {
    if let Some(next) = rest.first_mut()
        && let Some(end) = new.pop_if(|end| end.ident == next.ident)
        && next.airway_leg.is_none()
        && next.airway_or_procedure_tag.is_empty()
    {
        next.airway_leg = end.airway_leg;
        next.airway_or_procedure_tag = end.airway_or_procedure_tag;
        next.joins_procedure = end.joins_procedure;
    }
}

#[cfg(test)]
mod tests;
