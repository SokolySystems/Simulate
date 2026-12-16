//! Route token normalization/dot-chain expansion (`SBJ.V3.MXE`) and `SID`/`STAR`/`IAP`
//! waypoint splicing with Longest-Common-Suffix deduplication and runway hint matching.

use crate::flight_plan::{
    FlightPlanWaypoint, WaypointAltitudeConstraint, WaypointKind, normalize_ascii_route_ident,
};

use super::models::{SpliceProcedureRequest, SpliceProcedureResult};

/// Normalizes route token strings and expands dot-chained airway expressions (`SBJ.V3.MXE` -> `["SBJ", "V3", "MXE"]`)
/// while keeping decimal slash/comma coordinates (`40.58/-74.70`, `38.39,-119.55`) intact.
#[must_use]
pub fn tokenize_route_tokens(raw_tokens: &[String]) -> Vec<String> {
    let mut flat = Vec::new();
    for raw in raw_tokens {
        let Some(norm) = normalize_ascii_route_ident(raw) else {
            continue;
        };
        let trimmed = norm.trim();
        if trimmed.is_empty() {
            continue;
        }
        for word in trimmed.split_whitespace() {
            if !word.contains('/') && !word.contains(',') && word.contains('.') {
                let parts: Vec<String> = word
                    .split('.')
                    .filter(|s| !s.is_empty() && *s != "DCT")
                    .map(str::to_owned)
                    .collect();
                if parts.len() >= 3 {
                    flat.extend(parts);
                    continue;
                }
            }
            flat.push(word.to_owned());
        }
    }
    flat
}

/// Splices assembled `SID`/`STAR`/Approach waypoints into `current_waypoints` with airport recovery,
/// up-to-4-fix suffix deduplication, metadata merge, missed approach insertion, and runway alignment.
#[must_use]
pub fn splice_procedure_waypoints(req: &SpliceProcedureRequest) -> SpliceProcedureResult {
    if req.raw_legs.is_empty() {
        return SpliceProcedureResult {
            waypoints: req.current_waypoints.clone(),
            explicit_runway: None,
        };
    }
    match req.kind {
        0 => splice_sid(req),
        1 => splice_star(req),
        _ => splice_approach(req),
    }
}

fn splice_sid(req: &SpliceProcedureRequest) -> SpliceProcedureResult {
    let mut current = req.current_waypoints.clone();
    current.retain(|w| !w.airway_or_procedure_tag.starts_with("SID "));
    let insert_at =
        if let Some(dep_idx) = current.iter().position(|w| w.kind == WaypointKind::Airport) {
            dep_idx.wrapping_add(1)
        } else if let Some(apt) = req.airport_waypoint.clone() {
            current.insert(0, apt);
            1
        } else {
            0
        };
    let mut to_insert = req.raw_legs.clone();
    if let Some(prev_idx) = insert_at.checked_sub(1)
        && current.get(prev_idx).map(|w| &w.ident) == to_insert.first().map(|w| &w.ident)
    {
        to_insert.remove(0);
    }
    if let Some(next_wp) = current.get_mut(insert_at)
        && to_insert.last().is_some_and(|l| l.ident == next_wp.ident)
    {
        next_wp.airway_or_procedure_tag = req.short_badge.clone();
        if let Some(last) = to_insert.pop() {
            if next_wp.altitude_constraint_tag.is_empty() {
                next_wp.altitude_constraint_tag = last.altitude_constraint_tag;
            }
            if next_wp.altitude_constraint == WaypointAltitudeConstraint::None {
                next_wp.altitude_constraint = last.altitude_constraint;
            }
        }
    }
    current.splice(insert_at..insert_at, to_insert);
    SpliceProcedureResult {
        waypoints: current,
        explicit_runway: None,
    }
}

fn splice_star(req: &SpliceProcedureRequest) -> SpliceProcedureResult {
    let mut current = req.current_waypoints.clone();
    current.retain(|w| !w.airway_or_procedure_tag.starts_with("STAR "));
    let insert_at = if let Some(first_iap) = current.iter().position(|w| {
        !w.airway_or_procedure_tag.is_empty()
            && !w.airway_or_procedure_tag.starts_with("SID ")
            && !w.airway_or_procedure_tag.starts_with("STAR ")
            && w.point_key.starts_with("cifp:")
    }) {
        first_iap
    } else if let Some(dest_idx) = current
        .iter()
        .rposition(|w| w.kind == WaypointKind::Airport)
        .filter(|&i| i > 0)
    {
        dest_idx
    } else {
        current.len()
    };

    let mut to_insert = req.raw_legs.clone();
    if let Some(prev_idx) = insert_at.checked_sub(1)
        && let Some(prev) = current.get_mut(prev_idx)
        && to_insert.first().is_some_and(|f| f.ident == prev.ident)
    {
        prev.airway_or_procedure_tag = req.short_badge.clone();
        to_insert.remove(0);
    }
    if current.get(insert_at).map(|w| &w.ident) == to_insert.last().map(|w| &w.ident) {
        to_insert.pop();
    }
    current.splice(insert_at..insert_at, to_insert);
    SpliceProcedureResult {
        waypoints: current,
        explicit_runway: None,
    }
}

fn splice_approach(req: &SpliceProcedureRequest) -> SpliceProcedureResult {
    let mut current = req.current_waypoints.clone();
    current.retain(|w| {
        !w.is_missed_approach
            && !(w.point_key.starts_with("cifp:")
                && !w.airway_or_procedure_tag.starts_with("SID ")
                && !w.airway_or_procedure_tag.starts_with("STAR "))
    });
    let dest_idx = if let Some(existing) = current.iter().rposition(|w| {
        w.kind == WaypointKind::Airport
            && (w.ident == req.airport_ident || format!("K{}", w.ident) == req.airport_ident)
    }) {
        existing
    } else if let Some(apt) = req.airport_waypoint.clone() {
        current.push(apt);
        current.len().saturating_sub(1)
    } else {
        current.len()
    };

    let primary_legs: Vec<FlightPlanWaypoint> = req
        .raw_legs
        .iter()
        .filter(|w| !w.is_missed_approach)
        .cloned()
        .collect();
    let missed_legs: Vec<FlightPlanWaypoint> = req
        .raw_legs
        .iter()
        .filter(|w| w.is_missed_approach)
        .cloned()
        .collect();

    let overlap_count = longest_suffix_overlap(&current, dest_idx, &primary_legs);
    for i in 0..overlap_count {
        let target_idx = dest_idx.wrapping_sub(overlap_count).wrapping_add(i);
        if let (Some(dst), Some(src)) = (current.get_mut(target_idx), primary_legs.get(i)) {
            merge_approach_overlap_metadata(dst, src, &req.short_badge);
        }
    }

    let to_insert: Vec<FlightPlanWaypoint> = primary_legs.into_iter().skip(overlap_count).collect();
    let inserted_len = to_insert.len();
    current.splice(dest_idx..dest_idx, to_insert);
    let updated_dest_idx = dest_idx.wrapping_add(inserted_len);
    if !missed_legs.is_empty() {
        let missed_insert_at = updated_dest_idx.wrapping_add(1).min(current.len());
        current.splice(missed_insert_at..missed_insert_at, missed_legs);
    }

    let explicit_runway = req
        .associated_runway_designator
        .as_deref()
        .and_then(|hint| match_destination_runway(&current, hint));

    SpliceProcedureResult {
        waypoints: current,
        explicit_runway,
    }
}

fn longest_suffix_overlap(
    current: &[FlightPlanWaypoint],
    dest_idx: usize,
    primary_legs: &[FlightPlanWaypoint],
) -> usize {
    let max_overlap = 4_usize.min(dest_idx).min(primary_legs.len());
    for k in (1..=max_overlap).rev() {
        let tail_start = dest_idx.wrapping_sub(k);
        let tail = current.get(tail_start..dest_idx);
        let head = primary_legs.get(0..k);
        if let (Some(t), Some(h)) = (tail, head)
            && t.iter().zip(h.iter()).all(|(a, b)| a.ident == b.ident)
        {
            return k;
        }
    }
    0
}

fn merge_approach_overlap_metadata(
    dst: &mut FlightPlanWaypoint,
    src: &FlightPlanWaypoint,
    short_badge: &str,
) {
    if !src.altitude_constraint_tag.is_empty() {
        if dst.altitude_constraint_tag.is_empty() {
            dst.altitude_constraint_tag = src.altitude_constraint_tag.clone();
        } else if !dst
            .altitude_constraint_tag
            .contains(&src.altitude_constraint_tag)
        {
            dst.altitude_constraint_tag
                .push_str(&format!(" \u{00b7} {}", src.altitude_constraint_tag));
        }
    }
    if dst.altitude_constraint == WaypointAltitudeConstraint::None {
        dst.altitude_constraint = src.altitude_constraint;
    }
    if !src.procedure_role_tag.is_empty() {
        dst.procedure_role_tag = src.procedure_role_tag.clone();
    }
    dst.airway_or_procedure_tag = short_badge.to_owned();
}

fn match_destination_runway(waypoints: &[FlightPlanWaypoint], hint: &str) -> Option<String> {
    let dest_apt = waypoints
        .iter()
        .rev()
        .find(|w| w.kind == WaypointKind::Airport && !w.runways.is_empty())?;
    let stripped = hint.strip_prefix('0').unwrap_or(hint);
    dest_apt
        .runways
        .iter()
        .find(|r| *r == hint || *r == stripped)
        .cloned()
}
