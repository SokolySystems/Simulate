//! High-thrust two-burn finite Hohmann control law and apogee/circularization burn passes.

use core::f64::consts::TAU;

use glam::DVec3;
use sim_hst::hst_orbit_summary;
use sim_orbital::{
    BuiltinSolarSystem2026_2028, CoastControlLaw, ContinuousControlLaw, ContinuousPlantState,
    EnvironmentContext, EnvironmentLaw, EnvironmentLoads, ForceModel, MassPropertiesModel,
    PlantStageWrench, PropagationAudit, PropellantMode, TdbEpoch, clamp_vec_norm,
    propagate_plant_interval, quat_normalize_portable, quat_rotate_vec_portable,
};

use super::{
    catalog::{ShortlistMissionConfig, ShortlistServicerBuild},
    physics_math::{
        COMPOSITE_RW_MODE, EARTH_EQ_RADIUS_M, EARTH_MU_M3_S2, angle_between_units_rad,
        orbital_burn_tols, orbital_coast_tols, propagate_finite_with_env, propagate_law_until,
        target_orbit_speed_m_s, time_to_apogee_s, unit_or, vec_norm,
    },
};
use crate::ScenarioError;

pub(super) struct CompositeProgradeLaw {
    pub(super) mass_model: MassPropertiesModel,
    pub(super) nominal_thrust_n: f64,
    pub(super) exhaust_vel_m_s: f64,
    pub(super) max_docked_accel_m_s2: f64,
    pub(super) thrust_active: bool,
    pub(super) apogee_gate_only: bool,
}

impl ContinuousControlLaw for CompositeProgradeLaw {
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
        let des_y = unit_or(state.vel_rel_icrf_m_s, cur_y);
        let err_angle = angle_between_units_rad(cur_y, des_y);
        let err_body = quat_rotate_vec_portable(q_inv, cur_y.cross(des_y));
        let omega_orb_icrf = state.pos_rel_icrf_m.cross(state.vel_rel_icrf_m_s)
            / state.pos_rel_icrf_m.length_squared().max(1.0);
        let omega_err = state.omega_body_rad_s - quat_rotate_vec_portable(q_inv, omega_orb_icrf);
        let gyro = state
            .omega_body_rad_s
            .cross(i_mat * state.omega_body_rad_s + state.h_rw_body_nms);
        let tau_rw = clamp_vec_norm(i_mat * (0.09 * err_body - 0.54 * omega_err) + gyro, 20.0);

        let apo_duty = if self.apogee_gate_only {
            apogee_burn_duty(state)
        } else {
            1.0
        };
        let thrust_n = if self.thrust_active && err_angle <= 0.12 && apo_duty > 0.0 {
            let cap_n = ((self.max_docked_accel_m_s2 - 1.0e-4).max(0.0)) * m_tot;
            (self.nominal_thrust_n * apo_duty).min(cap_n)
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

fn smoothstep01(x: f64) -> f64 {
    let u = x.clamp(0.0, 1.0);
    u * u * u * (10.0 + u * (-15.0 + 6.0 * u))
}

fn apogee_burn_duty(state: &ContinuousPlantState) -> f64 {
    let r = state.pos_rel_icrf_m;
    let v = state.vel_rel_icrf_m_s;
    let r_mag = vec_norm(r).max(1.0);
    let v_sq = v.length_squared();
    let energy = 0.5 * v_sq - EARTH_MU_M3_S2 / r_mag;
    let a = -EARTH_MU_M3_S2 / (2.0 * energy);
    let e_vec = ((v_sq - EARTH_MU_M3_S2 / r_mag) * r - r.dot(v) * v) / EARTH_MU_M3_S2;
    let e = vec_norm(e_vec);
    let circ_blend = smoothstep01((0.0020 - e) / 0.0012);
    let phase = (r_mag / a.max(1.0) - 1.0) / e.max(1.0e-5);
    let apo_gate = smoothstep01((phase - 0.25) / 0.30);
    1.0 - (1.0 - apo_gate) * (1.0 - circ_blend)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn slew_prograde(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    build: &ShortlistServicerBuild,
    max_accel: f64,
    peak_accel: &mut f64,
    exempt: &mut bool,
) -> Result<(), ScenarioError> {
    let law = CompositeProgradeLaw {
        mass_model: *mated_mass,
        nominal_thrust_n: build.spec.nominal_thrust_n,
        exhaust_vel_m_s: build.spec.exhaust_velocity_m_s(),
        max_docked_accel_m_s2: max_accel,
        thrust_active: false,
        apogee_gate_only: false,
    };
    let tols = orbital_burn_tols();
    for _ in 0..45_u32 {
        let q = quat_normalize_portable(state.q_body_to_icrf);
        let y_body = quat_rotate_vec_portable(q, DVec3::Y);
        let v_hat = unit_or(state.vel_rel_icrf_m_s, y_body);
        if angle_between_units_rad(y_body, v_hat) < 0.01 && vec_norm(state.omega_body_rad_s) < 0.003
        {
            return Ok(());
        }
        let (t_next, st_next, _, pk, ex) = propagate_finite_with_env(
            solar,
            force_model,
            *epoch,
            2.0,
            state,
            mated_mass,
            loads,
            COMPOSITE_RW_MODE,
            &tols,
            &law,
        )?;
        *epoch = t_next;
        *state = st_next;
        *peak_accel = (*peak_accel).max(pk);
        *exempt |= ex;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_burn1_apogee_raise(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    build: &ShortlistServicerBuild,
    config: &ShortlistMissionConfig,
    peak_accel: &mut f64,
    exempt: &mut bool,
) -> Result<f64, ScenarioError> {
    let ve = build.spec.exhaust_velocity_m_s();
    let law = CompositeProgradeLaw {
        mass_model: *mated_mass,
        nominal_thrust_n: build.spec.nominal_thrust_n,
        exhaust_vel_m_s: ve,
        max_docked_accel_m_s2: config.max_docked_accel_m_s2,
        thrust_active: true,
        apogee_gate_only: false,
    };
    let m0 = mated_mass.total_mass_kg(state.propellant_mass_kg);
    let eff_a = (build.spec.nominal_thrust_n / m0).min(config.max_docked_accel_m_s2);
    let target_apo = if eff_a < 0.05 {
        config.target_altitude_m - 100.0
    } else {
        config.target_altitude_m - 1_000.0
    };
    let mut dv_sum = propagate_law_until(
        solar,
        force_model,
        epoch,
        state,
        mated_mass,
        loads,
        COMPOSITE_RW_MODE,
        18_000.0,
        &orbital_burn_tols(),
        &law,
        true,
        ve,
        peak_accel,
        exempt,
        &|seg| hst_orbit_summary(&seg.end_state).apogee_altitude_m >= target_apo,
    )?;
    if eff_a >= 0.05 {
        for _ in 0..16_u32 {
            let pred = predict_apogee_alt(solar, force_model, *epoch, state, mated_mass, loads)?;
            let err = config.target_altitude_m - pred;
            if err <= 250.0 {
                break;
            }
            let dt = ((err / 3_500.0).clamp(0.05, 6.0) / eff_a.max(1.0e-3)).clamp(0.2, 12.0);
            dv_sum += propagate_law_until(
                solar,
                force_model,
                epoch,
                state,
                mated_mass,
                loads,
                COMPOSITE_RW_MODE,
                dt,
                &orbital_burn_tols(),
                &law,
                true,
                ve,
                peak_accel,
                exempt,
                &|_| false,
            )?;
        }
    }
    Ok(dv_sum)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn coast_to_apogee(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    build: &ShortlistServicerBuild,
    config: &ShortlistMissionConfig,
    peak_accel: &mut f64,
    exempt: &mut bool,
) -> Result<(), ScenarioError> {
    let ve = build.spec.exhaust_velocity_m_s();
    let law = CompositeProgradeLaw {
        mass_model: *mated_mass,
        nominal_thrust_n: build.spec.nominal_thrust_n,
        exhaust_vel_m_s: ve,
        max_docked_accel_m_s2: config.max_docked_accel_m_s2,
        thrust_active: false,
        apogee_gate_only: false,
    };
    for frac in [0.80_f64, 1.0_f64] {
        let orb = hst_orbit_summary(state);
        let dt_apo = time_to_apogee_s(state);
        let r_a = EARTH_EQ_RADIUS_M + orb.apogee_altitude_m;
        let v_a = libm::sqrt((EARTH_MU_M3_S2 * (2.0 / r_a - 1.0 / orb.semi_major_axis_m)).max(0.0));
        let v_circ = target_orbit_speed_m_s(r_a, config.target_altitude_m);
        let m_tot = mated_mass.total_mass_kg(state.propellant_mass_kg);
        let eff_a = (build.spec.nominal_thrust_n / m_tot).min(config.max_docked_accel_m_s2);
        let half_burn = 0.5 * ((v_circ - v_a).max(0.0) / eff_a.max(1.0e-5)).min(300.0);
        let raw_coast = if dt_apo >= half_burn {
            dt_apo - half_burn
        } else if dt_apo < 0.35 * half_burn {
            (dt_apo + orb.period_s - half_burn).max(0.0)
        } else {
            0.0
        };
        let _ = propagate_law_until(
            solar,
            force_model,
            epoch,
            state,
            mated_mass,
            loads,
            COMPOSITE_RW_MODE,
            raw_coast * frac,
            &orbital_coast_tols(),
            &law,
            false,
            ve,
            peak_accel,
            exempt,
            &|_| false,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_burn2_circularize(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    build: &ShortlistServicerBuild,
    config: &ShortlistMissionConfig,
    peak_accel: &mut f64,
    exempt: &mut bool,
) -> Result<f64, ScenarioError> {
    let orb0 = hst_orbit_summary(state);
    if orb0.mean_altitude_m >= config.target_altitude_m - 150.0 {
        return Ok(0.0);
    }
    let ve = build.spec.exhaust_velocity_m_s();
    let gated_law = CompositeProgradeLaw {
        mass_model: *mated_mass,
        nominal_thrust_n: build.spec.nominal_thrust_n,
        exhaust_vel_m_s: ve,
        max_docked_accel_m_s2: config.max_docked_accel_m_s2,
        thrust_active: true,
        apogee_gate_only: true,
    };
    propagate_law_until(
        solar,
        force_model,
        epoch,
        state,
        mated_mass,
        loads,
        COMPOSITE_RW_MODE,
        20.0 * orb0.period_s,
        &orbital_coast_tols(),
        &gated_law,
        true,
        ve,
        peak_accel,
        exempt,
        &|seg| hst_orbit_summary(&seg.end_state).mean_altitude_m >= config.target_altitude_m,
    )
}

fn predict_apogee_alt(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    state: &ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    loads: &EnvironmentLoads,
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
        epoch.advanced_seconds(dt_apo.min(TAU * 1_000.0)),
        None,
        &orbital_coast_tols(),
        mated_mass,
        PropellantMode::FiniteVariableMass,
        COMPOSITE_RW_MODE,
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
    )?;
    Ok(hst_orbit_summary(&out.final_state).apogee_altitude_m)
}
