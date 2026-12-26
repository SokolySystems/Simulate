//! Follows the airways and the procedures that words name.

use crate::cifp::RouteProcedureRequest;
use crate::flight_plan::FlightPlanWaypoint;
use crate::navdata::search::RoutePointSearch;

use super::{Reader, Vectors, WordParts};

/// An airway fix and a published point this close together are the same.
const SAME_FIX_M: f64 = 5_000.0;

impl Reader<'_> {
    /// Follows the airways from `place` on to the point after them.
    ///
    /// Returns `None` when the word is no airway here. An airport can have the name of an airway that
    /// is somewhere else.
    pub(super) fn follow_airways(&mut self, place: usize, first: &str) -> Option<usize> {
        let procedures = self.sources.procedures?;
        let entry = self.route.last()?.ident.clone();
        let airways: Vec<String> = (place..self.words.len())
            .map_while(|at| self.parts_at(at))
            .take_while(|parts| {
                parts.is_only_name() && procedures.lookup_airway(&parts.name).is_some()
            })
            .map(|parts| parts.name)
            .collect();
        if airways.is_empty() {
            return None;
        }
        let end = place.saturating_add(airways.len());
        let exit = if end < self.words.len() {
            self.parts_at(end)
                .filter(|parts| parts.instruction.is_none())
        } else {
            // A route without an aerodrome at its end has its last point in the field for one.
            let destination = self.destination.as_deref();
            destination
                .filter(|_| self.is_text)
                .and_then(WordParts::read)
        };
        let is_apart = self.is_text && self.is_after_unread_word();
        if let Some(exit) = exit.as_ref().filter(|_| !is_apart) {
            let names: Vec<&str> = airways.iter().map(String::as_str).collect();
            if let Some(points) = procedures.follow_airways(&names, &entry, &exit.name) {
                self.add_airway_points(points, exit);
                return Some(airways.len().wrapping_add(1));
            }
        }
        let passes = |ident: &str| procedures.airway_passes(first, ident);
        let is_meant = airways.len() > 1
            || passes(&entry)
            || exit.as_ref().is_some_and(|exit| passes(&exit.name));
        if !is_meant {
            return None;
        }
        for at in 0..airways.len() {
            self.leave(place.saturating_add(at));
        }
        Some(airways.len())
    }

    fn add_airway_points(&mut self, points: Vec<FlightPlanWaypoint>, exit: &WordParts) {
        let airway_of = |point: &FlightPlanWaypoint| {
            let leg = point.airway_leg.as_ref();
            leg.map(|leg| leg.airway.clone()).unwrap_or_default()
        };
        for part in points.chunk_by(|a, b| airway_of(a) == airway_of(b)) {
            if let Some(end) = part.last() {
                let (airway, count) = (airway_of(end), part.len());
                let fixes = if count == 1 { "fix" } else { "fixes" };
                self.followed
                    .push(format!("{airway} ({count} {fixes} → {})", end.ident));
            }
        }
        self.leave_vectors();
        self.pending.clear();
        for point in points {
            let point = self.with_published_name(point);
            self.push(point);
        }
        if let Some(end) = self.route.last_mut() {
            exit.change(end);
        }
    }

    /// Follows the departure or the arrival that a word names.
    pub(super) fn follow_procedure(&mut self, place: usize, name: &str) -> Option<usize> {
        let next = self.words.iter().skip(place.wrapping_add(1));
        let followed = self
            .sources
            .procedures?
            .follow_route_procedure(&RouteProcedureRequest {
                waypoints: self.route.clone(),
                word: name.to_owned(),
                next_words: next.map(|word| word.text.clone()).collect(),
                departure: self.departure.clone(),
                destination: self.destination.clone(),
            })?;
        let ids = |route: &[FlightPlanWaypoint]| -> Vec<String> {
            route.iter().map(|point| point.id.clone()).collect()
        };
        // In a flight plan the name stands where the procedure is flown. One that would change the
        // route before it is out of place.
        if self.is_text && !ids(&followed.waypoints).starts_with(&ids(&self.route)) {
            return None;
        }
        self.leave_vectors();
        self.pending.clear();
        self.vectors = followed.next_point_tag.map(|badge| Vectors {
            word: name.to_owned(),
            badge,
            has_points: followed.waypoints.len() > self.route.len(),
        });
        self.route = followed.waypoints;
        self.ids.name_new_points(&mut self.route);
        self.followed.push(followed.title);
        self.missing_points.extend(followed.missing_points_note);
        let last_word = place.saturating_add(followed.words_used);
        if followed.words_used > 0
            && let Some(end) = self.parts_at(last_word)
            && let Some(point) = self.route.last_mut()
        {
            end.change(point);
        }
        Some(followed.words_used.wrapping_add(1))
    }

    /// An airway fix with the kind and the name it is published with.
    fn with_published_name(&self, mut fix: FlightPlanWaypoint) -> FlightPlanWaypoint {
        let search = RoutePointSearch {
            is_exact: true,
            user_points: &[],
            ..self.search
        };
        let planet = &self.sources.planet;
        let near = (fix.latitude_deg, fix.longitude_deg);
        let published = self
            .sources
            .navdata
            .route_point(planet, &fix.ident, Some(near), &search)
            .filter(|found| {
                planet.sphere().distance_m(fix.position(), found.position()) <= SAME_FIX_M
            });
        if let Some(published) = published {
            fix.kind = published.kind;
            fix.name = published.name;
            if fix.region.is_empty() {
                fix.region = published.region;
            }
        }
        fix
    }
}
