//! Puts the inbound point of a bearing crossing into the route, as one edit.

use great_circle::{LatLon, Sphere};
use serde::{Deserialize, Serialize};

use super::icao_format::distinct_icao_coordinate;
use super::models::{
    FlightPlanState, FlightPlanWaypoint, WaypointAltitudeConstraint, WaypointKind,
    WaypointTurnDirection, WaypointTurnType,
};
use super::mutations::is_same_point;
use super::reconcile::apply_replaced_waypoints;
use crate::cross_bearing::{
    BearingReference, CrossBearingLeg, CrossBearingRequest, cross_bearing_leg, inbound_ident_prefix,
};
use crate::route_editor::optimal_insertion_index;

/// How to cross a point on a bearing, and where the edit goes in the route.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossPointEdit {
    /// Point to cross. Its `id` selects the visit when the route returns to the point.
    pub target: FlightPlanWaypoint,
    /// UUID for the inbound point.
    pub inbound_id: String,
    /// Course over the point in degrees from `reference`.
    pub bearing_deg: f64,
    /// The north `bearing_deg` is measured from.
    pub reference: BearingReference,
    /// Length of the inbound leg in nautical miles.
    pub leg_length_nm: f64,
    /// Whether the route is on the Earth.
    pub is_earth: bool,
    /// True to fly to the inbound point from the present position now.
    #[serde(default)]
    pub direct_to: bool,
    /// Present position, where a direct leg starts.
    #[serde(default)]
    pub ownship_position: Option<FlightPlanWaypoint>,
}

/// Inserts the inbound point directly before the crossed point, adding the crossed point too when
/// the route does not have it. Returns `None` when the crossing cannot be flown.
pub(super) fn handle_cross_point(
    current: &FlightPlanState,
    edit: CrossPointEdit,
) -> Option<FlightPlanState> {
    let leg = cross_bearing_leg(&CrossBearingRequest {
        ident: edit.target.ident.clone(),
        latitude_deg: edit.target.latitude_deg,
        longitude_deg: edit.target.longitude_deg,
        bearing_deg: edit.bearing_deg,
        reference: edit.reference,
        leg_length_nm: edit.leg_length_nm,
        is_earth: edit.is_earth,
        body_radius_meters: current.body_radius_meters,
    })
    .ok()?;
    let mut updated = current.waypoints.clone();
    let target_idx = match index_in_route(current, &edit.target) {
        Some(idx) if starts_at_airport(current, idx) => return None,
        Some(idx) => drop_earlier_inbound(&mut updated, idx, &edit.target.ident),
        None => add_target(&mut updated, current, &edit),
    };
    let inbound = inbound_waypoint(&updated, target_idx, &leg, &edit);
    let inbound_id = inbound.id.clone();
    updated.insert(target_idx, inbound);
    Some(finish(current, updated, target_idx, inbound_id, &edit))
}

/// The visit `target` names, or else the best of those at its position. One still ahead wins over
/// one already passed, and one a leg arrives at wins over the departure, because a route may return
/// to a point.
fn index_in_route(current: &FlightPlanState, target: &FlightPlanWaypoint) -> Option<usize> {
    let named = current.waypoints.iter().position(|w| w.id == target.id);
    let visits = || {
        let route = current.waypoints.iter().enumerate();
        route
            .filter(|(_, w)| is_same_point(w, target, current.body_radius_meters))
            .map(|(idx, _)| idx)
    };
    let mut arrivals = visits().filter(|idx| !starts_at_airport(current, *idx));
    named
        .or_else(|| {
            arrivals
                .clone()
                .find(|idx| *idx >= current.active_waypoint_index)
        })
        .or_else(|| arrivals.next())
        .or_else(|| visits().next())
}

/// No leg arrives at the airport a route departs from.
fn starts_at_airport(current: &FlightPlanState, idx: usize) -> bool {
    idx == 0
        && current.waypoints.len() >= 2
        && current
            .waypoints
            .first()
            .is_some_and(|w| w.kind == WaypointKind::Airport)
}

/// Crossing the same point again changes the crossing instead of adding a second inbound point.
/// Returns where the crossed point is afterwards.
fn drop_earlier_inbound(
    updated: &mut Vec<FlightPlanWaypoint>,
    target_idx: usize,
    target_ident: &str,
) -> usize {
    let prefix = inbound_ident_prefix(target_ident);
    let Some(before) = target_idx.checked_sub(1) else {
        return target_idx;
    };
    let is_inbound = updated
        .get(before)
        .is_some_and(|w| w.kind == WaypointKind::Coordinate && w.ident.starts_with(&prefix));
    if !is_inbound {
        return target_idx;
    }
    updated.remove(before);
    before
}

fn add_target(
    updated: &mut Vec<FlightPlanWaypoint>,
    current: &FlightPlanState,
    edit: &CrossPointEdit,
) -> usize {
    if updated.is_empty()
        && edit.direct_to
        && let Some(own) = &edit.ownship_position
    {
        updated.push(own.clone());
    }
    let idx = if edit.direct_to {
        current.active_waypoint_index.max(1).min(updated.len())
    } else {
        let coords: Vec<LatLon> = updated.iter().map(FlightPlanWaypoint::position).collect();
        optimal_insertion_index(
            &coords,
            current.active_waypoint_index,
            edit.target.position(),
            edit.target.kind == WaypointKind::Airport,
            Sphere::new(current.body_radius_meters),
        )
        .0
    };
    updated.insert(idx, edit.target.clone());
    idx
}

fn inbound_waypoint(
    route: &[FlightPlanWaypoint],
    target_idx: usize,
    leg: &CrossBearingLeg,
    edit: &CrossPointEdit,
) -> FlightPlanWaypoint {
    let neighbours: Vec<&FlightPlanWaypoint> = target_idx
        .checked_sub(1)
        .into_iter()
        .chain([target_idx])
        .filter_map(|idx| route.get(idx))
        .collect();
    FlightPlanWaypoint {
        id: edit.inbound_id.clone(),
        point_key: String::new(),
        ident: leg.ident.clone(),
        kind: WaypointKind::Coordinate,
        name: leg.name.clone(),
        region: String::new(),
        latitude_deg: leg.latitude_deg,
        longitude_deg: leg.longitude_deg,
        altitude_datum_m: 0.0,
        runways: Vec::new(),
        airway_or_procedure_tag: String::new(),
        altitude_constraint_tag: String::new(),
        altitude_constraint: WaypointAltitudeConstraint::None,
        turn_type: WaypointTurnType::FlyBy,
        turn_direction: WaypointTurnDirection::Auto,
        procedure_role_tag: String::new(),
        is_missed_approach: false,
        icao_definition: edit
            .is_earth
            .then(|| distinct_icao_coordinate(leg.latitude_deg, leg.longitude_deg, &neighbours)),
        speed_level_change: None,
        route_modifier: None,
        tot_utc_s: None,
        joins_procedure: false,
        airway_leg: None,
    }
}

fn finish(
    current: &FlightPlanState,
    updated: Vec<FlightPlanWaypoint>,
    inbound_idx: usize,
    inbound_id: String,
    edit: &CrossPointEdit,
) -> FlightPlanState {
    let active_id = current
        .waypoints
        .get(current.active_waypoint_index)
        .map(|w| w.id.clone());
    // The inbound point is next when it lies on the active leg, or leads to the point flown to now.
    let is_next = inbound_idx == current.active_waypoint_index
        || updated
            .get(inbound_idx.saturating_add(1))
            .is_some_and(|crossed| active_id.as_ref() == Some(&crossed.id));
    let (preferred_id, preferred_idx) = if current.waypoints.len() <= 1 && !edit.direct_to {
        (None, Some(1))
    } else if edit.direct_to || is_next {
        (Some(inbound_id), None)
    } else {
        (active_id, None)
    };
    let mut next = current.clone();
    next.direct_to_origin = edit
        .direct_to
        .then(|| edit.ownship_position.clone())
        .flatten();
    next.direct_to_intercept_deg = None;
    apply_replaced_waypoints(
        next,
        &current.waypoints,
        current.active_waypoint_index,
        updated,
        None,
        preferred_id.as_deref(),
        preferred_idx,
    )
}
