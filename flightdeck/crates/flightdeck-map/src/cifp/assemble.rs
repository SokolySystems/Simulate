//! Procedure transition assembly, seam-fix deduplication, VTF FAF trimming, and partial slicing.

use crate::flight_plan::{
    FlightPlanWaypoint, WaypointAltitudeConstraint, WaypointTurnDirection, WaypointTurnType,
    compute_leg_metrics,
};

use super::models::{
    AssembleProcedureRequest, CifpAssembledProcedure, CifpLegSummary, CifpProcedureSummary,
    CifpTransitionSummary,
};
use super::parser::CifpDatabase;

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

        let rwy_tr = req.runway_transition_ident.as_deref().and_then(|want| {
            procedure
                .transitions
                .iter()
                .find(|t| t.phase == 0 && t.ident == want)
        });
        let core_tr = procedure.transitions.iter().find(|t| t.phase == 1);
        let enr_tr = if req.is_vectors_to_final {
            None
        } else {
            req.enroute_or_feeder_transition_ident
                .as_deref()
                .and_then(|want| {
                    procedure
                        .transitions
                        .iter()
                        .find(|t| t.phase == 2 && t.ident == want)
                })
        };

        let ordered_transitions: Vec<&CifpTransitionSummary> = match procedure.kind {
            0 => [rwy_tr, core_tr, enr_tr].into_iter().flatten().collect(),
            _ => [enr_tr, core_tr, rwy_tr].into_iter().flatten().collect(),
        };

        let (preview_legs, mut assembled) = self.collect_assembled_legs(
            &procedure,
            &ordered_transitions,
            req.include_missed_approach,
        );
        let vtf = apply_vtf_trim(procedure.kind, req.is_vectors_to_final, &mut assembled);
        let did_slice_partial = apply_partial_slices(
            &mut assembled,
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
            || (procedure.kind == 0 && enr_tr.is_none() && has_enroute)
            || (procedure.kind == 0 && rwy_tr.is_none() && rwy_count > 1);

        Some(CifpAssembledProcedure {
            waypoints: assembled,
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

    fn collect_assembled_legs(
        &self,
        procedure: &CifpProcedureSummary,
        transitions: &[&CifpTransitionSummary],
        include_missed: bool,
    ) -> (Vec<CifpLegSummary>, Vec<FlightPlanWaypoint>) {
        let mut preview_legs = Vec::new();
        let mut assembled: Vec<FlightPlanWaypoint> = Vec::new();
        for tr in transitions {
            for leg in self.legs_for_transition(tr.first_leg_index, tr.leg_count) {
                if leg.is_missed_approach && !include_missed {
                    continue;
                }
                preview_legs.push(leg.clone());
                if !leg.has_coordinates || leg.fix_ident.is_empty() {
                    continue;
                }
                push_or_merge_leg_waypoint(&mut assembled, procedure, &leg);
            }
        }
        (preview_legs, assembled)
    }
}

fn push_or_merge_leg_waypoint(
    assembled: &mut Vec<FlightPlanWaypoint>,
    procedure: &CifpProcedureSummary,
    leg: &CifpLegSummary,
) {
    let leg_constraint = leg.combined_constraint_label();
    if let Some(last) = assembled.last_mut()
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
    assembled.push(FlightPlanWaypoint {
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
    });
}

fn apply_vtf_trim(
    kind: u8,
    is_vtf: bool,
    assembled: &mut Vec<FlightPlanWaypoint>,
) -> (Option<String>, Option<f64>, Option<f64>, Option<f64>) {
    if kind != 2 || !is_vtf || assembled.is_empty() {
        return (None, None, None, None);
    }
    let faf_idx = assembled
        .iter()
        .position(|w| w.procedure_role_tag.contains("FAF"))
        .unwrap_or_else(|| {
            if assembled.len() >= 2 {
                assembled.len().saturating_sub(2)
            } else {
                0
            }
        });
    if faf_idx > 0 && faf_idx < assembled.len() {
        assembled.drain(0..faf_idx);
    }
    let Some(first) = assembled.first_mut() else {
        return (None, None, None, None);
    };
    if !first.procedure_role_tag.contains("VTF") {
        first.procedure_role_tag = if first.procedure_role_tag.is_empty() {
            "VTF".to_owned()
        } else {
            format!("VTF\u{00b7}{}", first.procedure_role_tag)
        };
    }
    let faf_ident = Some(first.ident.clone());
    let faf_lat = Some(first.latitude_deg);
    let faf_lon = Some(first.longitude_deg);
    let course = if let (Some(a), Some(b)) = (assembled.first(), assembled.get(1)) {
        Some(
            compute_leg_metrics(
                a.latitude_deg,
                a.longitude_deg,
                b.latitude_deg,
                b.longitude_deg,
                6_371_000.0,
            )
            .initial_bearing_true_deg,
        )
    } else {
        None
    };
    (faf_ident, faf_lat, faf_lon, course)
}

fn apply_partial_slices(
    assembled: &mut Vec<FlightPlanWaypoint>,
    partial_start: Option<&str>,
    partial_exit: Option<&str>,
) -> bool {
    let mut sliced = false;
    if let Some(start) = partial_start
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        && let Some(idx) = assembled
            .iter()
            .position(|w| w.ident.eq_ignore_ascii_case(&start))
        && idx > 0
    {
        assembled.drain(0..idx);
        sliced = true;
    }
    if let Some(exit) = partial_exit
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        && let Some(idx) = assembled
            .iter()
            .rposition(|w| w.ident.eq_ignore_ascii_case(&exit))
        && idx.wrapping_add(1) < assembled.len()
    {
        assembled.truncate(idx.wrapping_add(1));
        sliced = true;
    }
    sliced
}
