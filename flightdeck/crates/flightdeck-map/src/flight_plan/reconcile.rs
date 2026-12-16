//! Waypoint replacement reconciliation, destination runway inference, and endpoint procedure cleanup.

use std::collections::HashSet;

use super::models::{FlightPlanState, FlightPlanWaypoint, LoadedProcedureSelection, WaypointKind};

pub(super) fn apply_replaced_waypoints(
    mut next: FlightPlanState,
    old_waypoints: &[FlightPlanWaypoint],
    old_active_index: usize,
    updated: Vec<FlightPlanWaypoint>,
    explicit_destination_runway: Option<&str>,
    preferred_active_id: Option<&str>,
    preferred_active_index: Option<usize>,
) -> FlightPlanState {
    next.active_waypoint_index = resolve_active_index(
        old_waypoints,
        old_active_index,
        &updated,
        preferred_active_id,
        preferred_active_index,
    );
    if updated.is_empty() {
        next.destination_runway = None;
    } else {
        reconcile_destination_runway(&mut next, &updated, explicit_destination_runway);
    }
    prune_absent_procedures(&mut next, &updated);
    next.waypoints = updated;
    next
}

fn resolve_active_index(
    old_waypoints: &[FlightPlanWaypoint],
    old_active_index: usize,
    updated: &[FlightPlanWaypoint],
    preferred_active_id: Option<&str>,
    preferred_active_index: Option<usize>,
) -> usize {
    if updated.is_empty() {
        return 0;
    }
    if let Some(idx) = preferred_active_index {
        return idx;
    }
    if old_waypoints.len() <= 1 && updated.len() >= 2 {
        return 1;
    }
    let preserved_old = old_waypoints
        .get(old_active_index)
        .and_then(|old_wp| updated.iter().position(|w| w.id == old_wp.id));
    preferred_active_id
        .and_then(|pid| updated.iter().position(|w| w.id == pid))
        .or(preserved_old)
        .unwrap_or_else(|| usize::from(updated.len() >= 2))
}

fn reconcile_destination_runway(
    next: &mut FlightPlanState,
    updated: &[FlightPlanWaypoint],
    explicit: Option<&str>,
) {
    if let Some(rwy) = explicit.filter(|s| !s.is_empty()) {
        next.destination_runway = Some(rwy.to_owned());
        return;
    }
    let Some(dest_apt) = updated
        .iter()
        .rev()
        .find(|w| w.kind == WaypointKind::Airport && !w.runways.is_empty())
    else {
        next.destination_runway = None;
        return;
    };
    let keep_cur = next
        .destination_runway
        .as_ref()
        .is_some_and(|cur| dest_apt.runways.contains(cur));
    if !keep_cur {
        next.destination_runway = dest_apt.runways.first().cloned();
    }
}

fn prune_absent_procedures(next: &mut FlightPlanState, updated: &[FlightPlanWaypoint]) {
    let airport_idents: HashSet<String> = updated
        .iter()
        .filter(|w| w.kind == WaypointKind::Airport)
        .map(|w| w.ident.to_ascii_uppercase())
        .collect();
    let keeps = |sel: &Option<LoadedProcedureSelection>| {
        sel.as_ref()
            .is_some_and(|p| !airport_idents.contains(&p.airport_ident.to_ascii_uppercase()))
    };
    if keeps(&next.active_departure_procedure) {
        next.active_departure_procedure = None;
    }
    if keeps(&next.active_arrival_procedure) {
        next.active_arrival_procedure = None;
    }
    if keeps(&next.active_approach_procedure) {
        next.active_approach_procedure = None;
    }
}

pub(super) fn clear_mismatched_endpoint_procs(
    next: &mut FlightPlanState,
    replacing_origin: bool,
    replacing_dest: bool,
    ident_up: &str,
) {
    if replacing_origin {
        clear_dep_if_mismatch(next, Some(ident_up));
    }
    if replacing_dest {
        clear_arr_appr_if_mismatch(next, Some(ident_up));
    }
}

pub(super) fn clear_dep_if_mismatch(next: &mut FlightPlanState, origin_up: Option<&str>) {
    if next
        .active_departure_procedure
        .as_ref()
        .is_some_and(|p| Some(p.airport_ident.to_ascii_uppercase()).as_deref() != origin_up)
    {
        next.active_departure_procedure = None;
    }
}

pub(super) fn clear_arr_appr_if_mismatch(next: &mut FlightPlanState, dest_up: Option<&str>) {
    if next
        .active_arrival_procedure
        .as_ref()
        .is_some_and(|p| Some(p.airport_ident.to_ascii_uppercase()).as_deref() != dest_up)
    {
        next.active_arrival_procedure = None;
    }
    if next
        .active_approach_procedure
        .as_ref()
        .is_some_and(|p| Some(p.airport_ident.to_ascii_uppercase()).as_deref() != dest_up)
    {
        next.active_approach_procedure = None;
    }
}
