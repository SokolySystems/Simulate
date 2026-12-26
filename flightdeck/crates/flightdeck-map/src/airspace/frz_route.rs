//! Where a route meets the Washington, DC Flight Restricted Zone.
//!
//! Legs and edges of the zone are great circles, and the zone is only checked in plan view.

#[cfg(test)]
mod tests;

use great_circle::{Arc, LatLon, Sphere};
use world_core::GeodeticPosition;

use super::fir_adiz::frz_polygons;
use super::query::geom::point_in_polygons;

/// What a route has to do with the zone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrzContact {
    /// The first point is inside.
    pub starts_inside: bool,
    /// The last point is inside.
    pub ends_inside: bool,
    /// Distance along the route between the part inside and the nearer end of the route, in
    /// nautical miles. `None` when all of the route is outside.
    pub nm_from_end: Option<f64>,
}

/// Whether the zone contains `point`.
#[must_use]
pub fn frz_contains(point: LatLon) -> bool {
    point_in_polygons(frz_polygons(), point.lat_deg, point.lon_deg)
}

/// Follows `route` from point to point and finds the parts inside the zone.
#[must_use]
pub fn frz_contact(route: &[LatLon]) -> FrzContact {
    let edges: Vec<Arc> = zone_edges().collect();
    let mut inside_at = Vec::new();
    let mut flown = 0.0;
    for (index, point) in route.iter().enumerate() {
        if frz_contains(*point) {
            inside_at.push(flown);
        }
        let Some(leg) = route
            .get(index.wrapping_add(1))
            .map(|next| Arc::between(*point, *next))
        else {
            continue;
        };
        inside_at.extend(
            edges
                .iter()
                .filter_map(|edge| leg.crossing_rad(edge))
                .map(|at| flown + at),
        );
        flown += leg.length_rad();
    }
    FrzContact {
        starts_inside: route.first().is_some_and(|point| frz_contains(*point)),
        ends_inside: route.last().is_some_and(|point| frz_contains(*point)),
        nm_from_end: inside_at
            .into_iter()
            .map(|at| at.min(flown - at).max(0.0))
            .reduce(f64::min)
            .map(|angle_rad| Sphere::EARTH.nautical_miles(angle_rad)),
    }
}

/// Distance between the zone and the nearest part of `route`, in nautical miles. `None` for a route
/// without points.
#[must_use]
pub fn nm_to_frz(route: &[LatLon]) -> Option<f64> {
    if frz_contact(route).nm_from_end.is_some() {
        return Some(0.0);
    }
    let corners: Vec<LatLon> = frz_polygons()
        .iter()
        .flat_map(|polygon| polygon.exterior.iter().map(position))
        .collect();
    let legs = route
        .iter()
        .zip(route.iter().skip(1).chain(route.last()))
        .map(|(from, to)| Arc::between(*from, *to));
    legs.flat_map(|leg| {
        corners
            .iter()
            .map(move |corner| leg.nearest(*corner).away_rad)
            .collect::<Vec<_>>()
    })
    .reduce(f64::min)
    .map(|angle_rad| Sphere::EARTH.nautical_miles(angle_rad))
}

fn zone_edges() -> impl Iterator<Item = Arc> {
    frz_polygons().iter().flat_map(|polygon| {
        let ring = &polygon.exterior;
        ring.iter()
            .zip(ring.iter().skip(1).chain(ring.first()))
            .map(|(from, to)| Arc::between(position(from), position(to)))
    })
}

fn position(point: &GeodeticPosition) -> LatLon {
    LatLon::new(point.latitude_deg, point.longitude_deg)
}
