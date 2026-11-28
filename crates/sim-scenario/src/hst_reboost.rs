//! End-to-end `Raketa -> HST (~600 km)` orbital rendezvous, `APAS-95` soft capture,
//! structural-load-limited coupled reboost, and post-separation orbit verification.
//!
//! All 6-DoF propagation runs on `sim_orbital::propagate_plant_interval` / `DOP853`
//! under Earth spherical-harmonic gravity, third-body perturbations, solar radiation
//! pressure (`SrpSurface`), and `NRLMSISE-00` thermospheric drag (`DragSurface`),
//! using pure-Rust `libm` transcendentals for deterministic native/`wasm32` parity.

mod control;
mod orbit_math;
mod reboost;
mod rendezvous;
mod separation;

use glam::DVec3;
use sim_hst::{
    HstOrbitSummary, hst_component_tree, hst_drag_surface, hst_gp_epoch, hst_initial_plant_state,
    hst_mass_model, hst_orbit_summary, hst_scm_docking_port, hst_srp_surface,
};
use sim_orbital::{
    Apas95PortSpec, BuiltinSolarSystem2026_2028, EnvironmentLoadSpec, EnvironmentLoads, ForceModel,
    TdbEpoch,
};
use sim_raketa::{RAKETA_CG_Y_M, RAKETA_REF_AREA_M2, raketa_mass_model};

use crate::ScenarioError;

use orbit_math::{Apas95GateMetrics, mission_err};
use reboost::execute_coupled_reboost;
use rendezvous::{execute_docking, execute_phasing_and_rendezvous};
use separation::execute_separation_and_orbit_check;

/// Ordered phases of the `Raketa -> HST` orbital reboost mission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HstReboostPhase {
    /// Lower coplanar phasing orbit transfer and terminal `-Y` (`-V1`) capture corridor closure.
    Rendezvous,
    /// `APAS-95` / `SCM` momentum-conserving soft capture and rigid composite mate.
    SoftCaptureAndMate,
    /// Two-burn finite prograde Hohmann reboost of the mated `Raketa + HST` stack.
    CoupledReboost,
    /// `APAS-95` spring separation and 1-orbit free `HST` stability verification.
    SeparationAndVerification,
}

/// Configuration for [`run_raketa_hst_reboost`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HstReboostConfig {
    /// Target circular reboost altitude above WGS84 equatorial radius (`m`).
    pub target_altitude_m: f64,
    /// Maximum allowable structural proper acceleration while mated to `HST` (`m/s^2`, `<= 1.0`).
    pub max_docked_accel_m_s2: f64,
    /// Usable propellant budget for `Raketa` orbital maneuvers (`kg`).
    pub raketa_propellant_budget_kg: f64,
    /// Effective exhaust velocity $v_e = I_{\text{sp}} g_0$ for propellant bookkeeping (`m/s`).
    pub exhaust_velocity_m_s: f64,
    /// Initial coplanar lower phasing orbit altitude offset below `HST` (`m`).
    pub phasing_altitude_offset_m: f64,
    /// Initial along-track phase lag of `Raketa` behind `HST` (`deg`).
    pub initial_phase_lag_deg: f64,
    /// Phasing Lambert transfer flight duration (`s`).
    pub phasing_transfer_duration_s: f64,
    /// Terminal aft `-Y` capture corridor approach duration (`s`).
    pub terminal_approach_duration_s: f64,
    /// `APAS-95` push-off separation spring impulse (`N*s`).
    pub separation_impulse_n_s: f64,
}

impl Default for HstReboostConfig {
    fn default() -> Self {
        Self {
            target_altitude_m: 600_000.0,
            max_docked_accel_m_s2: 0.6,
            raketa_propellant_budget_kg: 1_500.0,
            exhaust_velocity_m_s: 4_500.0,
            phasing_altitude_offset_m: 25_000.0,
            initial_phase_lag_deg: 1.00,
            phasing_transfer_duration_s: 2_600.0,
            terminal_approach_duration_s: 180.0,
            separation_impulse_n_s: 5.0,
        }
    }
}

/// Summary telemetry for one completed mission phase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HstReboostPhaseSummary {
    /// Completed mission phase.
    pub phase: HstReboostPhase,
    /// Phase start epoch (`TDB`).
    pub start_epoch: TdbEpoch,
    /// Phase end epoch (`TDB`).
    pub end_epoch: TdbEpoch,
    /// Phase elapsed duration (`s`).
    pub duration_s: f64,
    /// Integrated thrust $\Delta v$ expended during this phase (`m/s`).
    pub delta_v_m_s: f64,
    /// Peak proper acceleration experienced during this phase (`m/s^2`).
    pub peak_proper_accel_m_s2: f64,
}

/// Complete verification report returned by [`run_raketa_hst_reboost`].
#[derive(Debug, Clone, PartialEq)]
pub struct HstReboostReport {
    /// Initial `HST` GP epoch (`TDB`, `2026-11-28T11:26:40.614144Z`).
    pub start_epoch: TdbEpoch,
    /// Final mission epoch (`TDB`) after 1-orbit post-separation verification.
    pub end_epoch: TdbEpoch,
    /// Initial `HST` orbit summary (`NORAD 20580`, ~467–470 km).
    pub initial_hst_orbit: HstOrbitSummary,
    /// Post-reboost `HST` orbit summary immediately after Burn 2 cutoff (~600 km).
    pub post_burn_hst_orbit: HstOrbitSummary,
    /// Final `HST` orbit summary after separation and 1 full free orbit (~96.7 min).
    pub final_hst_orbit: HstOrbitSummary,
    /// Axial gap at `APAS-95` soft capture (`m`, in `[0.0, 0.12]`).
    pub capture_axial_gap_m: f64,
    /// Radial offset at `APAS-95` soft capture (`m`, `<= 0.15`).
    pub capture_radial_offset_m: f64,
    /// Port relative closing speed at soft capture (`m/s`, `<= 0.35`).
    pub capture_closing_speed_m_s: f64,
    /// Antiparallel angular misalignment at soft capture (`deg`, `<= 5.0`).
    pub capture_alignment_error_deg: f64,
    /// Relative angular rate at soft capture (`deg/s`, `<= 1.5`).
    pub capture_rel_omega_deg_s: f64,
    /// Relative linear momentum conservation residual at docking (`|ΔP| / |P|`).
    pub dock_linear_momentum_residual: f64,
    /// Relative inertial angular momentum conservation residual at docking (`|ΔH| / |H|`).
    pub dock_angular_momentum_residual: f64,
    /// Relative linear momentum conservation residual at undocking (`|ΔP| / |P|`).
    pub undock_linear_momentum_residual: f64,
    /// Relative inertial angular momentum conservation residual at undocking (`|ΔH| / |H|`).
    pub undock_angular_momentum_residual: f64,
    /// Integrated Burn 1 (apogee raise) $\Delta v$ (`m/s`).
    pub burn1_delta_v_m_s: f64,
    /// Burn 1 finite-burn duration (`s`).
    pub burn1_duration_s: f64,
    /// Integrated Burn 2 (apogee circularization) $\Delta v$ (`m/s`).
    pub burn2_delta_v_m_s: f64,
    /// Burn 2 finite-burn duration (`s`).
    pub burn2_duration_s: f64,
    /// Peak proper acceleration across all mated `Raketa + HST` phases (`m/s^2`).
    pub peak_docked_accel_m_s2: f64,
    /// Total integrated propellant expended across rendezvous and reboost (`kg`).
    pub total_propellant_burned_kg: f64,
    /// Total mission $\Delta v$ expended by `Raketa` (`m/s`).
    pub total_delta_v_m_s: f64,
    /// Per-phase execution telemetry in chronological order.
    pub phases: Vec<HstReboostPhaseSummary>,
}

fn validate_config(config: &HstReboostConfig) -> Result<(), ScenarioError> {
    if !config.target_altitude_m.is_finite() || config.target_altitude_m < 500_000.0 {
        return Err(mission_err(
            "target_altitude_m must be finite and >= 500 km",
        ));
    }
    if !config.max_docked_accel_m_s2.is_finite()
        || config.max_docked_accel_m_s2 <= 0.0
        || config.max_docked_accel_m_s2 > 1.0
    {
        return Err(mission_err(
            "max_docked_accel_m_s2 must be finite and in (0.0, 1.0] m/s^2",
        ));
    }
    if !config.raketa_propellant_budget_kg.is_finite() || config.raketa_propellant_budget_kg <= 0.0
    {
        return Err(mission_err("raketa_propellant_budget_kg must be positive"));
    }
    if !config.exhaust_velocity_m_s.is_finite() || config.exhaust_velocity_m_s <= 0.0 {
        return Err(mission_err("exhaust_velocity_m_s must be positive"));
    }
    Ok(())
}

fn build_raketa_loads() -> EnvironmentLoads {
    let raketa_drag = sim_orbital::DragSurface {
        ballistic_coefficient_kg_m2: sim_raketa::RAKETA_MASS_KG / (2.2 * RAKETA_REF_AREA_M2),
    };
    let raketa_srp = sim_orbital::SrpSurface {
        area_m2: RAKETA_REF_AREA_M2,
        reflectivity_coefficient: 1.25,
    };
    [
        EnvironmentLoadSpec::SolarRadiationPressure(raketa_srp),
        EnvironmentLoadSpec::Drag(raketa_drag),
    ]
    .into_iter()
    .collect()
}

fn build_hst_loads() -> EnvironmentLoads {
    [
        EnvironmentLoadSpec::SolarRadiationPressure(hst_srp_surface()),
        EnvironmentLoadSpec::Drag(hst_drag_surface()),
    ]
    .into_iter()
    .collect()
}

/// Runs the continuous `DOP853` `Raketa -> HST (~600 km)` rendezvous, `APAS-95` docking,
/// coupled two-burn reboost, and post-separation 1-orbit verification mission.
pub fn run_raketa_hst_reboost(
    config: &HstReboostConfig,
) -> Result<HstReboostReport, ScenarioError> {
    validate_config(config)?;
    let _props = hst_component_tree()?;
    let solar = BuiltinSolarSystem2026_2028::load_verified()?;
    let force_model = ForceModel::standard_solar_system(solar.constants.clone())?;
    let t0 = hst_gp_epoch()?;

    let hst_mass = hst_mass_model();
    let hst_port = hst_scm_docking_port();
    let raketa_mass = raketa_mass_model();
    let raketa_port = Apas95PortSpec::raketa_nose_port(RAKETA_CG_Y_M);

    let initial_hst_state = hst_initial_plant_state();
    let initial_hst_orbit = hst_orbit_summary(&initial_hst_state);
    let hst_loads = build_hst_loads();
    let raketa_loads = build_raketa_loads();

    let (epoch_rdv, hst_at_gate, rak_at_gate, gate_metrics, rdv_summary) =
        execute_phasing_and_rendezvous(
            &solar,
            &force_model,
            t0,
            &initial_hst_state,
            (&hst_mass, &hst_port, &hst_loads),
            (&raketa_mass, &raketa_port, &raketa_loads),
            config,
        )?;
    let (mated_state, mated_mass, dock_rec, dock_lin_res, dock_ang_res, dock_summary) =
        execute_docking(
            epoch_rdv,
            &hst_at_gate,
            (&hst_mass, &hst_port),
            &rak_at_gate,
            (&raketa_mass, &raketa_port),
        )?;
    let reboost_out = execute_coupled_reboost(
        &solar,
        &force_model,
        epoch_rdv,
        &mated_state,
        &mated_mass,
        config,
    )?;
    let (undock_lin_res, undock_ang_res, final_hst_orbit, end_epoch, sep_summary) =
        execute_separation_and_orbit_check(
            &solar,
            &force_model,
            reboost_out.epoch,
            &reboost_out.mated_state,
            &mated_mass,
            &dock_rec,
            (&hst_mass, &hst_loads),
            &raketa_mass,
            config,
        )?;
    let report = assemble_report(
        (t0, end_epoch),
        (
            initial_hst_orbit,
            reboost_out.post_burn_orbit,
            final_hst_orbit,
        ),
        gate_metrics,
        (dock_lin_res, dock_ang_res, undock_lin_res, undock_ang_res),
        reboost_out.burn1_delta_v_m_s,
        reboost_out.burn1_duration_s,
        reboost_out.burn2_delta_v_m_s,
        reboost_out.burn2_duration_s,
        reboost_out.summary.peak_proper_accel_m_s2,
        config.exhaust_velocity_m_s,
        vec![rdv_summary, dock_summary, reboost_out.summary, sep_summary],
    );
    check_propellant_budget(&report, config)?;
    let _unused = DVec3::ZERO;
    Ok(report)
}

fn check_propellant_budget(
    report: &HstReboostReport,
    config: &HstReboostConfig,
) -> Result<(), ScenarioError> {
    if report.total_propellant_burned_kg > config.raketa_propellant_budget_kg {
        return Err(mission_err(&format!(
            "propellant burned {:.2} kg exceeded budget {:.2} kg",
            report.total_propellant_burned_kg, config.raketa_propellant_budget_kg
        )));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn assemble_report(
    (start_epoch, end_epoch): (TdbEpoch, TdbEpoch),
    (initial_hst_orbit, post_burn_hst_orbit, final_hst_orbit): (
        HstOrbitSummary,
        HstOrbitSummary,
        HstOrbitSummary,
    ),
    gate: Apas95GateMetrics,
    (dock_lin_res, dock_ang_res, undock_lin_res, undock_ang_res): (f64, f64, f64, f64),
    burn1_delta_v_m_s: f64,
    burn1_duration_s: f64,
    burn2_delta_v_m_s: f64,
    burn2_duration_s: f64,
    peak_docked_accel_m_s2: f64,
    exhaust_velocity_m_s: f64,
    phases: Vec<HstReboostPhaseSummary>,
) -> HstReboostReport {
    let total_dv: f64 = phases.iter().map(|p| p.delta_v_m_s).sum();
    let rdv_dv = phases.first().map_or(0.0, |p| p.delta_v_m_s);
    let mated_dv = burn1_delta_v_m_s + burn2_delta_v_m_s;
    let total_prop = sim_raketa::RAKETA_MASS_KG * (1.0 - libm::exp(-rdv_dv / exhaust_velocity_m_s))
        + (sim_raketa::RAKETA_MASS_KG + sim_hst::HST_MASS_KG)
            * (1.0 - libm::exp(-mated_dv / exhaust_velocity_m_s));
    HstReboostReport {
        start_epoch,
        end_epoch,
        initial_hst_orbit,
        post_burn_hst_orbit,
        final_hst_orbit,
        capture_axial_gap_m: gate.axial_gap_m,
        capture_radial_offset_m: gate.radial_offset_m,
        capture_closing_speed_m_s: gate.closing_speed_m_s,
        capture_alignment_error_deg: gate.alignment_error_deg,
        capture_rel_omega_deg_s: gate.rel_omega_deg_s,
        dock_linear_momentum_residual: dock_lin_res,
        dock_angular_momentum_residual: dock_ang_res,
        undock_linear_momentum_residual: undock_lin_res,
        undock_angular_momentum_residual: undock_ang_res,
        burn1_delta_v_m_s,
        burn1_duration_s,
        burn2_delta_v_m_s,
        burn2_duration_s,
        peak_docked_accel_m_s2,
        total_propellant_burned_kg: total_prop,
        total_delta_v_m_s: total_dv,
        phases,
    }
}
