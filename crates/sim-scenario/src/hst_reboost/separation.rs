//! Phase 4: `APAS-95` spring separation conserving linear & angular momentum and
//! 1-orbit post-reboost free `HST` orbit stability verification.

use glam::DVec3;
use sim_hst::{HstOrbitSummary, hst_orbit_summary};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, CoastControlLaw, ContinuousPlantState, DockedAssemblyRecord,
    Dop853Tolerances, EnvironmentContext, EnvironmentLaw, EnvironmentLoads, ForceModel,
    MassPropertiesModel, PropellantMode, ReactionWheelMode, TdbEpoch, propagate_plant_interval,
    undock_assembly_conserving_momentum,
};

use super::{
    HstReboostConfig, HstReboostPhase, HstReboostPhaseSummary,
    orbit_math::{mission_err, relative_momentum_residuals},
};
use crate::ScenarioError;

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_separation_and_orbit_check(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    start_epoch: TdbEpoch,
    mated_state: &ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    dock_record: &DockedAssemblyRecord,
    (hst_mass, hst_loads): (&MassPropertiesModel, &EnvironmentLoads),
    rak_mass: &MassPropertiesModel,
    config: &HstReboostConfig,
) -> Result<(f64, f64, HstOrbitSummary, TdbEpoch, HstReboostPhaseSummary), ScenarioError> {
    let (hst_sep, rak_sep) = undock_assembly_conserving_momentum(
        mated_state,
        dock_record,
        config.separation_impulse_n_s,
    );
    let (lin_res, ang_res) = relative_momentum_residuals(
        (mated_state, mated_mass),
        None,
        (&hst_sep, hst_mass),
        Some((&rak_sep, rak_mass)),
    );
    if lin_res >= 1.0e-13 || ang_res >= 1.0e-13 {
        return Err(mission_err(&format!(
            "undocking momentum residual exceeded 1e-13: lin={lin_res:.3e}, ang={ang_res:.3e}"
        )));
    }

    let post_sep_summary = hst_orbit_summary(&hst_sep);
    let end_epoch = start_epoch.advanced_seconds(post_sep_summary.period_s);
    let env_law = EnvironmentLaw {
        inner: &CoastControlLaw,
        loads: hst_loads,
        context: EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            hst_mass,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let out = propagate_plant_interval(
        &hst_sep,
        start_epoch,
        end_epoch,
        None,
        &Dop853Tolerances::default(),
        hst_mass,
        PropellantMode::InfiniteConstantMass,
        ReactionWheelMode::ConserveMomentum {
            h_max_nms: 250.0,
            tau_max_nm: 1.5,
        },
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
    )?;

    let final_orbit = hst_orbit_summary(&out.final_state);
    let summary = HstReboostPhaseSummary {
        phase: HstReboostPhase::SeparationAndVerification,
        start_epoch,
        end_epoch,
        duration_s: post_sep_summary.period_s,
        delta_v_m_s: 0.0,
        peak_proper_accel_m_s2: 0.0,
    };
    Ok((lin_res, ang_res, final_orbit, end_epoch, summary))
}
