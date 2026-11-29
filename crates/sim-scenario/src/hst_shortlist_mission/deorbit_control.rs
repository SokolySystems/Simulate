//! Retrograde deorbit control law, slew, and multi-pass apogee-centered deorbit burns.

use glam::DVec3;
use sim_hst::hst_orbit_summary;
use sim_orbital::{
    BuiltinSolarSystem2026_2028, ContinuousControlLaw, ContinuousPlantState, EnvironmentLoads,
    ForceModel, MassPropertiesModel, PlantStageWrench, PropagationAudit, ReactionWheelMode,
    STANDARD_GRAVITY_G0_M_S2, TdbEpoch, clamp_vec_norm, quat_normalize_portable,
    quat_rotate_vec_portable,
};

use super::{
    catalog::{ShortlistMissionConfig, ShortlistServicerBuild},
    physics_math::{
        COMPOSITE_RW_MODE, angle_between_units_rad, orbital_burn_tols, orbital_coast_tols,
        propagate_finite_with_env, propagate_law_until, time_to_apogee_s, unit_or, vec_norm,
    },
};
use crate::ScenarioError;

pub(super) struct RetrogradeBurnLaw {
    pub(super) mass_model: MassPropertiesModel,
    pub(super) thrust_n: f64,
    pub(super) exhaust_vel_m_s: f64,
    pub(super) max_accel_m_s2: f64,
    pub(super) rw_max_torque_nm: f64,
    pub(super) thrust_active: bool,
}

impl ContinuousControlLaw for RetrogradeBurnLaw {
    fn evaluate_stage(
        &self,
        _tau_s: f64,
        _epoch: TdbEpoch,
        state: &ContinuousPlantState,
    ) -> PlantStageWrench {
        let m_tot = self.mass_model.total_mass_kg(state.propellant_mass_kg);
        let i_mat = self.mass_model.inertia_tensor(state.propellant_mass_kg);
        let q_unit = quat_normalize_portable(state.q_body_to_icrf);
        let q_inv = q_unit.conjugate();
        let cur_y = quat_rotate_vec_portable(q_unit, DVec3::Y);
        let des_y = -unit_or(state.vel_rel_icrf_m_s, -cur_y);
        let err_angle = angle_between_units_rad(cur_y, des_y);
        let cross_icrf = cur_y.cross(des_y);
        let err_icrf = if cur_y.dot(des_y) < -0.95 && cross_icrf.length_squared() < 0.01 {
            quat_rotate_vec_portable(q_unit, DVec3::X)
        } else {
            cross_icrf
        };
        let err_body = quat_rotate_vec_portable(q_inv, err_icrf);
        let omega_orb_icrf = state.pos_rel_icrf_m.cross(state.vel_rel_icrf_m_s)
            / state.pos_rel_icrf_m.length_squared().max(1.0);
        let omega_err = state.omega_body_rad_s - quat_rotate_vec_portable(q_inv, omega_orb_icrf);
        let gyro = state
            .omega_body_rad_s
            .cross(i_mat * state.omega_body_rad_s + state.h_rw_body_nms);
        let tau_rw = clamp_vec_norm(
            i_mat * (0.14 * err_body - 0.65 * omega_err) + gyro,
            self.rw_max_torque_nm,
        );
        let thrust_n = if self.thrust_active && err_angle <= 0.08 {
            let cap_n = ((self.max_accel_m_s2 - 1.0e-4).max(0.0)) * m_tot;
            self.thrust_n.min(cap_n)
        } else {
            0.0
        };
        PlantStageWrench {
            main_thrust_body_n: DVec3::new(0.0, thrust_n, 0.0),
            main_exhaust_vel_m_s: self.exhaust_vel_m_s,
            rcs_force_body_n: DVec3::ZERO,
            rcs_exhaust_vel_m_s: 0.0,
            env_force_body_n: DVec3::ZERO,
            ext_torque_body_nm: DVec3::ZERO,
            rw_torque_cmd_body_nm: tau_rw,
            stage_audit: PropagationAudit::default(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_multipass_stack_deorbit(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    state: &mut ContinuousPlantState,
    comp_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    build: &ShortlistServicerBuild,
    config: &ShortlistMissionConfig,
) -> Result<(TdbEpoch, f64, f64, bool), ScenarioError> {
    let mut cur_epoch = epoch;
    let (mut peak_accel, mut exempt) = (0.0_f64, false);
    let kick_ve = build.spec.secondary_kick_isp_s * STANDARD_GRAVITY_G0_M_S2;
    let law_slew = RetrogradeBurnLaw {
        mass_model: *comp_mass,
        thrust_n: build.spec.secondary_kick_thrust_n,
        exhaust_vel_m_s: kick_ve,
        max_accel_m_s2: config.max_docked_accel_m_s2,
        rw_max_torque_nm: 20.0,
        thrust_active: false,
    };
    slew_retrograde(
        solar,
        force_model,
        &mut cur_epoch,
        state,
        comp_mass,
        loads,
        COMPOSITE_RW_MODE,
        &law_slew,
        &mut peak_accel,
        &mut exempt,
    )?;
    let law_burn = RetrogradeBurnLaw {
        thrust_active: true,
        ..law_slew
    };
    let mut dv_burned = propagate_law_until(
        solar,
        force_model,
        &mut cur_epoch,
        state,
        comp_mass,
        loads,
        COMPOSITE_RW_MODE,
        1_400.0,
        &orbital_burn_tols(),
        &law_burn,
        true,
        kick_ve,
        &mut peak_accel,
        &mut exempt,
        &|seg| hst_orbit_summary(&seg.end_state).perigee_altitude_m <= 50_000.0,
    )?;
    dv_burned += run_apogee_deorbit_passes(
        solar,
        force_model,
        &mut cur_epoch,
        state,
        comp_mass,
        loads,
        &law_slew,
        &law_burn,
        kick_ve,
        &mut peak_accel,
        &mut exempt,
    )?;
    Ok((cur_epoch, dv_burned, peak_accel, exempt))
}

#[allow(clippy::too_many_arguments)]
fn run_apogee_deorbit_passes(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    cur_epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    comp_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    law_slew: &RetrogradeBurnLaw,
    law_burn: &RetrogradeBurnLaw,
    kick_ve: f64,
    peak_accel: &mut f64,
    exempt: &mut bool,
) -> Result<f64, ScenarioError> {
    let mut dv_extra = 0.0_f64;
    for _ in 0..4_u32 {
        if hst_orbit_summary(state).perigee_altitude_m <= 50_000.0 {
            break;
        }
        let coast_s = (time_to_apogee_s(state) - 850.0).max(0.0);
        let _ = propagate_law_until(
            solar,
            force_model,
            cur_epoch,
            state,
            comp_mass,
            loads,
            COMPOSITE_RW_MODE,
            coast_s,
            &orbital_coast_tols(),
            law_slew,
            false,
            kick_ve,
            peak_accel,
            exempt,
            &|_| false,
        )?;
        dv_extra += propagate_law_until(
            solar,
            force_model,
            cur_epoch,
            state,
            comp_mass,
            loads,
            COMPOSITE_RW_MODE,
            1_800.0,
            &orbital_burn_tols(),
            law_burn,
            true,
            kick_ve,
            peak_accel,
            exempt,
            &|seg| hst_orbit_summary(&seg.end_state).perigee_altitude_m <= 50_000.0,
        )?;
    }
    Ok(dv_extra)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn slew_retrograde(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mass_model: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    law: &RetrogradeBurnLaw,
    peak_accel: &mut f64,
    exempt: &mut bool,
) -> Result<(), ScenarioError> {
    let tols = orbital_burn_tols();
    for _ in 0..100_u32 {
        let q = quat_normalize_portable(state.q_body_to_icrf);
        let y_body = quat_rotate_vec_portable(q, DVec3::Y);
        let v_retro = -unit_or(state.vel_rel_icrf_m_s, -y_body);
        if angle_between_units_rad(y_body, v_retro) < 0.02
            && vec_norm(state.omega_body_rad_s) < 0.005
        {
            return Ok(());
        }
        let (t_next, st_next, _, pk, ex) = propagate_finite_with_env(
            solar,
            force_model,
            *epoch,
            3.0,
            state,
            mass_model,
            loads,
            rw_mode,
            &tols,
            law,
        )?;
        *epoch = t_next;
        *state = st_next;
        *peak_accel = (*peak_accel).max(pk);
        *exempt |= ex;
    }
    Ok(())
}
