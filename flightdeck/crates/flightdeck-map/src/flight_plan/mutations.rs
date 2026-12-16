//! Waypoint mutation helpers and F1–F8 normalization rules for [`super::reducer`].

use super::constraints::normalize_ascii_route_ident;
use super::metrics::compute_leg_metrics;
use super::models::{
    FlightPlanState, FlightPlanWaypoint, LoadedProcedureSelection, WaypointAltitudeConstraint,
    WaypointKind, WaypointTurnDirection, WaypointTurnType,
};
use super::reconcile::{
    apply_replaced_waypoints, clear_arr_appr_if_mismatch, clear_dep_if_mismatch,
    clear_mismatched_endpoint_procs,
};

const DUPLICATE_DISTANCE_METERS: f64 = 92.6;

/// True when `a` and `b` share an identifier (case-insensitive) within `0.05 NM`.
pub(super) fn is_duplicate_adjacent(
    a: &FlightPlanWaypoint,
    b: &FlightPlanWaypoint,
    radius_meters: f64,
) -> bool {
    if !a.ident.eq_ignore_ascii_case(&b.ident) {
        return false;
    }
    compute_leg_metrics(
        a.latitude_deg,
        a.longitude_deg,
        b.latitude_deg,
        b.longitude_deg,
        radius_meters,
    )
    .distance_meters
        <= DUPLICATE_DISTANCE_METERS
}

pub(super) fn handle_set_waypoints(
    mut next: FlightPlanState,
    before: &FlightPlanState,
    waypoints: Vec<FlightPlanWaypoint>,
    destination_runway: Option<String>,
    preferred_active_id: Option<String>,
    preferred_active_index: Option<usize>,
    reset_procedures: bool,
) -> FlightPlanState {
    if reset_procedures {
        next.active_departure_procedure = None;
        next.active_arrival_procedure = None;
        next.active_approach_procedure = None;
    }
    next.direct_to_origin = None;
    apply_replaced_waypoints(
        next,
        &before.waypoints,
        before.active_waypoint_index,
        waypoints,
        destination_runway.as_deref(),
        preferred_active_id.as_deref(),
        preferred_active_index,
    )
}

pub(super) fn handle_append_waypoint(
    mut next: FlightPlanState,
    before: &FlightPlanState,
    waypoint: FlightPlanWaypoint,
) -> Option<FlightPlanState> {
    if let Some(last) = before.waypoints.last()
        && is_duplicate_adjacent(last, &waypoint, before.body_radius_meters)
    {
        return None;
    }
    let mut updated = before.waypoints.clone();
    updated.push(waypoint);
    let pref_idx = (before.waypoints.len() <= 1 && updated.len() >= 2).then_some(1);
    let pref_id = pref_idx
        .is_none()
        .then(|| {
            before
                .waypoints
                .get(before.active_waypoint_index)
                .map(|w| w.id.clone())
        })
        .flatten();
    next.direct_to_origin = None;
    Some(apply_replaced_waypoints(
        next,
        &before.waypoints,
        before.active_waypoint_index,
        updated,
        None,
        pref_id.as_deref(),
        pref_idx,
    ))
}

pub(super) fn handle_reverse_route(
    mut next: FlightPlanState,
    before: &FlightPlanState,
) -> FlightPlanState {
    next.active_departure_procedure = None;
    next.active_arrival_procedure = None;
    next.active_approach_procedure = None;
    next.direct_to_origin = None;
    let mut reversed = before.waypoints.clone();
    reversed.reverse();
    let pref = usize::from(reversed.len() >= 2);
    apply_replaced_waypoints(
        next,
        &before.waypoints,
        before.active_waypoint_index,
        reversed,
        None,
        None,
        Some(pref),
    )
}

pub(super) fn handle_apply_procedure(
    mut next: FlightPlanState,
    before: &FlightPlanState,
    waypoints: Vec<FlightPlanWaypoint>,
    selection: LoadedProcedureSelection,
    explicit_rwy: Option<&str>,
) -> FlightPlanState {
    match selection.kind {
        0 => next.active_departure_procedure = Some(selection),
        1 => next.active_arrival_procedure = Some(selection),
        _ => next.active_approach_procedure = Some(selection),
    }
    next.direct_to_origin = None;
    let pref_id = before
        .waypoints
        .get(before.active_waypoint_index)
        .map(|w| w.id.clone());
    apply_replaced_waypoints(
        next,
        &before.waypoints,
        before.active_waypoint_index,
        waypoints,
        explicit_rwy,
        pref_id.as_deref(),
        None,
    )
}

pub(super) fn handle_replace_waypoint(
    before: &FlightPlanState,
    id: &str,
    replacement: FlightPlanWaypoint,
) -> Option<FlightPlanState> {
    let idx = before.waypoints.iter().position(|w| w.id == id)?;
    let mut next = before.clone();
    let mut updated = before.waypoints.clone();
    let replacing_origin = idx == 0;
    let replacing_dest = idx.wrapping_add(1) == updated.len();
    let rep_id = replacement.id.clone();
    let rep_ident_up = replacement.ident.to_ascii_uppercase();
    if let Some(slot) = updated.get_mut(idx) {
        *slot = replacement;
    }
    clear_mismatched_endpoint_procs(&mut next, replacing_origin, replacing_dest, &rep_ident_up);
    next.direct_to_origin = None;
    let pref_id = if before.active_waypoint_index == idx {
        Some(rep_id)
    } else {
        before
            .waypoints
            .get(before.active_waypoint_index)
            .map(|w| w.id.clone())
    };
    Some(apply_replaced_waypoints(
        next,
        &before.waypoints,
        before.active_waypoint_index,
        updated,
        None,
        pref_id.as_deref(),
        None,
    ))
}

pub(super) fn handle_update_metadata(
    mut next: FlightPlanState,
    id: &str,
    alt_constraint: WaypointAltitudeConstraint,
    turn_type: WaypointTurnType,
    turn_direction: WaypointTurnDirection,
    custom_ident: Option<&str>,
    custom_kind: Option<WaypointKind>,
) -> Option<FlightPlanState> {
    let wp = next.waypoints.iter_mut().find(|w| w.id == id)?;
    wp.altitude_constraint = alt_constraint;
    wp.turn_type = turn_type;
    wp.turn_direction = turn_direction;
    if !alt_constraint.concise_label().is_empty() {
        wp.altitude_constraint_tag = wp.effective_altitude_display_tag();
    } else if wp.procedure_role_tag.is_empty() {
        wp.altitude_constraint_tag.clear();
    } else {
        wp.altitude_constraint_tag = wp.procedure_role_tag.clone();
    }
    if let Some(raw_id) = custom_ident
        && let Some(clean) = normalize_ascii_route_ident(raw_id)
    {
        let trimmed = clean.trim();
        if !trimmed.is_empty() {
            wp.ident = trimmed.chars().take(12).collect();
        }
    }
    if let Some(kind) = custom_kind {
        wp.kind = kind;
    }
    Some(next)
}

pub(super) fn handle_clear_procedure(
    mut next: FlightPlanState,
    before: &FlightPlanState,
    proc_kind: u8,
) -> FlightPlanState {
    let mut updated = before.waypoints.clone();
    match proc_kind {
        0 => {
            next.active_departure_procedure = None;
            updated.retain(|w| !w.airway_or_procedure_tag.starts_with("SID "));
        }
        1 => {
            next.active_arrival_procedure = None;
            updated.retain(|w| !w.airway_or_procedure_tag.starts_with("STAR "));
        }
        _ => {
            next.active_approach_procedure = None;
            updated.retain(|w| {
                !w.is_missed_approach
                    && !(w.point_key.starts_with("cifp:")
                        && !w.airway_or_procedure_tag.starts_with("SID ")
                        && !w.airway_or_procedure_tag.starts_with("STAR "))
            });
        }
    }
    next.direct_to_origin = None;
    let pref_id = before
        .waypoints
        .get(before.active_waypoint_index)
        .map(|w| w.id.clone());
    apply_replaced_waypoints(
        next,
        &before.waypoints,
        before.active_waypoint_index,
        updated,
        None,
        pref_id.as_deref(),
        None,
    )
}

pub(super) fn insert_at(
    current: &FlightPlanState,
    wp: FlightPlanWaypoint,
    clamped: usize,
) -> FlightPlanState {
    if let Some(prev_idx) = clamped.checked_sub(1)
        && let Some(prev) = current.waypoints.get(prev_idx)
        && is_duplicate_adjacent(prev, &wp, current.body_radius_meters)
    {
        return current.clone();
    }
    if let Some(next_wp) = current.waypoints.get(clamped)
        && is_duplicate_adjacent(&wp, next_wp, current.body_radius_meters)
    {
        return current.clone();
    }
    let mut updated = current.waypoints.clone();
    updated.insert(clamped, wp);
    let (pref_idx, pref_id) = if current.waypoints.len() <= 1 && updated.len() >= 2 {
        (Some(1), None)
    } else if current.waypoints.len() >= 2 && clamped == current.active_waypoint_index {
        (Some(clamped), None)
    } else {
        (
            None,
            current
                .waypoints
                .get(current.active_waypoint_index)
                .map(|w| w.id.clone()),
        )
    };
    let mut next = current.clone();
    next.direct_to_origin = None;
    apply_replaced_waypoints(
        next,
        &current.waypoints,
        current.active_waypoint_index,
        updated,
        None,
        pref_id.as_deref(),
        pref_idx,
    )
}

pub(super) fn remove_at(current: &FlightPlanState, idx: usize) -> FlightPlanState {
    let mut next = current.clone();
    let removing_origin = idx == 0;
    let removing_dest = idx.wrapping_add(1) == current.waypoints.len();
    let mut updated = current.waypoints.clone();
    updated.remove(idx);

    if removing_origin {
        let up = updated.first().map(|w| w.ident.to_ascii_uppercase());
        clear_dep_if_mismatch(&mut next, up.as_deref());
    }
    if removing_dest {
        let up = updated.last().map(|w| w.ident.to_ascii_uppercase());
        clear_arr_appr_if_mismatch(&mut next, up.as_deref());
    }

    let new_active_index = if updated.len() <= 1 {
        0
    } else if idx < current.active_waypoint_index {
        current.active_waypoint_index.saturating_sub(1).max(1)
    } else {
        current
            .active_waypoint_index
            .max(1)
            .min(updated.len().saturating_sub(1))
    };
    next.direct_to_origin = None;
    apply_replaced_waypoints(
        next,
        &current.waypoints,
        current.active_waypoint_index,
        updated,
        None,
        None,
        Some(new_active_index),
    )
}

pub(super) fn reduce_direct_to(
    current: &FlightPlanState,
    target: FlightPlanWaypoint,
    ownship_position: Option<FlightPlanWaypoint>,
) -> FlightPlanState {
    if let Some(existing_idx) = current.waypoints.iter().position(|w| {
        w.ident == target.ident && (w.latitude_deg - target.latitude_deg).abs() < 0.02
    }) {
        let mut next = current.clone();
        next.active_waypoint_index = existing_idx;
        next.direct_to_origin = if existing_idx == 0 {
            ownship_position
        } else {
            None
        };
        return next;
    }

    let mut next = current.clone();
    let mut updated = current.waypoints.clone();
    if updated.is_empty() {
        if let Some(ppos) = ownship_position {
            next.direct_to_origin = Some(ppos.clone());
            updated = vec![ppos, target];
            next.active_waypoint_index = 1;
        } else {
            updated = vec![target];
            next.active_waypoint_index = 0;
            next.direct_to_origin = None;
        }
    } else {
        let insert_idx = current.active_waypoint_index.max(1).min(updated.len());
        updated.insert(insert_idx, target);
        next.active_waypoint_index = insert_idx;
        next.direct_to_origin = None;
    }
    let idx = next.active_waypoint_index;
    apply_replaced_waypoints(
        next,
        &current.waypoints,
        current.active_waypoint_index,
        updated,
        None,
        None,
        Some(idx),
    )
}
