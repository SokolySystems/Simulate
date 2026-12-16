//! Pure deterministic flight-plan state machine (`FlightPlanReducer`) enforcing F1–F8 invariants.

use super::models::{FlightPlanAction, FlightPlanReduceResult, FlightPlanState};
use super::mutations::{
    handle_append_waypoint, handle_apply_procedure, handle_clear_procedure,
    handle_replace_waypoint, handle_reverse_route, handle_set_waypoints, handle_update_metadata,
    insert_at, reduce_direct_to, remove_at,
};

/// Applies one atomic [`FlightPlanAction`] to `current` and normalizes invariants.
#[must_use]
pub fn reduce(current: FlightPlanState, action: FlightPlanAction) -> FlightPlanReduceResult {
    let before = current.clone();
    let Some(raw_next) = apply_action(current, &before, action) else {
        return FlightPlanReduceResult {
            state: before,
            mutated: false,
        };
    };
    finalize_reduce_result(before, raw_next)
}

fn apply_action(
    next: FlightPlanState,
    before: &FlightPlanState,
    action: FlightPlanAction,
) -> Option<FlightPlanState> {
    match action {
        FlightPlanAction::SetWaypoints { .. }
        | FlightPlanAction::AppendWaypoint { .. }
        | FlightPlanAction::InsertWaypoint { .. }
        | FlightPlanAction::InsertWaypointAtIndex { .. }
        | FlightPlanAction::ReplaceWaypoint { .. }
        | FlightPlanAction::UpdateWaypointMetadata { .. } => {
            apply_edit_action(next, before, action)
        }
        FlightPlanAction::RemoveWaypoint { .. }
        | FlightPlanAction::RemoveWaypointAtIndex { .. }
        | FlightPlanAction::ReverseRoute
        | FlightPlanAction::ActivateLeg { .. }
        | FlightPlanAction::ActivateLegAtIndex { .. }
        | FlightPlanAction::AdvanceActiveWaypoint
        | FlightPlanAction::DirectTo { .. } => apply_seq_action(next, before, action),
        other => apply_proc_or_state_action(next, before, other),
    }
}

fn apply_edit_action(
    next: FlightPlanState,
    before: &FlightPlanState,
    action: FlightPlanAction,
) -> Option<FlightPlanState> {
    match action {
        FlightPlanAction::SetWaypoints {
            waypoints,
            destination_runway,
            preferred_active_id,
            preferred_active_index,
            reset_procedures,
        } => Some(handle_set_waypoints(
            next,
            before,
            waypoints,
            destination_runway,
            preferred_active_id,
            preferred_active_index,
            reset_procedures,
        )),
        FlightPlanAction::AppendWaypoint { waypoint } => {
            handle_append_waypoint(next, before, waypoint)
        }
        FlightPlanAction::InsertWaypoint {
            waypoint,
            before_waypoint_id,
        } => {
            let idx = before
                .waypoints
                .iter()
                .position(|w| w.id == before_waypoint_id)?;
            Some(insert_at(before, waypoint, idx))
        }
        FlightPlanAction::InsertWaypointAtIndex { waypoint, index } => Some(insert_at(
            before,
            waypoint,
            index.min(before.waypoints.len()),
        )),
        FlightPlanAction::ReplaceWaypoint { id, replacement } => {
            handle_replace_waypoint(before, &id, replacement)
        }
        FlightPlanAction::UpdateWaypointMetadata {
            id,
            altitude_constraint,
            turn_type,
            turn_direction,
            custom_ident,
            custom_kind,
        } => handle_update_metadata(
            next,
            &id,
            altitude_constraint,
            turn_type,
            turn_direction,
            custom_ident.as_deref(),
            custom_kind,
        ),
        _ => None,
    }
}

fn apply_seq_action(
    mut next: FlightPlanState,
    before: &FlightPlanState,
    action: FlightPlanAction,
) -> Option<FlightPlanState> {
    match action {
        FlightPlanAction::RemoveWaypoint { id } => {
            let idx = before.waypoints.iter().position(|w| w.id == id)?;
            Some(remove_at(before, idx))
        }
        FlightPlanAction::RemoveWaypointAtIndex { index } => {
            (index < before.waypoints.len()).then(|| remove_at(before, index))
        }
        FlightPlanAction::ReverseRoute => {
            (before.waypoints.len() >= 2).then(|| handle_reverse_route(next, before))
        }
        FlightPlanAction::ActivateLeg { to_waypoint_id } => {
            let idx = before
                .waypoints
                .iter()
                .position(|w| w.id == to_waypoint_id)?;
            next.active_waypoint_index = idx;
            Some(next)
        }
        FlightPlanAction::ActivateLegAtIndex { index } => {
            (index < before.waypoints.len()).then(|| {
                next.active_waypoint_index = index;
                next
            })
        }
        FlightPlanAction::AdvanceActiveWaypoint => (before.waypoints.len() >= 2
            && before.active_waypoint_index.wrapping_add(1) < before.waypoints.len())
        .then(|| {
            next.active_waypoint_index = before.active_waypoint_index.wrapping_add(1);
            next
        }),
        FlightPlanAction::DirectTo {
            target,
            ownship_position,
        } => Some(reduce_direct_to(before, target, ownship_position)),
        _ => None,
    }
}

fn apply_proc_or_state_action(
    mut next: FlightPlanState,
    before: &FlightPlanState,
    action: FlightPlanAction,
) -> Option<FlightPlanState> {
    match action {
        FlightPlanAction::ApplyProcedure {
            waypoints,
            selection,
            explicit_destination_runway,
        } => Some(handle_apply_procedure(
            next,
            before,
            waypoints,
            selection,
            explicit_destination_runway.as_deref(),
        )),
        FlightPlanAction::ClearProcedure { proc_kind } => {
            Some(handle_clear_procedure(next, before, proc_kind))
        }
        FlightPlanAction::SelectDestinationRunway { runway } => {
            next.destination_runway = runway;
            Some(next)
        }
        FlightPlanAction::RestoreSnapshot { snapshot } => {
            next.waypoints = snapshot.waypoints;
            next.active_waypoint_index = snapshot.active_waypoint_index;
            next.destination_runway = snapshot.destination_runway;
            next.active_departure_procedure = snapshot.active_departure_procedure;
            next.active_arrival_procedure = snapshot.active_arrival_procedure;
            next.active_approach_procedure = snapshot.active_approach_procedure;
            next.direct_to_origin = None;
            Some(next)
        }
        FlightPlanAction::SetBodyRadiusMeters { radius_meters } => {
            next.body_radius_meters = radius_meters.max(1_000.0);
            Some(next)
        }
        FlightPlanAction::ClearAll => {
            next.waypoints.clear();
            next.active_waypoint_index = 0;
            next.destination_runway = None;
            next.active_departure_procedure = None;
            next.active_arrival_procedure = None;
            next.active_approach_procedure = None;
            next.direct_to_origin = None;
            Some(next)
        }
        _ => None,
    }
}

fn finalize_reduce_result(
    before: FlightPlanState,
    raw_next: FlightPlanState,
) -> FlightPlanReduceResult {
    let mut next = normalized_state(raw_next);
    let structural_or_visible_changed = next.waypoints != before.waypoints
        || next.active_waypoint_index != before.active_waypoint_index
        || next.destination_runway != before.destination_runway
        || next.active_departure_procedure != before.active_departure_procedure
        || next.active_arrival_procedure != before.active_arrival_procedure
        || next.active_approach_procedure != before.active_approach_procedure
        || next.direct_to_origin != before.direct_to_origin;
    if structural_or_visible_changed {
        next.route_revision = before.route_revision.wrapping_add(1);
        FlightPlanReduceResult {
            state: next,
            mutated: true,
        }
    } else {
        FlightPlanReduceResult {
            state: before,
            mutated: false,
        }
    }
}

/// Enforces all invariants on [`FlightPlanState`] (active index bounds, empty/single-waypoint rules).
#[must_use]
pub fn normalized_state(mut s: FlightPlanState) -> FlightPlanState {
    if s.waypoints.is_empty() {
        s.active_waypoint_index = 0;
        s.destination_runway = None;
        s.active_departure_procedure = None;
        s.active_arrival_procedure = None;
        s.active_approach_procedure = None;
        s.direct_to_origin = None;
    } else if s.waypoints.len() == 1
        || (s.direct_to_origin.is_some() && s.active_waypoint_index == 0)
    {
        s.active_waypoint_index = 0;
    } else {
        s.active_waypoint_index = s
            .active_waypoint_index
            .max(1)
            .min(s.waypoints.len().saturating_sub(1));
    }
    s
}
