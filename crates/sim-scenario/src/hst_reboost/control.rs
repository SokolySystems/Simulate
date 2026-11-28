//! Continuous 6-DoF control laws and `EnvironmentLaw`-wrapped `DOP853` step helpers.

use glam::DVec3;
use sim_orbital::{
    BuiltinSolarSystem2026_2028, ContinuousControlLaw, ContinuousPlantState, Dop853Tolerances,
    EnvironmentContext, EnvironmentLaw, EnvironmentLoads, ForceModel, MassPropertiesModel,
    PlantStageWrench, PropagationAudit, PropellantMode, ReactionWheelMode, TdbEpoch,
    clamp_vec_norm, propagate_plant_until_step, quat_normalize_portable, quat_rotate_vec_portable,
};
use sim_raketa::{
    ProperAccelLimiterInput, RAKETA_MASS_KG, RAKETA_RCS_MAX_ACCEL_M_S2, RAKETA_RW_MAX_TORQUE_NM,
    allocate_rw_and_rotational_rcs_dump, limit_main_thrust_proper_accel, raketa_mass_model,
};

use super::orbit_math::{angle_between_units_rad, unit_or, vec_norm};
use crate::ScenarioError;

pub(super) const MAIN_ENGINE_EXHAUST_VEL_M_S: f64 = 4_500.0;
pub(super) const RCS_EXHAUST_VEL_M_S: f64 = 3_000.0;

pub(super) fn orbital_burn_tols() -> Dop853Tolerances {
    Dop853Tolerances {
        rtol: 1.0e-8,
        atol_pos_m: 1.0e-4,
        atol_vel_m_s: 1.0e-6,
        atol_att_rad: 1.0e-6,
        atol_omega_rad_s: 1.0e-7,
        atol_mass_kg: 1.0e-6,
        atol_h_rw_nms: 1.0e-3,
        h_min_s: 1.0e-7,
        h_max_s: 5.0,
        h_init_s: 0.25,
        max_steps: 100_000,
    }
}

pub(super) fn orbital_coast_tols() -> Dop853Tolerances {
    Dop853Tolerances {
        rtol: 1.0e-10,
        atol_pos_m: 1.0e-5,
        atol_vel_m_s: 1.0e-8,
        atol_att_rad: 1.0e-7,
        atol_omega_rad_s: 1.0e-8,
        atol_mass_kg: 1.0e-8,
        atol_h_rw_nms: 1.0e-4,
        h_min_s: 1.0e-8,
        h_max_s: 30.0,
        h_init_s: 1.0,
        max_steps: 100_000,
    }
}

/// Closed-loop RW pointing + CG translational RCS + main-engine law for free-flying `Raketa`.
pub(super) struct RaketaRendezvousLaw {
    pub(super) commanded_main_accel_m_s2: f64,
    pub(super) max_proper_accel_m_s2: f64,
    pub(super) desired_body_y_icrf: DVec3,
    pub(super) desired_omega_icrf: DVec3,
    pub(super) desired_rcs_accel_icrf_m_s2: DVec3,
}

impl ContinuousControlLaw for RaketaRendezvousLaw {
    fn evaluate_stage(
        &self,
        _tau_s: f64,
        _epoch: TdbEpoch,
        state: &ContinuousPlantState,
    ) -> PlantStageWrench {
        let mass = raketa_mass_model();
        let i_mat = mass.inertia_tensor(state.propellant_mass_kg);
        let q_unit = quat_normalize_portable(state.q_body_to_icrf);
        let q_inv = q_unit.conjugate();

        let rcs_acc_body = quat_rotate_vec_portable(q_inv, self.desired_rcs_accel_icrf_m_s2);
        let clamped_rcs_acc = DVec3::new(
            rcs_acc_body
                .x
                .clamp(-RAKETA_RCS_MAX_ACCEL_M_S2, RAKETA_RCS_MAX_ACCEL_M_S2),
            rcs_acc_body
                .y
                .clamp(-RAKETA_RCS_MAX_ACCEL_M_S2, RAKETA_RCS_MAX_ACCEL_M_S2),
            rcs_acc_body
                .z
                .clamp(-RAKETA_RCS_MAX_ACCEL_M_S2, RAKETA_RCS_MAX_ACCEL_M_S2),
        );
        let rcs_force_body_n = clamped_rcs_acc * RAKETA_MASS_KG;

        let lim = limit_main_thrust_proper_accel(&ProperAccelLimiterInput {
            commanded_thrust_accel_m_s2: self.commanded_main_accel_m_s2.max(0.0),
            unit_thrust_axis_body: DVec3::Y,
            ext_specific_force_body_m_s2: clamped_rcs_acc,
            max_proper_accel_m_s2: self.max_proper_accel_m_s2,
        });

        let cur_y = quat_rotate_vec_portable(q_unit, DVec3::Y);
        let des_y = unit_or(self.desired_body_y_icrf, cur_y);
        let err_body = quat_rotate_vec_portable(q_inv, cur_y.cross(des_y));
        let des_omega_body = quat_rotate_vec_portable(q_inv, self.desired_omega_icrf);
        let omega_err = state.omega_body_rad_s - des_omega_body;
        let gyro = state
            .omega_body_rad_s
            .cross(i_mat * state.omega_body_rad_s + state.h_rw_body_nms);
        let tau_desired = i_mat * (0.45 * err_body - 1.25 * omega_err) + gyro;
        let rw_alloc =
            allocate_rw_and_rotational_rcs_dump(tau_desired, state.h_rw_body_nms, DVec3::ZERO);

        let mut audit = PropagationAudit::default();
        if lim.effective_thrust_accel_m_s2 > 0.0
            || rcs_force_body_n.length_squared() > 0.0
            || rw_alloc.rw_desaturation_active
        {
            audit.mass_conservation_exempt = true;
        }
        PlantStageWrench {
            main_thrust_body_n: DVec3::new(
                0.0,
                lim.effective_thrust_accel_m_s2 * RAKETA_MASS_KG,
                0.0,
            ),
            main_exhaust_vel_m_s: MAIN_ENGINE_EXHAUST_VEL_M_S,
            rcs_force_body_n,
            rcs_exhaust_vel_m_s: RCS_EXHAUST_VEL_M_S,
            env_force_body_n: DVec3::ZERO,
            ext_torque_body_nm: rw_alloc.rcs_rotational_dump_unit_body * RAKETA_RW_MAX_TORQUE_NM,
            rw_torque_cmd_body_nm: rw_alloc.rw_torque_cmd_body_nm,
            stage_audit: audit,
        }
    }
}

/// Velocity-aligned or inertial-hold law for the mated `Raketa + HST` composite spacecraft.
pub(super) struct CompositeReboostLaw {
    pub(super) mass_model: MassPropertiesModel,
    pub(super) commanded_main_accel_m_s2: f64,
    pub(super) max_docked_accel_m_s2: f64,
    pub(super) align_with_velocity: bool,
    pub(super) fixed_body_y_icrf: DVec3,
    pub(super) pointing_gate_rad: f64,
}

impl ContinuousControlLaw for CompositeReboostLaw {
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

        let des_y = if self.align_with_velocity {
            unit_or(state.vel_rel_icrf_m_s, cur_y)
        } else {
            unit_or(self.fixed_body_y_icrf, cur_y)
        };
        let err_angle = angle_between_units_rad(cur_y, des_y);
        let err_body = quat_rotate_vec_portable(q_inv, cur_y.cross(des_y));
        let gyro = state
            .omega_body_rad_s
            .cross(i_mat * state.omega_body_rad_s + state.h_rw_body_nms);
        let tau_rw = clamp_vec_norm(
            i_mat * (0.09 * err_body - 0.54 * state.omega_body_rad_s) + gyro,
            RAKETA_RW_MAX_TORQUE_NM,
        );

        let cmd = if self.commanded_main_accel_m_s2 > 0.0 && err_angle <= self.pointing_gate_rad {
            self.commanded_main_accel_m_s2
        } else {
            0.0
        };
        // Reserve 1e-4 m/s^2 headroom for LEO drag/SRP added by EnvironmentLaw.
        let thrust_cap = (self.max_docked_accel_m_s2 - 1.0e-4).max(0.0);
        let lim = limit_main_thrust_proper_accel(&ProperAccelLimiterInput {
            commanded_thrust_accel_m_s2: cmd,
            unit_thrust_axis_body: DVec3::Y,
            ext_specific_force_body_m_s2: DVec3::ZERO,
            max_proper_accel_m_s2: thrust_cap,
        });

        let mut audit = PropagationAudit::default();
        if lim.effective_thrust_accel_m_s2 > 0.0 {
            audit.mass_conservation_exempt = true;
        }
        PlantStageWrench {
            main_thrust_body_n: DVec3::new(0.0, lim.effective_thrust_accel_m_s2 * m_tot, 0.0),
            main_exhaust_vel_m_s: MAIN_ENGINE_EXHAUST_VEL_M_S,
            rcs_force_body_n: DVec3::ZERO,
            rcs_exhaust_vel_m_s: RCS_EXHAUST_VEL_M_S,
            env_force_body_n: DVec3::ZERO,
            ext_torque_body_nm: DVec3::ZERO,
            rw_torque_cmd_body_nm: tau_rw,
            stage_audit: audit,
        }
    }
}

/// Propagates `state` across `duration_s` with `EnvironmentLaw` (SRP + drag) and returns
/// `(new_epoch, new_state, delta_v_m_s, peak_proper_accel_m_s2)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn propagate_with_env(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    start_epoch: TdbEpoch,
    duration_s: f64,
    state: &ContinuousPlantState,
    mass_model: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    tols: &Dop853Tolerances,
    law: &dyn ContinuousControlLaw,
) -> Result<(TdbEpoch, ContinuousPlantState, f64, f64), ScenarioError> {
    if duration_s <= 0.0 {
        return Ok((start_epoch, *state, 0.0, 0.0));
    }
    let end_epoch = start_epoch.advanced_seconds(duration_s);
    let env_law = EnvironmentLaw {
        inner: law,
        loads,
        context: EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            mass_model,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let mass_kg = mass_model.total_mass_kg(state.propellant_mass_kg);
    let mut prev = sample_thrust_and_proper(&env_law, start_epoch, state, mass_kg)?;
    let mut peak_proper = prev.1;
    let mut dv = 0.0_f64;

    let out = propagate_plant_until_step(
        state,
        start_epoch,
        end_epoch,
        None,
        tols,
        mass_model,
        PropellantMode::InfiniteConstantMass,
        rw_mode,
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
        false,
        &mut |seg| {
            let t_seg = seg.start_epoch.advanced_seconds(seg.duration_s);
            if let Ok(cur) = sample_thrust_and_proper(&env_law, t_seg, &seg.end_state, mass_kg) {
                dv += 0.5 * (prev.0 + cur.0) * seg.duration_s;
                peak_proper = peak_proper.max(cur.1);
                prev = cur;
            }
            false
        },
    )?;
    Ok((end_epoch, out.final_state, dv, peak_proper))
}

fn sample_thrust_and_proper(
    law: &dyn ContinuousControlLaw,
    epoch: TdbEpoch,
    state: &ContinuousPlantState,
    mass_kg: f64,
) -> Result<(f64, f64), ScenarioError> {
    let w = law.evaluate_stage_checked(0.0, epoch, state)?;
    let thrust = w.main_thrust_body_n + w.rcs_force_body_n;
    let proper = thrust + w.env_force_body_n;
    Ok((
        vec_norm(thrust) / mass_kg.max(1.0),
        vec_norm(proper) / mass_kg.max(1.0),
    ))
}
