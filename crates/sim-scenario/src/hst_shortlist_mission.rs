//! Cost-driven 5-option COTS `HST` servicer shortlist, optional robotic arm + RSU
//! gyroscope servicing kit, and end-to-end 6-DoF `DOP853` (`FiniteVariableMass`)
//! mission verification simulator.

mod catalog;
mod deorbit_control;
mod eol;
mod gyro_ops;
mod physics_math;
mod reboost;
mod reboost_burn;
mod rendezvous;
mod terminal_dock;

use sim_hst::{
    HstOrbitSummary, hst_drag_surface, hst_gp_epoch, hst_initial_plant_state, hst_mass_model,
    hst_orbit_summary, hst_scm_docking_port, hst_srp_surface,
};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, EnvironmentLoadSpec, EnvironmentLoads, ForceModel, TdbEpoch,
};

use crate::{CostBreakdown, ScenarioError, ServicerEvaluationReport, evaluate_solar_power_budget};

pub use catalog::{
    BonusGyroKitSummary, GyroBonusOption, HST_BAY2_REACH_REQUIRED_M, LEROS_1C_KICK,
    ShortlistCandidateId, ShortlistMissionConfig, ShortlistServicerBuild, build_shortlist_spec,
};
pub use eol::ShortlistEolReport;
pub use gyro_ops::RoboticGyroOpsReport;
pub use rendezvous::ShortlistCaptureMetrics;

use catalog::{build_shortlist_spec_with_solar, compute_shortlist_cost};
use eol::execute_shortlist_eol;
use gyro_ops::execute_gyro_servicing_ops;
use physics_math::{composite_env_loads, mission_err, servicer_mass_model};
use reboost::execute_shortlist_reboost;
use rendezvous::execute_shortlist_rendezvous_and_dock;

/// Complete end-to-end 6-DoF `DOP853` verification report for one shortlisted `HST` servicer mission.
#[derive(Debug, Clone, PartialEq)]
pub struct ShortlistFullMissionReport {
    /// Input mission configuration.
    pub config: ShortlistMissionConfig,
    /// Sized servicer vehicle, engine metadata, and bonus gyro kit summary.
    pub build: ShortlistServicerBuild,
    /// Updated mission ROM breakdown (`$M`) using observed transfer days and propellant.
    pub cost_breakdown: CostBreakdown,
    /// Mission start epoch (`TDB`, `HST` GP reference epoch).
    pub start_epoch: TdbEpoch,
    /// Mission completion epoch (`TDB`) after Phase 5 EOL verification.
    pub end_epoch: TdbEpoch,
    /// Initial `HST` orbit summary (`NORAD 20580`, ~468.5 km).
    pub initial_hst_orbit: HstOrbitSummary,
    /// `APAS-95` soft-capture port metrics at Phase 2 mate.
    pub capture_metrics: ShortlistCaptureMetrics,
    /// Phase 1–2 rendezvous $\Delta v$ expended (`m/s`).
    pub rdv_dv_m_s: f64,
    /// Phase 1–2 rendezvous propellant consumed (`kg`).
    pub rdv_prop_consumed_kg: f64,
    /// Relative linear momentum residual at docking (`|ΔP| / |P|`).
    pub dock_rel_dp: f64,
    /// Relative inertial angular momentum residual at docking (`|ΔH| / |H|`).
    pub dock_rel_dh: f64,
    /// Phase 3 optional robotic RSU gyroscope replacement telemetry.
    pub gyro_ops: RoboticGyroOpsReport,
    /// Phase 4 coupled `468.5 -> 600 km` transfer duration (`days`).
    pub transfer_days: f64,
    /// Phase 4 coupled reboost $\Delta v$ (`m/s`).
    pub reboost_dv_m_s: f64,
    /// Phase 4 coupled reboost propellant consumed (`kg`).
    pub reboost_prop_consumed_kg: f64,
    /// Peak proper acceleration during Phase 4 coupled reboost (`m/s^2`).
    pub peak_reboost_accel_m_s2: f64,
    /// Orbit summary immediately after Phase 4 reboost (`~600 km`).
    pub post_reboost_orbit: HstOrbitSummary,
    /// Phase 5 end-of-life verification report.
    pub eol: ShortlistEolReport,
    /// Optional low-thrust 3-station + 3-orbit spiral evaluation report (`S3`–`S5`).
    pub eval_report: Option<ServicerEvaluationReport>,
    /// Total mission propellant required/committed across Phases 1–5 (`kg`).
    pub total_propellant_required_kg: f64,
    /// `DOP853` mass-conservation audit flag across all phases (must remain `false`).
    pub mass_conservation_exempt: bool,
    /// `true` iff all physics, capture, momentum, gyro, reboost, and EOL gates passed.
    pub feasible: bool,
}

/// Runs the complete 5-phase 6-DoF `DOP853` mission for one shortlist configuration.
pub fn run_shortlist_full_mission(
    config: &ShortlistMissionConfig,
) -> Result<ShortlistFullMissionReport, ScenarioError> {
    let solar = BuiltinSolarSystem2026_2028::load_verified()?;
    let force_model = ForceModel::standard_solar_system(solar.constants.clone())?;
    run_shortlist_with_solar(config, &solar, &force_model)
}

/// Runs all 5 shortlist options (`S1`..`S5`) for a given [`GyroBonusOption`].
pub fn run_all_shortlist_missions(
    gyro_bonus: GyroBonusOption,
) -> Result<Vec<ShortlistFullMissionReport>, ScenarioError> {
    let solar = BuiltinSolarSystem2026_2028::load_verified()?;
    let force_model = ForceModel::standard_solar_system(solar.constants.clone())?;
    let mut reports = Vec::with_capacity(5);
    for candidate_id in ShortlistCandidateId::all() {
        let cfg = ShortlistMissionConfig {
            candidate_id,
            gyro_bonus,
            ..ShortlistMissionConfig::default()
        };
        reports.push(run_shortlist_with_solar(&cfg, &solar, &force_model)?);
    }
    Ok(reports)
}

/// Formats an ASCII comparison table across [`ShortlistFullMissionReport`] runs.
#[must_use]
pub fn format_shortlist_summary_table(reports: &[ShortlistFullMissionReport]) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{:<18} | {:<16} | {:<9} | {:>7} | {:>7} | {:>11} | {:<9} | {:>7} | {:<7} | {:<11} | {:>11} | {:>11} | {:>11} | {:>14} | Feasible\n",
        "Shortlist ID",
        "Mode",
        "Bonus Kit",
        "Wet(kg)",
        "Dry(kg)",
        "PropReq(kg)",
        "Rideshare",
        "ROM($M)",
        "RdvGate",
        "Dock(dP/dH)",
        "ArmErr(deg)",
        "ReboostDays",
        "PostAlt(km)",
        "EolPerigee(km)",
    ));
    out.push_str(&format!("{}\n", "-".repeat(186)));
    for rep in reports {
        let dock_str = format!("{:.0e}/{:.0e}", rep.dock_rel_dp, rep.dock_rel_dh);
        let arm_str = if rep.gyro_ops.executed {
            format!("{:.4}", rep.gyro_ops.peak_attitude_error_deg)
        } else {
            "-".to_owned()
        };
        let eol_peri = rep
            .eol
            .servicer_deorbit_perigee_km
            .or(rep.eol.stack_deorbit_perigee_km)
            .map_or_else(
                || {
                    format!(
                        "{:.1} (SK)",
                        rep.eol.hst_post_eol_orbit.perigee_altitude_m / 1_000.0
                    )
                },
                |km| format!("{km:.1}"),
            );
        out.push_str(&format!(
            "{:<18} | {:<16} | {:<9} | {:>7.1} | {:>7.1} | {:>11.1} | {:<9} | {:>7.2} | {:<7} | {:<11} | {:>11} | {:>11.2} | {:>11.2} | {:>14} | {}\n",
            rep.config.candidate_id.label(),
            rep.build.mission_mode.label(),
            rep.config.gyro_bonus.label(),
            rep.build.spec.launch_wet_mass_kg(),
            rep.build.spec.total_dry_mass_kg(),
            rep.total_propellant_required_kg,
            rep.build.rideshare_tier.label(),
            rep.cost_breakdown.total_mission_rom_musd,
            "PASS",
            dock_str,
            arm_str,
            rep.transfer_days,
            rep.post_reboost_orbit.mean_altitude_m / 1_000.0,
            eol_peri,
            if rep.feasible { "YES" } else { "NO" },
        ));
    }
    out
}

fn with_phase<T>(
    config: &ShortlistMissionConfig,
    phase: &str,
    res: Result<T, ScenarioError>,
) -> Result<T, ScenarioError> {
    res.map_err(|e| {
        mission_err(&format!(
            "[{} / {} / {phase}] {e:?}",
            config.candidate_id.code(),
            config.gyro_bonus.label()
        ))
    })
}

fn run_shortlist_with_solar(
    config: &ShortlistMissionConfig,
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
) -> Result<ShortlistFullMissionReport, ScenarioError> {
    let build = build_shortlist_spec_with_solar(config, solar, force_model)?;
    let t0 = hst_gp_epoch()?;
    let hst_mass = hst_mass_model();
    let hst_port = hst_scm_docking_port();
    let hst_loads = build_hst_loads();
    let initial_hst = hst_initial_plant_state();
    let initial_hst_orbit = hst_orbit_summary(&initial_hst);
    let rdv = with_phase(
        config,
        "P1-2 rendezvous",
        execute_shortlist_rendezvous_and_dock(
            solar,
            force_model,
            t0,
            &initial_hst,
            &hst_mass,
            &hst_port,
            &hst_loads,
            &build,
        ),
    )?;
    run_post_dock_phases(
        config,
        solar,
        force_model,
        build,
        t0,
        initial_hst_orbit,
        &hst_mass,
        &hst_loads,
        rdv,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_post_dock_phases(
    config: &ShortlistMissionConfig,
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    build: ShortlistServicerBuild,
    t0: TdbEpoch,
    initial_hst_orbit: HstOrbitSummary,
    hst_mass: &sim_orbital::MassPropertiesModel,
    hst_loads: &EnvironmentLoads,
    rdv: rendezvous::RendezvousOutcome,
) -> Result<ShortlistFullMissionReport, ScenarioError> {
    let serv_mass = servicer_mass_model(&build.spec);
    let power_budget =
        evaluate_solar_power_budget(&build.spec, config.target_altitude_m, solar, force_model)?;
    let comp_loads = composite_env_loads(
        &build.spec,
        rdv.mated_mass
            .total_mass_kg(rdv.mated_state.propellant_mass_kg),
    );
    let (epoch_post_gyro, state_post_gyro, gyro_ops, gyro_exempt) = with_phase(
        config,
        "P3 gyro_ops",
        execute_gyro_servicing_ops(
            solar,
            force_model,
            rdv.epoch,
            &rdv.mated_state,
            &rdv.mated_mass,
            &comp_loads,
            build.bonus_kit,
            &power_budget,
        ),
    )?;
    let reboost = with_phase(
        config,
        "P4 reboost",
        execute_shortlist_reboost(
            solar,
            force_model,
            epoch_post_gyro,
            &state_post_gyro,
            &rdv.mated_mass,
            &rdv,
            &build,
            config,
        ),
    )?;
    let (end_epoch, eol) = with_phase(
        config,
        "P5 eol",
        execute_shortlist_eol(
            solar,
            force_model,
            reboost.epoch,
            &reboost.mated_state,
            &rdv.dock_record,
            (hst_mass, hst_loads),
            &serv_mass,
            &build,
            reboost.ep_prop_remaining_kg,
            reboost.kick_prop_remaining_kg,
            config,
        ),
    )?;
    assemble_shortlist_report(
        config,
        build,
        t0,
        end_epoch,
        initial_hst_orbit,
        rdv,
        gyro_ops,
        gyro_exempt,
        reboost,
        eol,
    )
}

#[allow(clippy::too_many_arguments)]
fn assemble_shortlist_report(
    config: &ShortlistMissionConfig,
    build: ShortlistServicerBuild,
    start_epoch: TdbEpoch,
    end_epoch: TdbEpoch,
    initial_hst_orbit: HstOrbitSummary,
    rdv: rendezvous::RendezvousOutcome,
    gyro_ops: RoboticGyroOpsReport,
    gyro_exempt: bool,
    reboost: reboost::ShortlistReboostOutcome,
    eol: ShortlistEolReport,
) -> Result<ShortlistFullMissionReport, ScenarioError> {
    let total_prop_req =
        (build.spec.total_propellant_capacity_kg() - eol.remaining_propellant_kg).max(0.0);
    let (pri_used, kick_used) = if build.spec.propulsion_kind.is_bimodal() {
        let kick = rdv.rdv_prop_consumed_kg + eol.eol_prop_consumed_kg;
        ((total_prop_req - kick).max(0.0), kick)
    } else {
        (total_prop_req, 0.0)
    };
    let cost_breakdown = compute_shortlist_cost(
        &build.spec,
        &build.engine,
        build.bonus_kit,
        pri_used,
        kick_used,
        reboost.transfer_days,
    );
    let exempt = rdv.mass_conservation_exempt
        || gyro_exempt
        || reboost.mass_conservation_exempt
        || eol.mass_conservation_exempt;
    if exempt {
        return Err(mission_err(
            "DOP853 reported mass_conservation_exempt == true",
        ));
    }
    let feasible = !exempt
        && eol.remaining_propellant_kg > 0.0
        && reboost.transfer_days <= config.max_reboost_days
        && reboost.peak_accel_m_s2 <= config.max_docked_accel_m_s2 + 1.0e-5;

    Ok(ShortlistFullMissionReport {
        config: *config,
        build,
        cost_breakdown,
        start_epoch,
        end_epoch,
        initial_hst_orbit,
        capture_metrics: rdv.capture_metrics,
        rdv_dv_m_s: rdv.rdv_dv_m_s,
        rdv_prop_consumed_kg: rdv.rdv_prop_consumed_kg,
        dock_rel_dp: rdv.dock_rel_dp,
        dock_rel_dh: rdv.dock_rel_dh,
        gyro_ops,
        transfer_days: reboost.transfer_days,
        reboost_dv_m_s: reboost.reboost_dv_m_s,
        reboost_prop_consumed_kg: reboost.reboost_prop_consumed_kg,
        peak_reboost_accel_m_s2: reboost.peak_accel_m_s2,
        post_reboost_orbit: reboost.post_reboost_orbit,
        eol,
        eval_report: reboost.eval_report,
        total_propellant_required_kg: total_prop_req,
        mass_conservation_exempt: exempt,
        feasible,
    })
}

fn build_hst_loads() -> EnvironmentLoads {
    [
        EnvironmentLoadSpec::SolarRadiationPressure(hst_srp_surface()),
        EnvironmentLoadSpec::Drag(hst_drag_surface()),
    ]
    .into_iter()
    .collect()
}
