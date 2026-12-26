//! Procedure transition assembly, seam-fix deduplication, VTF FAF trimming, and partial slicing.

use crate::flight_plan::{
    FlightPlanWaypoint, WaypointAltitudeConstraint, WaypointTurnDirection, WaypointTurnType,
};

use super::models::{
    AssembleProcedureRequest, CifpAssembledProcedure, CifpLegSummary, CifpProcedureSummary,
    CifpTransitionSummary,
};
use super::parser::CifpDatabase;
use super::procedure_points::{ProcedurePoint, cut, missing_note, waypoints};

impl CifpDatabase {
    /// Assembles ordered waypoints, vector diagnostics, VTF course geometry, and partial slices.
    #[must_use]
    pub fn assemble_procedure(
        &self,
        req: &AssembleProcedureRequest,
    ) -> Option<CifpAssembledProcedure> {
        let procedure = self
            .procedures_for_airport(&req.airport_ident, Some(req.kind))
            .into_iter()
            .find(|p| p.procedure_ident.eq_ignore_ascii_case(&req.procedure_ident))?;

        let transition = req
            .enroute_or_feeder_transition_ident
            .as_deref()
            .filter(|_| !req.is_vectors_to_final);
        let has_part = |phase: u8, ident: Option<&str>| {
            procedure
                .transitions
                .iter()
                .any(|t| t.phase == phase && ident == Some(t.ident.as_str()))
        };
        let (preview_legs, mut points) = self.procedure_points(
            &procedure,
            req.runway_transition_ident.as_deref(),
            transition,
            req.include_missed_approach,
        );
        let vtf = apply_vtf_trim(procedure.kind, req.is_vectors_to_final, &mut points);
        let did_slice_partial = cut(
            &mut points,
            req.partial_start_fix_ident.as_deref(),
            req.partial_exit_fix_ident.as_deref(),
        );

        let has_vector_legs = preview_legs
            .iter()
            .any(|l| !l.is_missed_approach && l.is_vector_or_heading_leg());
        let has_enroute = procedure.transitions.iter().any(|t| t.phase == 2);
        let rwy_count = procedure
            .transitions
            .iter()
            .filter(|t| t.phase == 0)
            .count();
        let is_partial = did_slice_partial
            || (procedure.kind == 0 && !has_part(2, transition) && has_enroute)
            || (procedure.kind == 0
                && !has_part(0, req.runway_transition_ident.as_deref())
                && rwy_count > 1);

        Some(CifpAssembledProcedure {
            missing_points_note: missing_note(&points, &procedure.short_badge),
            waypoints: waypoints(points),
            preview_legs,
            has_vector_legs,
            is_vectors_to_final: procedure.kind == 2 && req.is_vectors_to_final,
            is_partial,
            vtf_faf_ident: vtf.0,
            vtf_faf_lat_deg: vtf.1,
            vtf_faf_lon_deg: vtf.2,
            vtf_inbound_course_true_deg: vtf.3,
        })
    }

    /// The legs of the common part and of the named transitions, and the points they lead through.
    pub(super) fn procedure_points(
        &self,
        procedure: &CifpProcedureSummary,
        runway: Option<&str>,
        transition: Option<&str>,
        include_missed: bool,
    ) -> (Vec<CifpLegSummary>, Vec<ProcedurePoint>) {
        let part = |phase: u8, ident: Option<&str>| {
            procedure
                .transitions
                .iter()
                .find(|t| t.phase == phase && ident.is_none_or(|ident| t.ident == ident))
        };
        let runway = runway.and_then(|ident| part(0, Some(ident)));
        let transition = transition.and_then(|ident| part(2, Some(ident)));
        let common = part(1, None);
        let ordered: [Option<&CifpTransitionSummary>; 3] = match procedure.kind {
            0 => [runway, common, transition],
            _ => [transition, common, runway],
        };
        let mut preview_legs = Vec::new();
        let mut points: Vec<ProcedurePoint> = Vec::new();
        for part in ordered.into_iter().flatten() {
            for leg in self.legs_for_transition(part.first_leg_index, part.leg_count) {
                if leg.is_missed_approach && !include_missed {
                    continue;
                }
                preview_legs.push(leg.clone());
                if leg.has_coordinates && !leg.fix_ident.is_empty() {
                    push_or_merge_leg_waypoint(&mut points, procedure, &leg);
                } else if !leg.fix_ident.is_empty() {
                    points.push(ProcedurePoint::Missing(leg.fix_ident));
                }
            }
        }
        (preview_legs, points)
    }
}

fn push_or_merge_leg_waypoint(
    points: &mut Vec<ProcedurePoint>,
    procedure: &CifpProcedureSummary,
    leg: &CifpLegSummary,
) {
    let leg_constraint = leg.combined_constraint_label();
    if let Some(last) = points.last_mut().and_then(ProcedurePoint::placed_mut)
        && last.ident == leg.fix_ident
    {
        if !leg_constraint.is_empty() {
            if last.altitude_constraint_tag.is_empty() {
                last.altitude_constraint_tag = leg_constraint;
            } else if !last.altitude_constraint_tag.contains(&leg_constraint) {
                last.altitude_constraint_tag
                    .push_str(&format!(" \u{00b7} {leg_constraint}"));
            }
        }
        if last.altitude_constraint == WaypointAltitudeConstraint::None {
            last.altitude_constraint = leg.altitude_constraint.to_waypoint_constraint();
        }
        if leg.is_mapt {
            last.turn_type = WaypointTurnType::FlyOver;
        }
        let role = leg.role_badge_only();
        if !role.is_empty() && !last.procedure_role_tag.contains(&role) {
            if last.procedure_role_tag.is_empty() {
                last.procedure_role_tag = role;
            } else {
                last.procedure_role_tag.push_str(&format!("\u{00b7}{role}"));
            }
        }
        return;
    }

    let role = leg.role_badge_only();
    let role_badge = if role.is_empty() && leg.is_missed_approach {
        "MA".to_owned()
    } else {
        role
    };
    let name = if leg_constraint.is_empty() {
        format!("{} ({})", procedure.human_title, leg.path_terminator)
    } else {
        format!("{} \u{00b7} {leg_constraint}", procedure.human_title)
    };
    points.push(ProcedurePoint::Placed(Box::new(FlightPlanWaypoint {
        id: String::new(),
        point_key: format!(
            "cifp:{}:{}:{}",
            procedure.airport_ident, procedure.procedure_ident, leg.fix_ident
        ),
        ident: leg.fix_ident.clone(),
        kind: leg.waypoint_kind,
        name,
        region: procedure.airport_ident.clone(),
        latitude_deg: leg.latitude_deg,
        longitude_deg: leg.longitude_deg,
        altitude_datum_m: 0.0,
        runways: Vec::new(),
        airway_or_procedure_tag: procedure.short_badge.clone(),
        altitude_constraint_tag: leg_constraint,
        altitude_constraint: leg.altitude_constraint.to_waypoint_constraint(),
        turn_type: if leg.is_mapt {
            WaypointTurnType::FlyOver
        } else {
            WaypointTurnType::FlyBy
        },
        turn_direction: WaypointTurnDirection::Auto,
        procedure_role_tag: role_badge,
        is_missed_approach: leg.is_missed_approach,
        icao_definition: None,
        speed_level_change: None,
        route_modifier: None,
        tot_utc_s: None,
        joins_procedure: false,
        airway_leg: None,
    })));
}

/// Starts an approach at its final approach fix, or else at the point before the last one.
fn apply_vtf_trim(
    kind: u8,
    is_vtf: bool,
    points: &mut Vec<ProcedurePoint>,
) -> (Option<String>, Option<f64>, Option<f64>, Option<f64>) {
    if kind != 2 || !is_vtf {
        return (None, None, None, None);
    }
    let is_faf = |point: &ProcedurePoint| {
        point
            .placed()
            .is_some_and(|w| w.procedure_role_tag.contains("FAF"))
    };
    let placed = |(at, point): (usize, &ProcedurePoint)| point.placed().map(|_| at);
    let start = points.iter().position(is_faf).or_else(|| {
        let mut from_end = points.iter().enumerate().rev().filter_map(placed);
        let last = from_end.next();
        from_end.next().or(last)
    });
    let Some(start) = start else {
        return (None, None, None, None);
    };
    points.drain(..start);
    let mut flown = points.iter_mut().filter_map(ProcedurePoint::placed_mut);
    let Some(first) = flown.next() else {
        return (None, None, None, None);
    };
    if !first.procedure_role_tag.contains("VTF") {
        first.procedure_role_tag = if first.procedure_role_tag.is_empty() {
            "VTF".to_owned()
        } else {
            format!("VTF\u{00b7}{}", first.procedure_role_tag)
        };
    }
    let course = flown
        .next()
        .map(|next| first.position().initial_bearing_deg(next.position()));
    (
        Some(first.ident.clone()),
        Some(first.latitude_deg),
        Some(first.longitude_deg),
        course,
    )
}
