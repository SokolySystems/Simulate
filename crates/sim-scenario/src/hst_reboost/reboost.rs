//! Phase 3: finite-burn two-impulse coupled reboost on `Raketa + HST`.

use glam::DVec3;
use sim_hst::{
    HST_CD, HST_CR, HST_DRAG_AREA_M2, HST_MASS_KG, HST_SRP_AREA_M2, HstOrbitSummary,
    hst_orbit_summary,
};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, CoastControlLaw, ContinuousPlantState, DragSurface,
    EnvironmentContext, EnvironmentLaw, EnvironmentLoadSpec, EnvironmentLoads, ForceModel,
    MassPropertiesModel, PropellantMode, ReactionWheelMode, SrpSurface, TdbEpoch,
    propagate_plant_interval, quat_normalize_portable, quat_rotate_vec_portable,
};
use sim_raketa::{RAKETA_MASS_KG, RAKETA_REF_AREA_M2, raketa_default_rw_mode};

use super::{
    HstReboostConfig, HstReboostPhase, HstReboostPhaseSummary,
    control::{CompositeReboostLaw, orbital_burn_tols, orbital_coast_tols, propagate_with_env},
    orbit_math::{
        EARTH_EQ_RADIUS_M, EARTH_MU_M3_S2, angle_between_units_rad, mission_err,
        target_orbit_speed_m_s, time_to_apogee_s, unit_or, vec_norm,
    },
};
use crate::ScenarioError;

pub(super) struct CoupledReboostOutput {
    pub(super) epoch: TdbEpoch,
    pub(super) mated_state: ContinuousPlantState,
    pub(super) post_burn_orbit: HstOrbitSummary,
    pub(super) burn1_delta_v_m_s: f64,
    pub(super) burn1_duration_s: f64,
    pub(super) burn2_delta_v_m_s: f64,
    pub(super) burn2_duration_s: f64,
    pub(super) summary: HstReboostPhaseSummary,
}

fn composite_env_loads() -> EnvironmentLoads {
    let total_mass = HST_MASS_KG + RAKETA_MASS_KG;
    let total_area = HST_DRAG_AREA_M2 + RAKETA_REF_AREA_M2;
    let drag = DragSurface {
        ballistic_coefficient_kg_m2: total_mass / (HST_CD * total_area),
    };
    let srp = SrpSurface {
        area_m2: HST_SRP_AREA_M2 + RAKETA_REF_AREA_M2,
        reflectivity_coefficient: HST_CR,
    };
    [
        EnvironmentLoadSpec::SolarRadiationPressure(srp),
        EnvironmentLoadSpec::Drag(drag),
    ]
    .into_iter()
    .collect()
}

pub(super) fn execute_coupled_reboost(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    start_epoch: TdbEpoch,
    initial_mated: &ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    config: &HstReboostConfig,
) -> Result<CoupledReboostOutput, ScenarioError> {
    let loads = composite_env_loads();
    let rw_mode = raketa_default_rw_mode();
    let mut epoch = start_epoch;
    let mut state = *initial_mated;
    let mut peak_accel = 0.0_f64;

    slew_to_prograde(
        solar,
        force_model,
        &mut epoch,
        &mut state,
        mated_mass,
        &loads,
        rw_mode,
        config.max_docked_accel_m_s2,
        &mut peak_accel,
    )?;
    let (b1_dv, b1_dur) = execute_burn1_apogee_raise(
        solar,
        force_model,
        &mut epoch,
        &mut state,
        mated_mass,
        &loads,
        rw_mode,
        config,
        &mut peak_accel,
    )?;
    coast_to_apogee_burn_window(
        solar,
        force_model,
        &mut epoch,
        &mut state,
        mated_mass,
        &loads,
        rw_mode,
        config,
        &mut peak_accel,
    )?;
    let (b2_dv, b2_dur) = execute_burn2_circularize(
        solar,
        force_model,
        &mut epoch,
        &mut state,
        mated_mass,
        &loads,
        rw_mode,
        config,
        &mut peak_accel,
    )?;
    let post_burn_orbit = hst_orbit_summary(&state);
    let summary = HstReboostPhaseSummary {
        phase: HstReboostPhase::CoupledReboost,
        start_epoch,
        end_epoch: epoch,
        duration_s: epoch.signed_offset_seconds_from(start_epoch),
        delta_v_m_s: b1_dv + b2_dv,
        peak_proper_accel_m_s2: peak_accel,
    };
    Ok(CoupledReboostOutput {
        epoch,
        mated_state: state,
        post_burn_orbit,
        burn1_delta_v_m_s: b1_dv,
        burn1_duration_s: b1_dur,
        burn2_delta_v_m_s: b2_dv,
        burn2_duration_s: b2_dur,
        summary,
    })
}

#[allow(clippy::too_many_arguments)]
fn slew_to_prograde(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    max_accel: f64,
    peak_accel: &mut f64,
) -> Result<(), ScenarioError> {
    let law = CompositeReboostLaw {
        mass_model: *mated_mass,
        commanded_main_accel_m_s2: 0.0,
        max_docked_accel_m_s2: max_accel,
        align_with_velocity: true,
        fixed_body_y_icrf: DVec3::Y,
        pointing_gate_rad: 0.02,
    };
    let tols = orbital_burn_tols();
    for _ in 0..40_u32 {
        let q = quat_normalize_portable(state.q_body_to_icrf);
        let y_body = quat_rotate_vec_portable(q, DVec3::Y);
        let v_hat = unit_or(state.vel_rel_icrf_m_s, y_body);
        if angle_between_units_rad(y_body, v_hat) < 0.005
            && vec_norm(state.omega_body_rad_s) < 0.002
        {
            return Ok(());
        }
        let (t_next, st_next, _, pk) = propagate_with_env(
            solar,
            force_model,
            *epoch,
            2.0,
            state,
            mated_mass,
            loads,
            rw_mode,
            &tols,
            &law,
        )?;
        *epoch = t_next;
        *state = st_next;
        *peak_accel = (*peak_accel).max(pk);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn execute_burn1_apogee_raise(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    config: &HstReboostConfig,
    peak_accel: &mut f64,
) -> Result<(f64, f64), ScenarioError> {
    let mut dv_sum = 0.0_f64;
    let mut dur_sum = 0.0_f64;

    let initial_target = config.target_altitude_m - 4_000.0;
    loop {
        let cur_apo = hst_orbit_summary(state).apogee_altitude_m;
        if cur_apo >= initial_target {
            break;
        }
        let dv_rem = ((initial_target - cur_apo) / 3_500.0).max(0.2);
        let (dv, dt) = burn_prograde_increment(
            solar,
            force_model,
            epoch,
            state,
            mated_mass,
            loads,
            rw_mode,
            config.max_docked_accel_m_s2,
            dv_rem,
            peak_accel,
        )?;
        dv_sum += dv;
        dur_sum += dt;
    }

    for _ in 0..8_u32 {
        let pred_alt = predict_apogee_altitude_m(
            solar,
            force_model,
            *epoch,
            state,
            mated_mass,
            loads,
            rw_mode,
        )?;
        let alt_err = config.target_altitude_m - pred_alt;
        if alt_err <= 250.0 {
            return Ok((dv_sum, dur_sum));
        }
        let dv_trim = (alt_err / 3_500.0).clamp(0.05, 6.0);
        let (dv, dt) = burn_prograde_increment(
            solar,
            force_model,
            epoch,
            state,
            mated_mass,
            loads,
            rw_mode,
            config.max_docked_accel_m_s2,
            dv_trim,
            peak_accel,
        )?;
        dv_sum += dv;
        dur_sum += dt;
    }
    Ok((dv_sum, dur_sum))
}

#[allow(clippy::too_many_arguments)]
fn burn_prograde_increment(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    max_accel: f64,
    dv_target: f64,
    peak_accel: &mut f64,
) -> Result<(f64, f64), ScenarioError> {
    let tols = orbital_burn_tols();
    let accel = (dv_target / 0.25).min(max_accel);
    let dt = (dv_target / accel.max(1.0e-3)).clamp(0.2, 2.0);
    let law = CompositeReboostLaw {
        mass_model: *mated_mass,
        commanded_main_accel_m_s2: accel,
        max_docked_accel_m_s2: max_accel,
        align_with_velocity: true,
        fixed_body_y_icrf: DVec3::Y,
        pointing_gate_rad: 0.03,
    };
    let (t_next, st_next, dv, pk) = propagate_with_env(
        solar,
        force_model,
        *epoch,
        dt,
        state,
        mated_mass,
        loads,
        rw_mode,
        &tols,
        &law,
    )?;
    *epoch = t_next;
    *state = st_next;
    *peak_accel = (*peak_accel).max(pk);
    Ok((dv, dt))
}

fn predict_apogee_altitude_m(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    state: &ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
) -> Result<f64, ScenarioError> {
    let dt_apo = time_to_apogee_s(state);
    let env_law = EnvironmentLaw {
        inner: &CoastControlLaw,
        loads,
        context: EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            mated_mass,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let out = propagate_plant_interval(
        state,
        epoch,
        epoch.advanced_seconds(dt_apo),
        None,
        &orbital_coast_tols(),
        mated_mass,
        PropellantMode::InfiniteConstantMass,
        rw_mode,
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
    )?;
    Ok(vec_norm(out.final_state.pos_rel_icrf_m) - EARTH_EQ_RADIUS_M)
}

#[allow(clippy::too_many_arguments)]
fn coast_to_apogee_burn_window(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    config: &HstReboostConfig,
    peak_accel: &mut f64,
) -> Result<(), ScenarioError> {
    let tols = orbital_coast_tols();
    let law = CompositeReboostLaw {
        mass_model: *mated_mass,
        commanded_main_accel_m_s2: 0.0,
        max_docked_accel_m_s2: config.max_docked_accel_m_s2,
        align_with_velocity: true,
        fixed_body_y_icrf: DVec3::Y,
        pointing_gate_rad: 0.03,
    };

    for _ in 0..300_u32 {
        let dt_to_apo = time_to_apogee_s(state);
        let r_a_est = EARTH_EQ_RADIUS_M + hst_orbit_summary(state).apogee_altitude_m;
        let v_a_est = libm::sqrt(
            (EARTH_MU_M3_S2 * (2.0 / r_a_est - 1.0 / hst_orbit_summary(state).semi_major_axis_m))
                .max(0.0),
        );
        let v_circ_est = target_orbit_speed_m_s(r_a_est, config.target_altitude_m);
        let half_burn2 = 0.5 * ((v_circ_est - v_a_est).max(0.0) / config.max_docked_accel_m_s2);
        let rem = dt_to_apo - half_burn2;
        if rem <= 0.5 {
            return Ok(());
        }
        let stride = rem.min(30.0);
        let (t_next, st_next, _, pk) = propagate_with_env(
            solar,
            force_model,
            *epoch,
            stride,
            state,
            mated_mass,
            loads,
            rw_mode,
            &tols,
            &law,
        )?;
        *epoch = t_next;
        *state = st_next;
        *peak_accel = (*peak_accel).max(pk);
    }
    Err(mission_err("half-orbit coast did not reach apogee window"))
}

#[allow(clippy::too_many_arguments)]
fn execute_burn2_circularize(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    config: &HstReboostConfig,
    peak_accel: &mut f64,
) -> Result<(f64, f64), ScenarioError> {
    let tols = orbital_burn_tols();
    let mut dv_sum = 0.0_f64;
    let mut dur_sum = 0.0_f64;

    for _ in 0..600_u32 {
        let r_mag = vec_norm(state.pos_rel_icrf_m);
        let v_mag = vec_norm(state.vel_rel_icrf_m_s);
        let v_req = target_orbit_speed_m_s(r_mag, config.target_altitude_m);
        let dv_rem = v_req - v_mag;
        if dv_rem <= 0.01 {
            return Ok((dv_sum, dur_sum));
        }
        let accel = (dv_rem / 0.25).min(config.max_docked_accel_m_s2);
        let dt = (dv_rem / accel.max(1.0e-3)).clamp(0.2, 2.0);
        let law = CompositeReboostLaw {
            mass_model: *mated_mass,
            commanded_main_accel_m_s2: accel,
            max_docked_accel_m_s2: config.max_docked_accel_m_s2,
            align_with_velocity: true,
            fixed_body_y_icrf: DVec3::Y,
            pointing_gate_rad: 0.03,
        };
        let (t_next, st_next, dv, pk) = propagate_with_env(
            solar,
            force_model,
            *epoch,
            dt,
            state,
            mated_mass,
            loads,
            rw_mode,
            &tols,
            &law,
        )?;
        *epoch = t_next;
        *state = st_next;
        dv_sum += dv;
        dur_sum += dt;
        *peak_accel = (*peak_accel).max(pk);
    }
    Err(mission_err("Burn 2 circularization did not converge"))
}
