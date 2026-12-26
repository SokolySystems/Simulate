//! Measures the route of a plan against the DC FRZ, with the points that the app resolved.
//!
//! The rules live in [`icao_fpl::policy::dc_frz`] and the outline in [`flightdeck_map`]. Neither
//! knows the other, and neither can look up the points of a route.

use flightdeck_map::airspace::frz_route::{frz_contact, frz_contains, nm_to_frz};
use great_circle::LatLon;
use icao_fpl::{
    AerodromeLocation, DcFrzRoute, FaaFssPolicy, FilingCommand, FplError, IcaoFlightPlan,
};
use serde::Deserialize;

/// A point that is not known is taken to be no farther than this from the points that are.
const GAP_REACH_NM: f64 = 250.0;

/// Points of the active route of a plan, and the plan fields that they were resolved from.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RouteGeometry {
    departure: Option<String>,
    route_raw: String,
    destination: Option<String>,
    points: Vec<GeometryPoint>,
    alternates: Vec<GeometryPoint>,
    /// Words of the route that name no known point.
    unresolved: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeometryPoint {
    ident: String,
    lat_deg: f64,
    lon_deg: f64,
    is_missed_approach: bool,
}

impl GeometryPoint {
    fn position(&self) -> LatLon {
        LatLon::new(self.lat_deg, self.lon_deg)
    }

    fn is(&self, place: Option<&AerodromeLocation>) -> bool {
        place.is_some_and(|place| self.ident.eq_ignore_ascii_case(place.as_str()))
    }
}

impl RouteGeometry {
    /// Measures `plan`, or returns `None` when these are the points of another plan.
    pub(crate) fn measure(&self, plan: &IcaoFlightPlan) -> Option<DcFrzRoute> {
        let same_end = |name: &Option<String>, place: &Option<AerodromeLocation>| {
            name.as_deref() == place.as_ref().map(AerodromeLocation::as_str)
        };
        let is_of_plan = same_end(&self.departure, &plan.departure)
            && same_end(&self.destination, &plan.destination)
            && self.route_raw.trim() == plan.route_raw.trim();
        is_of_plan.then(|| self.route_of(plan))
    }

    fn route_of(&self, plan: &IcaoFlightPlan) -> DcFrzRoute {
        let flown: Vec<&GeometryPoint> = self
            .points
            .iter()
            .filter(|point| !point.is_missed_approach)
            .collect();
        let positions: Vec<LatLon> = flown.iter().map(|point| point.position()).collect();
        let has_place = |place: &Option<AerodromeLocation>| {
            !matches!(
                place,
                Some(AerodromeLocation::Zzzz | AerodromeLocation::Afil)
            )
        };
        let named_ends = usize::from(plan.departure.is_some())
            .saturating_add(usize::from(plan.destination.is_some()));
        let complete = self.unresolved.is_empty()
            && flown.len() >= named_ends
            && has_place(&plan.departure)
            && has_place(&plan.destination);
        let is_end = |point: Option<&&GeometryPoint>, place: &Option<AerodromeLocation>| {
            place.is_some() && point.is_some_and(|point| complete || point.is(place.as_ref()))
        };
        let contact = frz_contact(&positions);
        // A leg over a gap is not flown, but a point is.
        let enters = complete || positions.iter().any(|point| frz_contains(*point));
        DcFrzRoute {
            departs_inside: contact.starts_inside && is_end(flown.first(), &plan.departure),
            arrives_inside: contact.ends_inside && is_end(flown.last(), &plan.destination),
            alternate_inside: self.alternates.iter().any(|point| {
                (point.is(plan.alternate_1.as_ref()) || point.is(plan.alternate_2.as_ref()))
                    && frz_contains(point.position())
            }),
            crossing_nm_from_end: contact.nm_from_end.filter(|_| enters).map(whole_miles),
            incomplete: !complete && nm_to_frz(&positions).is_none_or(|nm| nm < GAP_REACH_NM),
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the range of u32"
)]
fn whole_miles(nm: f64) -> u32 {
    nm.clamp(0.0, f64::from(u32::MAX)) as u32
}

/// The rules for a command that goes to Flight Service. A plan that would be filed, amended or
/// activated has to come with its route.
pub(crate) fn policy_for(
    command: &FilingCommand,
    geometry: Option<&RouteGeometry>,
) -> Result<FaaFssPolicy, FplError> {
    let measured = geometry.and_then(|geometry| geometry.measure(command.plan()));
    let needs_route = matches!(
        command,
        FilingCommand::File { .. } | FilingCommand::Amend { .. } | FilingCommand::Activate { .. }
    );
    match measured {
        Some(dc_frz) => Ok(FaaFssPolicy { dc_frz }),
        None if needs_route => Err(FplError::TransitionRefused(
            "The route could not be checked against the DC Flight Restricted Zone.".to_owned(),
        )),
        None => Ok(FaaFssPolicy::default()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
