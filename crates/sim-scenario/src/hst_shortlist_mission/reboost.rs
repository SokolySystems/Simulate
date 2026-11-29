//! Phase 4: Coupled `468.5 -> 600 km` `HST + Servicer` orbital reboost dispatch.

use sim_hst::{HST_MASS_KG, HstOrbitSummary, hst_orbit_summary, hst_reboost_target_orbit};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, ContinuousPlantState, ForceModel, MassPropertiesModel, TdbEpoch,
};

use super::{
    catalog::{ShortlistMissionConfig, ShortlistServicerBuild},
    physics_math::{SECONDS_PER_DAY, align_state_prograde, composite_env_loads, mission_err},
    reboost_burn::{coast_to_apogee, run_burn1_apogee_raise, run_burn2_circularize, slew_prograde},
    rendezvous::RendezvousOutcome,
};
use crate::{
    ScenarioError, ServicerEvaluationReport, ServicerMissionConstraints, TransferRegime,
    evaluate_hst_servicer,
};

const HIGH_THRUST_THRESHOLD_M_S2: f64 = 0.005;

/// Output from Phase 4 coupled `HST + Servicer` orbital reboost.
pub(super) struct ShortlistReboostOutcome {
    pub(super) epoch: TdbEpoch,
    pub(super) transfer_days: f64,
    pub(super) mated_state: ContinuousPlantState,
    pub(super) post_reboost_orbit: HstOrbitSummary,
    pub(super) reboost_dv_m_s: f64,
    pub(super) reboost_prop_consumed_kg: f64,
    pub(super) peak_accel_m_s2: f64,
    pub(super) ep_prop_remaining_kg: f64,
    pub(super) kick_prop_remaining_kg: f64,
    pub(super) eval_report: Option<ServicerEvaluationReport>,
    pub(super) mass_conservation_exempt: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_shortlist_reboost(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    start_epoch: TdbEpoch,
    mated_state: &ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    rdv: &RendezvousOutcome,
    build: &ShortlistServicerBuild,
    config: &ShortlistMissionConfig,
) -> Result<ShortlistReboostOutcome, ScenarioError> {
    let m_tot = mated_mass.total_mass_kg(mated_state.propellant_mass_kg);
    let a_stack = build.spec.nominal_thrust_n / m_tot.max(1.0);
    if a_stack >= HIGH_THRUST_THRESHOLD_M_S2 {
        execute_high_thrust_phase(
            solar,
            force_model,
            start_epoch,
            mated_state,
            mated_mass,
            build,
            config,
        )
    } else {
        execute_low_thrust_phase(start_epoch, rdv, build, config)
    }
}

fn tag_step<T>(step: &str, res: Result<T, ScenarioError>) -> Result<T, ScenarioError> {
    res.map_err(|e| mission_err(&format!("{step}: {e}")))
}

fn execute_high_thrust_phase(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    start_epoch: TdbEpoch,
    initial_state: &ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    build: &ShortlistServicerBuild,
    config: &ShortlistMissionConfig,
) -> Result<ShortlistReboostOutcome, ScenarioError> {
    let m_ref = mated_mass.total_mass_kg(initial_state.propellant_mass_kg);
    let loads = composite_env_loads(&build.spec, m_ref);
    let mut epoch = start_epoch;
    let mut state = *initial_state;
    let prop_before = state.propellant_mass_kg;
    let (mut peak_accel, mut exempt) = (0.0_f64, false);

    tag_step(
        "slew_prograde",
        slew_prograde(
            solar,
            force_model,
            &mut epoch,
            &mut state,
            mated_mass,
            &loads,
            build,
            config.max_docked_accel_m_s2,
            &mut peak_accel,
            &mut exempt,
        ),
    )?;
    let total_dv = run_high_thrust_hohmann(
        solar,
        force_model,
        &mut epoch,
        &mut state,
        mated_mass,
        &loads,
        build,
        config,
        &mut peak_accel,
        &mut exempt,
    )?;
    let dur_s = epoch.signed_offset_seconds_from(start_epoch);
    Ok(ShortlistReboostOutcome {
        epoch,
        transfer_days: dur_s / SECONDS_PER_DAY,
        mated_state: state,
        post_reboost_orbit: hst_orbit_summary(&state),
        reboost_dv_m_s: total_dv,
        reboost_prop_consumed_kg: (prop_before - state.propellant_mass_kg).max(0.0),
        peak_accel_m_s2: peak_accel,
        ep_prop_remaining_kg: state.propellant_mass_kg.max(0.0),
        kick_prop_remaining_kg: 0.0,
        eval_report: None,
        mass_conservation_exempt: exempt,
    })
}

#[allow(clippy::too_many_arguments)]
fn run_high_thrust_hohmann(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &sim_orbital::EnvironmentLoads,
    build: &ShortlistServicerBuild,
    config: &ShortlistMissionConfig,
    peak_accel: &mut f64,
    exempt: &mut bool,
) -> Result<f64, ScenarioError> {
    let dv1 = tag_step(
        "burn1",
        run_burn1_apogee_raise(
            solar,
            force_model,
            epoch,
            state,
            mated_mass,
            loads,
            build,
            config,
            peak_accel,
            exempt,
        ),
    )?;
    tag_step(
        "coast_to_apogee",
        coast_to_apogee(
            solar,
            force_model,
            epoch,
            state,
            mated_mass,
            loads,
            build,
            config,
            peak_accel,
            exempt,
        ),
    )?;
    let dv2 = tag_step(
        "burn2",
        run_burn2_circularize(
            solar,
            force_model,
            epoch,
            state,
            mated_mass,
            loads,
            build,
            config,
            peak_accel,
            exempt,
        ),
    )?;
    Ok(dv1 + dv2)
}

fn execute_low_thrust_phase(
    start_epoch: TdbEpoch,
    rdv: &RendezvousOutcome,
    build: &ShortlistServicerBuild,
    config: &ShortlistMissionConfig,
) -> Result<ShortlistReboostOutcome, ScenarioError> {
    let constraints = ServicerMissionConstraints {
        target_altitude_m: config.target_altitude_m,
        max_docked_accel_m_s2: config.max_docked_accel_m_s2,
        max_reboost_days: config.max_reboost_days,
        extra_reboost_cycles: 0,
        verify_multi_orbit_spiral: true,
        mission_mode: build.mission_mode,
        post_reboost_years: config.post_reboost_years,
        strict_non_toxic_rideshare: false,
        max_launch_wet_mass_kg: None,
    };
    let eval = evaluate_hst_servicer(&build.spec, &constraints)?;
    if eval.branch != TransferRegime::LowThrustSpiral
        || !eval.feasible
        || eval.mass_conservation_exempt
    {
        return Err(mission_err(&format!(
            "{} EP reboost failed feasibility: {:?}",
            build.spec.name, eval.infeasibility_reasons
        )));
    }
    let m_stack_mate = HST_MASS_KG
        + build.spec.total_dry_mass_kg()
        + rdv.ep_prop_remaining_kg
        + rdv.kick_prop_remaining_kg;
    let prop_used = m_stack_mate
        * (1.0 - libm::exp(-eval.actual_coupled_dv_m_s / build.spec.exhaust_velocity_m_s()));
    let ep_rem = (rdv.ep_prop_remaining_kg - prop_used).max(0.0);
    let dur_s = eval.transfer_days * SECONDS_PER_DAY;
    let end_epoch = start_epoch.advanced_seconds(dur_s);
    let target_base = hst_reboost_target_orbit(config.target_altitude_m);
    let total_rem = ep_rem + rdv.kick_prop_remaining_kg;
    let mated_state = ContinuousPlantState {
        propellant_mass_kg: total_rem,
        ..align_state_prograde(&target_base, total_rem)
    };
    let post_reboost_orbit = hst_orbit_summary(&mated_state);
    let transfer_days = eval.transfer_days;
    let reboost_dv_m_s = eval.actual_coupled_dv_m_s;
    let peak_accel_m_s2 = eval.peak_docked_accel_m_s2;
    let exempt = eval.mass_conservation_exempt;
    Ok(ShortlistReboostOutcome {
        epoch: end_epoch,
        transfer_days,
        mated_state,
        post_reboost_orbit,
        reboost_dv_m_s,
        reboost_prop_consumed_kg: prop_used,
        peak_accel_m_s2,
        ep_prop_remaining_kg: ep_rem,
        kick_prop_remaining_kg: rdv.kick_prop_remaining_kg,
        eval_report: Some(eval),
        mass_conservation_exempt: exempt,
    })
}
