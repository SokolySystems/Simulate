//! Phase 5: End-of-Life verification across all three `MissionProfileMode`s in
//! real 6-DoF `DOP853` (`PropellantMode::FiniteVariableMass`).

use glam::DVec3;
use sim_hst::{HST_MASS_KG, HstOrbitSummary, hst_orbit_summary};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, CoastControlLaw, ContinuousPlantState, DockedAssemblyRecord,
    EnvironmentContext, EnvironmentLaw, EnvironmentLoads, ForceModel, MassPropertiesModel,
    PropellantMode, ReactionWheelMode, STANDARD_GRAVITY_G0_M_S2, TdbEpoch,
    propagate_plant_interval, undock_assembly_conserving_momentum,
};

use super::{
    catalog::{ShortlistMissionConfig, ShortlistServicerBuild},
    deorbit_control::{RetrogradeBurnLaw, run_multipass_stack_deorbit, slew_retrograde},
    physics_math::{
        COMPOSITE_RW_MODE, HST_RW_MODE, build_composite_mass_model_from_spec, composite_env_loads,
        mission_err, orbital_burn_tols, orbital_coast_tols, propagate_finite_with_env,
        propagate_law_until, refresh_docked_record_for_propellant, relative_momentum_residuals,
        servicer_env_loads,
    },
};
use crate::{MissionProfileMode, ScenarioError};

const SERVICER_EOL_RW_MODE: ReactionWheelMode = ReactionWheelMode::ConserveMomentum {
    h_max_nms: 250.0,
    tau_max_nm: 3.0,
};
const SEPARATION_IMPULSE_N_S: f64 = 5.0;

/// End-of-life Phase 5 6-DoF verification report.
#[derive(Debug, Clone, PartialEq)]
pub struct ShortlistEolReport {
    /// Executed end-of-life mission mode.
    pub mode: MissionProfileMode,
    /// Relative linear momentum residual at undocking (`None` when staying attached).
    pub undock_rel_dp: Option<f64>,
    /// Relative inertial angular momentum residual at undocking (`None` when staying attached).
    pub undock_rel_dh: Option<f64>,
    /// Verified `HST` (or mated stack) orbit after Phase 5 EOL execution.
    pub hst_post_eol_orbit: HstOrbitSummary,
    /// Detached servicer post-deorbit perigee altitude (`km`, `< 80 km` for `DetachAndSelfDeorbit`).
    pub servicer_deorbit_perigee_km: Option<f64>,
    /// Full `~12 t` mated stack post-deorbit perigee altitude (`km`, `< 60 km` for `StayAttachedWithControlledDeorbit`).
    pub stack_deorbit_perigee_km: Option<f64>,
    /// Integrated EOL retrograde deorbit burn $\Delta v$ (`m/s`).
    pub eol_burn_dv_m_s: f64,
    /// Propellant consumed during the EOL deorbit burn (`kg`, excluding 5-yr SK reserve).
    pub eol_prop_consumed_kg: f64,
    /// Unused total propellant margin remaining at end of mission (`kg`).
    pub remaining_propellant_kg: f64,
    /// Peak proper acceleration observed during EOL execution (`m/s^2`).
    pub peak_eol_accel_m_s2: f64,
    /// `DOP853` mass-conservation audit flag (must remain `false`).
    pub mass_conservation_exempt: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_shortlist_eol(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    mated_state: &ContinuousPlantState,
    dock_record: &DockedAssemblyRecord,
    (hst_mass, hst_loads): (&MassPropertiesModel, &EnvironmentLoads),
    serv_mass: &MassPropertiesModel,
    build: &ShortlistServicerBuild,
    ep_prop_rem_kg: f64,
    kick_prop_rem_kg: f64,
    config: &ShortlistMissionConfig,
) -> Result<(TdbEpoch, ShortlistEolReport), ScenarioError> {
    match build.mission_mode {
        MissionProfileMode::DetachAndSelfDeorbit => execute_detach_self_deorbit(
            solar,
            force_model,
            epoch,
            mated_state,
            dock_record,
            hst_mass,
            hst_loads,
            serv_mass,
            build,
            ep_prop_rem_kg,
        ),
        MissionProfileMode::StayAttachedStationKeep => execute_stay_station_keep(
            solar,
            force_model,
            epoch,
            mated_state,
            build,
            ep_prop_rem_kg,
            config,
        ),
        MissionProfileMode::StayAttachedWithControlledDeorbit => execute_controlled_stack_deorbit(
            solar,
            force_model,
            epoch,
            mated_state,
            build,
            ep_prop_rem_kg,
            kick_prop_rem_kg,
            config,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_detach_self_deorbit(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    mated_state: &ContinuousPlantState,
    dock_record: &DockedAssemblyRecord,
    hst_mass: &MassPropertiesModel,
    hst_loads: &EnvironmentLoads,
    serv_mass: &MassPropertiesModel,
    build: &ShortlistServicerBuild,
    serv_prop_rem_kg: f64,
) -> Result<(TdbEpoch, ShortlistEolReport), ScenarioError> {
    let (updated_rec, updated_comp_mass) =
        refresh_docked_record_for_propellant(dock_record, serv_prop_rem_kg);
    let mated_for_undock = ContinuousPlantState {
        propellant_mass_kg: serv_prop_rem_kg.max(0.0),
        ..*mated_state
    };
    let (hst_sep, mut serv_sep) = undock_assembly_conserving_momentum(
        &mated_for_undock,
        &updated_rec,
        SEPARATION_IMPULSE_N_S,
    );
    let (dp, dh) = relative_momentum_residuals(
        (&mated_for_undock, &updated_comp_mass),
        None,
        (&hst_sep, hst_mass),
        Some((&serv_sep, serv_mass)),
    );
    if dp >= 1.0e-13 || dh >= 1.0e-13 {
        return Err(mission_err(&format!(
            "undock momentum residual exceeded 1e-13: dP={dp:.3e} dH={dh:.3e}"
        )));
    }
    let (hst_end, hst_post_eol_orbit, hst_exempt) =
        propagate_free_hst_one_orbit(solar, force_model, epoch, &hst_sep, hst_mass, hst_loads)?;
    let (serv_epoch, dv_burned, prop_used, peak_accel, serv_exempt) =
        deorbit_detached_servicer(solar, force_model, epoch, &mut serv_sep, serv_mass, build)?;

    let perigee_km = hst_orbit_summary(&serv_sep).perigee_altitude_m / 1_000.0;
    if perigee_km >= 80.0 {
        return Err(mission_err(&format!(
            "{} solo deorbit perigee {perigee_km:.2} km >= 80 km",
            build.spec.name
        )));
    }
    let end_epoch = if hst_end.signed_offset_seconds_from(serv_epoch) >= 0.0 {
        hst_end
    } else {
        serv_epoch
    };
    Ok((
        end_epoch,
        ShortlistEolReport {
            mode: MissionProfileMode::DetachAndSelfDeorbit,
            undock_rel_dp: Some(dp),
            undock_rel_dh: Some(dh),
            hst_post_eol_orbit,
            servicer_deorbit_perigee_km: Some(perigee_km),
            stack_deorbit_perigee_km: None,
            eol_burn_dv_m_s: dv_burned,
            eol_prop_consumed_kg: prop_used,
            remaining_propellant_kg: serv_sep.propellant_mass_kg.max(0.0),
            peak_eol_accel_m_s2: peak_accel,
            mass_conservation_exempt: hst_exempt || serv_exempt,
        },
    ))
}

fn propagate_free_hst_one_orbit(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    hst_sep: &ContinuousPlantState,
    hst_mass: &MassPropertiesModel,
    hst_loads: &EnvironmentLoads,
) -> Result<(TdbEpoch, HstOrbitSummary, bool), ScenarioError> {
    let period_s = hst_orbit_summary(hst_sep).period_s;
    let hst_end = epoch.advanced_seconds(period_s);
    let hst_env = EnvironmentLaw {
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
    let hst_out = propagate_plant_interval(
        hst_sep,
        epoch,
        hst_end,
        None,
        &orbital_coast_tols(),
        hst_mass,
        PropellantMode::FiniteVariableMass,
        HST_RW_MODE,
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &hst_env,
    )?;
    Ok((
        hst_end,
        hst_orbit_summary(&hst_out.final_state),
        hst_out.audit.mass_conservation_exempt,
    ))
}

fn deorbit_detached_servicer(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    serv_sep: &mut ContinuousPlantState,
    serv_mass: &MassPropertiesModel,
    build: &ShortlistServicerBuild,
) -> Result<(TdbEpoch, f64, f64, f64, bool), ScenarioError> {
    let serv_loads = servicer_env_loads(&build.spec);
    let mut serv_epoch = epoch;
    let prop_before = serv_sep.propellant_mass_kg;
    let (mut peak_accel, mut exempt) = (0.0_f64, false);
    let ve = build.spec.exhaust_velocity_m_s();
    let law_slew = RetrogradeBurnLaw {
        mass_model: *serv_mass,
        thrust_n: build.spec.nominal_thrust_n,
        exhaust_vel_m_s: ve,
        max_accel_m_s2: 4.0 * STANDARD_GRAVITY_G0_M_S2,
        rw_max_torque_nm: 3.0,
        thrust_active: false,
    };
    slew_retrograde(
        solar,
        force_model,
        &mut serv_epoch,
        serv_sep,
        serv_mass,
        &serv_loads,
        SERVICER_EOL_RW_MODE,
        &law_slew,
        &mut peak_accel,
        &mut exempt,
    )?;
    let law_burn = RetrogradeBurnLaw {
        thrust_active: true,
        ..law_slew
    };
    let dv_burned = propagate_law_until(
        solar,
        force_model,
        &mut serv_epoch,
        serv_sep,
        serv_mass,
        &serv_loads,
        SERVICER_EOL_RW_MODE,
        1_200.0,
        &orbital_burn_tols(),
        &law_burn,
        true,
        ve,
        &mut peak_accel,
        &mut exempt,
        &|seg| hst_orbit_summary(&seg.end_state).perigee_altitude_m <= 55_000.0,
    )?;
    let prop_used = (prop_before - serv_sep.propellant_mass_kg).max(0.0);
    Ok((serv_epoch, dv_burned, prop_used, peak_accel, exempt))
}

fn execute_stay_station_keep(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    mated_state: &ContinuousPlantState,
    build: &ShortlistServicerBuild,
    ep_prop_rem_kg: f64,
    config: &ShortlistMissionConfig,
) -> Result<(TdbEpoch, ShortlistEolReport), ScenarioError> {
    let sk_dv = build
        .mission_mode
        .station_keeping_dv_m_s(config.post_reboost_years);
    let m_pre_sk = HST_MASS_KG + build.spec.total_dry_mass_kg() + ep_prop_rem_kg;
    let sk_prop = m_pre_sk * (1.0 - libm::exp(-sk_dv / build.spec.exhaust_velocity_m_s()));
    let rem_prop = ep_prop_rem_kg - sk_prop;
    if rem_prop <= 0.0 {
        return Err(mission_err(&format!(
            "{} 5-yr station-keeping propellant deficit {:.2} kg",
            build.spec.name, -rem_prop
        )));
    }
    let comp_mass = build_composite_mass_model_from_spec(&build.spec, 0.0);
    let sk_state = ContinuousPlantState {
        propellant_mass_kg: rem_prop,
        ..*mated_state
    };
    let loads = composite_env_loads(&build.spec, comp_mass.total_mass_kg(rem_prop));
    let period_s = hst_orbit_summary(&sk_state).period_s;
    let (end_epoch, final_state, _, peak_accel, exempt) = propagate_finite_with_env(
        solar,
        force_model,
        epoch,
        period_s,
        &sk_state,
        &comp_mass,
        &loads,
        COMPOSITE_RW_MODE,
        &orbital_coast_tols(),
        &CoastControlLaw,
    )?;
    Ok((
        end_epoch,
        ShortlistEolReport {
            mode: MissionProfileMode::StayAttachedStationKeep,
            undock_rel_dp: None,
            undock_rel_dh: None,
            hst_post_eol_orbit: hst_orbit_summary(&final_state),
            servicer_deorbit_perigee_km: None,
            stack_deorbit_perigee_km: None,
            eol_burn_dv_m_s: 0.0,
            eol_prop_consumed_kg: 0.0,
            remaining_propellant_kg: final_state.propellant_mass_kg.max(0.0),
            peak_eol_accel_m_s2: peak_accel,
            mass_conservation_exempt: exempt,
        },
    ))
}

#[allow(clippy::too_many_arguments)]
fn execute_controlled_stack_deorbit(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    mated_state: &ContinuousPlantState,
    build: &ShortlistServicerBuild,
    ep_prop_rem_kg: f64,
    kick_prop_rem_kg: f64,
    config: &ShortlistMissionConfig,
) -> Result<(TdbEpoch, ShortlistEolReport), ScenarioError> {
    let sk_dv = build
        .mission_mode
        .station_keeping_dv_m_s(config.post_reboost_years);
    let m_pre_sk = HST_MASS_KG + build.spec.total_dry_mass_kg() + ep_prop_rem_kg + kick_prop_rem_kg;
    let sk_prop = m_pre_sk * (1.0 - libm::exp(-sk_dv / build.spec.exhaust_velocity_m_s()));
    let ep_rem_after_sk = ep_prop_rem_kg - sk_prop;
    if ep_rem_after_sk <= 0.0 {
        return Err(mission_err(&format!(
            "{} 5-yr SK Xenon deficit {:.2} kg",
            build.spec.name, -ep_rem_after_sk
        )));
    }
    let comp_mass = build_composite_mass_model_from_spec(&build.spec, ep_rem_after_sk);
    let mut state = ContinuousPlantState {
        propellant_mass_kg: kick_prop_rem_kg.max(0.0),
        ..*mated_state
    };
    let prop_before = state.propellant_mass_kg;
    let loads = composite_env_loads(&build.spec, comp_mass.total_mass_kg(prop_before));
    let (cur_epoch, dv_burned, peak_accel, exempt) = run_multipass_stack_deorbit(
        solar,
        force_model,
        epoch,
        &mut state,
        &comp_mass,
        &loads,
        build,
        config,
    )?;
    let post_orb = hst_orbit_summary(&state);
    let perigee_km = post_orb.perigee_altitude_m / 1_000.0;
    if perigee_km >= 60.0 {
        return Err(mission_err(&format!(
            "{} 12t stack controlled deorbit perigee {perigee_km:.2} km >= 60 km",
            build.spec.name
        )));
    }
    if peak_accel > config.max_docked_accel_m_s2 + 1.0e-5 {
        return Err(mission_err(&format!(
            "{} EOL peak accel {peak_accel:.4} m/s^2 > {:.4}",
            build.spec.name, config.max_docked_accel_m_s2
        )));
    }
    let eol_prop_used = (prop_before - state.propellant_mass_kg).max(0.0);
    let total_rem = ep_rem_after_sk + state.propellant_mass_kg.max(0.0);
    Ok((
        cur_epoch,
        ShortlistEolReport {
            mode: MissionProfileMode::StayAttachedWithControlledDeorbit,
            undock_rel_dp: None,
            undock_rel_dh: None,
            hst_post_eol_orbit: post_orb,
            servicer_deorbit_perigee_km: None,
            stack_deorbit_perigee_km: Some(perigee_km),
            eol_burn_dv_m_s: dv_burned,
            eol_prop_consumed_kg: eol_prop_used,
            remaining_propellant_kg: total_rem,
            peak_eol_accel_m_s2: peak_accel,
            mass_conservation_exempt: exempt,
        },
    ))
}
