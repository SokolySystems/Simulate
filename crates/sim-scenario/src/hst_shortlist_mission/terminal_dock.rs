//! Terminal `-Y` corridor closure, `APAS-95` soft-capture verification, and
//! momentum-conserving rigid docking for shortlist servicer rendezvous.

use glam::DVec3;
use sim_orbital::{
    Apas95PortSpec, BuiltinSolarSystem2026_2028, CoastControlLaw, ContinuousControlLaw,
    ContinuousPlantState, ForceModel, MassPropertiesModel, PlantStageWrench, PropagationAudit,
    PropellantMode, STANDARD_GRAVITY_G0_M_S2, TdbEpoch, VesselId, check_apas95_capture_gate,
    clamp_vec_norm, dock_vessels_conserving_momentum, propagate_plant_interval,
    quat_normalize_portable, quat_rotate_vec_portable,
};

use super::{
    physics_math::{
        HST_RW_MODE, angle_between_units_rad, mission_err, orbital_burn_tols, orbital_coast_tols,
        relative_momentum_residuals, unit_or, vec_norm,
    },
    rendezvous::{
        RdvAccumulator, RdvContext, RendezvousOutcome, ShortlistCaptureMetrics, coast_both,
        make_law,
    },
};
use crate::ScenarioError;

pub(super) const STANDOFF_DIST_M: f64 = 120.0;
pub(super) const SERVICER_RCS_MAX_ACCEL_M_S2: f64 = 0.15;
const SERVICER_RCS_EXHAUST_VEL_M_S: f64 = 220.0 * STANDARD_GRAVITY_G0_M_S2;

pub(super) struct ServicerRdvLaw {
    pub(super) serv_mass: MassPropertiesModel,
    pub(super) main_thrust_n: f64,
    pub(super) main_exhaust_vel_m_s: f64,
    pub(super) commanded_main_accel_m_s2: f64,
    pub(super) desired_body_y_icrf: DVec3,
    pub(super) desired_omega_icrf: DVec3,
    pub(super) desired_rcs_accel_icrf_m_s2: DVec3,
}

impl ContinuousControlLaw for ServicerRdvLaw {
    fn evaluate_stage(
        &self,
        _tau_s: f64,
        _epoch: TdbEpoch,
        state: &ContinuousPlantState,
    ) -> PlantStageWrench {
        let m_cur = self.serv_mass.total_mass_kg(state.propellant_mass_kg);
        let i_mat = self.serv_mass.inertia_tensor(state.propellant_mass_kg);
        let q_unit = quat_normalize_portable(state.q_body_to_icrf);
        let q_inv = q_unit.conjugate();
        let rcs_acc_body = quat_rotate_vec_portable(q_inv, self.desired_rcs_accel_icrf_m_s2);
        let clamped_rcs = DVec3::new(
            rcs_acc_body
                .x
                .clamp(-SERVICER_RCS_MAX_ACCEL_M_S2, SERVICER_RCS_MAX_ACCEL_M_S2),
            rcs_acc_body
                .y
                .clamp(-SERVICER_RCS_MAX_ACCEL_M_S2, SERVICER_RCS_MAX_ACCEL_M_S2),
            rcs_acc_body
                .z
                .clamp(-SERVICER_RCS_MAX_ACCEL_M_S2, SERVICER_RCS_MAX_ACCEL_M_S2),
        );
        let main_f = (self.commanded_main_accel_m_s2.max(0.0) * m_cur).min(self.main_thrust_n);
        let cur_y = quat_rotate_vec_portable(q_unit, DVec3::Y);
        let des_y = unit_or(self.desired_body_y_icrf, cur_y);
        let cross_icrf = cur_y.cross(des_y);
        let err_icrf = if cur_y.dot(des_y) < -0.95 && cross_icrf.length_squared() < 0.01 {
            quat_rotate_vec_portable(q_unit, DVec3::X)
        } else {
            cross_icrf
        };
        let err_body = quat_rotate_vec_portable(q_inv, err_icrf);
        let des_omega_body = quat_rotate_vec_portable(q_inv, self.desired_omega_icrf);
        let omega_err = state.omega_body_rad_s - des_omega_body;
        let gyro = state
            .omega_body_rad_s
            .cross(i_mat * state.omega_body_rad_s + state.h_rw_body_nms);
        let tau_rw = clamp_vec_norm(i_mat * (1.80 * err_body - 2.60 * omega_err) + gyro, 8.0);
        PlantStageWrench {
            main_thrust_body_n: DVec3::new(0.0, main_f, 0.0),
            main_exhaust_vel_m_s: self.main_exhaust_vel_m_s,
            rcs_force_body_n: clamped_rcs * m_cur,
            rcs_exhaust_vel_m_s: SERVICER_RCS_EXHAUST_VEL_M_S,
            env_force_body_n: DVec3::ZERO,
            ext_torque_body_nm: DVec3::ZERO,
            rw_torque_cmd_body_nm: tau_rw,
            stage_audit: PropagationAudit::default(),
        }
    }
}

pub(super) fn run_terminal_corridor_closure(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    total_duration_s: f64,
) -> Result<(), ScenarioError> {
    let dt_s = 1.0_f64;
    let max_steps = (total_duration_s / dt_s) as u32 + 180;
    let burn_tols = orbital_burn_tols();
    let t_start = acc.epoch;
    let d_entry = vec_norm(
        standoff_cg_point(&acc.hst, ctx.hst_port, ctx.serv_port, STANDOFF_DIST_M)
            - acc.serv.pos_rel_icrf_m,
    );
    let dv_entry = vec_norm(acc.hst.vel_rel_icrf_m_s - acc.serv.vel_rel_icrf_m_s);

    let mut step = 0_u32;
    while step < max_steps {
        let elapsed = acc.epoch.signed_offset_seconds_from(t_start);
        let gate = measure_capture(&acc.hst, ctx.hst_port, &acc.serv, ctx.serv_port);
        if elapsed >= 0.75 * total_duration_s
            && gate.axial_gap_m >= 0.01
            && gate.axial_gap_m <= 0.06
            && gate.radial_offset_m <= 0.03
            && gate.closing_speed_m_s <= 0.08
            && check_apas95_capture_gate(&acc.hst, ctx.hst_port, &acc.serv, ctx.serv_port).is_ok()
        {
            return Ok(());
        }
        let rcs_acc = terminal_rcs_accel(ctx, acc, elapsed, total_duration_s)?;
        let q_hst = quat_normalize_portable(acc.hst.q_body_to_icrf);
        let desired_y = quat_rotate_vec_portable(q_hst, DVec3::Y);
        let mut law = make_law(ctx, 0.0, desired_y, rcs_acc);
        law.desired_omega_icrf = quat_rotate_vec_portable(q_hst, acc.hst.omega_body_rad_s);
        acc.step_both(ctx, dt_s, &burn_tols, &law)?;
        step = step.wrapping_add(1);
    }
    let gate = measure_capture(&acc.hst, ctx.hst_port, &acc.serv, ctx.serv_port);
    Err(mission_err(&format!(
        "terminal closure failed APAS-95 gate (entry d={d_entry:.1}m dv={dv_entry:.2}m/s dv_tot={:.2}): axial={:.4}m radial={:.4}m speed={:.4}m/s ang={:.4}deg",
        acc.dv_total,
        gate.axial_gap_m,
        gate.radial_offset_m,
        gate.closing_speed_m_s,
        gate.alignment_error_deg
    )))
}

fn terminal_rcs_accel(
    ctx: &RdvContext<'_>,
    acc: &RdvAccumulator,
    elapsed_s: f64,
    total_duration_s: f64,
) -> Result<DVec3, ScenarioError> {
    let q_hst = quat_normalize_portable(acc.hst.q_body_to_icrf);
    let q_serv = quat_normalize_portable(acc.serv.q_body_to_icrf);
    let na = quat_rotate_vec_portable(q_hst, ctx.hst_port.outward_axis_body);
    let pa = acc.hst.pos_rel_icrf_m + quat_rotate_vec_portable(q_hst, ctx.hst_port.pos_body_m);

    let split = 0.80 * total_duration_s;
    let (des_gap, des_rate) = if elapsed_s < split {
        let u = (elapsed_s / split.max(1.0)).clamp(0.0, 1.0);
        let s = u * u * (3.0 - 2.0 * u);
        let ds = 6.0 * u * (1.0 - u) / split.max(1.0);
        (
            STANDOFF_DIST_M * (1.0 - s) + 2.0 * s,
            -(STANDOFF_DIST_M - 2.0) * ds,
        )
    } else {
        let rem = (total_duration_s - split).max(1.0);
        let u = ((elapsed_s - split) / rem).clamp(0.0, 1.0);
        let s = u * u * (3.0 - 2.0 * u);
        let ds = 6.0 * u * (1.0 - u) / rem;
        (2.0 * (1.0 - s) + 0.035 * s, -(2.0 - 0.035) * ds)
    };

    let serv_off = quat_rotate_vec_portable(q_serv, ctx.serv_port.pos_body_m);
    let r_des = pa + na * des_gap - serv_off;
    let v_des = acc.hst.vel_rel_icrf_m_s + na * des_rate;
    let a_grav_hst = ctx.force_model.relative_gravitational_accel_icrf(
        acc.hst.primary_body,
        acc.hst.pos_rel_icrf_m,
        acc.epoch,
        &ctx.solar.ephemeris,
        &ctx.solar.orientation,
    )?;
    let a_grav_serv = ctx.force_model.relative_gravitational_accel_icrf(
        acc.serv.primary_body,
        acc.serv.pos_rel_icrf_m,
        acc.epoch,
        &ctx.solar.ephemeris,
        &ctx.solar.orientation,
    )?;

    let pos_err = r_des - acc.serv.pos_rel_icrf_m;
    let d_err = vec_norm(pos_err);
    let v_brake = libm::sqrt(0.75 * SERVICER_RCS_MAX_ACCEL_M_S2 * d_err);
    let v_app = (0.35 * d_err).min(v_brake).min(12.0);
    let v_cmd = v_des + unit_or(pos_err, DVec3::ZERO) * v_app;
    Ok((a_grav_hst - a_grav_serv) + 1.1 * (v_cmd - acc.serv.vel_rel_icrf_m_s))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn mate_and_verify_momentum(
    acc: &RdvAccumulator,
    hst_mass: &MassPropertiesModel,
    hst_port: &Apas95PortSpec,
    serv_mass: &MassPropertiesModel,
    serv_port: &Apas95PortSpec,
    rdv_prop_consumed_kg: f64,
    capture_metrics: ShortlistCaptureMetrics,
    ep_prop_remaining_kg: f64,
    kick_prop_remaining_kg: f64,
) -> Result<RendezvousOutcome, ScenarioError> {
    let (mated_raw, mated_mass_raw, dock_record) = dock_vessels_conserving_momentum(
        VesselId(20_580),
        &acc.hst,
        hst_mass,
        hst_port,
        VesselId(2),
        &acc.serv,
        serv_mass,
        serv_port,
    )?;
    let (dock_rel_dp, dock_rel_dh) = relative_momentum_residuals(
        (&acc.hst, hst_mass),
        Some((&acc.serv, serv_mass)),
        (&mated_raw, &mated_mass_raw),
        None,
    );
    if dock_rel_dp >= 1.0e-13 || dock_rel_dh >= 1.0e-13 {
        return Err(mission_err(&format!(
            "docking momentum residual exceeded 1e-13: dP={dock_rel_dp:.3e}, dH={dock_rel_dh:.3e}"
        )));
    }
    let prop_for_ode = acc.serv.propellant_mass_kg.max(0.0);
    let mated_mass = MassPropertiesModel {
        dry_mass_kg: (mated_mass_raw.dry_mass_kg - prop_for_ode).max(1.0),
        ..mated_mass_raw
    };
    let mated_state = ContinuousPlantState {
        propellant_mass_kg: prop_for_ode,
        ..mated_raw
    };
    Ok(RendezvousOutcome {
        epoch: acc.epoch,
        rdv_dv_m_s: acc.dv_total,
        rdv_prop_consumed_kg,
        capture_metrics,
        dock_rel_dp,
        dock_rel_dh,
        dock_record,
        mated_state,
        mated_mass,
        ep_prop_remaining_kg,
        kick_prop_remaining_kg,
        mass_conservation_exempt: acc.exempt,
    })
}

pub(super) fn measure_capture(
    state_a: &ContinuousPlantState,
    port_a: &Apas95PortSpec,
    state_b: &ContinuousPlantState,
    port_b: &Apas95PortSpec,
) -> ShortlistCaptureMetrics {
    let pa = state_a.pos_rel_icrf_m
        + quat_rotate_vec_portable(state_a.q_body_to_icrf, port_a.pos_body_m);
    let pb = state_b.pos_rel_icrf_m
        + quat_rotate_vec_portable(state_b.q_body_to_icrf, port_b.pos_body_m);
    let na = unit_or(
        quat_rotate_vec_portable(state_a.q_body_to_icrf, port_a.outward_axis_body),
        DVec3::NEG_Y,
    );
    let nb = unit_or(
        quat_rotate_vec_portable(state_b.q_body_to_icrf, port_b.outward_axis_body),
        DVec3::Y,
    );
    let delta = pb - pa;
    let axial_gap_m = delta.dot(na);
    let radial_offset_m = vec_norm(delta - axial_gap_m * na);
    let va = state_a.vel_rel_icrf_m_s
        + quat_rotate_vec_portable(
            state_a.q_body_to_icrf,
            state_a.omega_body_rad_s.cross(port_a.pos_body_m),
        );
    let vb = state_b.vel_rel_icrf_m_s
        + quat_rotate_vec_portable(
            state_b.q_body_to_icrf,
            state_b.omega_body_rad_s.cross(port_b.pos_body_m),
        );
    let closing_speed_m_s = vec_norm(vb - va);
    let alignment_error_deg = libm::acos((-na.dot(nb)).clamp(-1.0, 1.0)).to_degrees();
    let wa = quat_rotate_vec_portable(state_a.q_body_to_icrf, state_a.omega_body_rad_s);
    let wb = quat_rotate_vec_portable(state_b.q_body_to_icrf, state_b.omega_body_rad_s);
    ShortlistCaptureMetrics {
        axial_gap_m,
        radial_offset_m,
        closing_speed_m_s,
        alignment_error_deg,
        rel_omega_deg_s: vec_norm(wb - wa).to_degrees(),
    }
}

pub(super) fn predict_hst_state(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    hst_mass: &MassPropertiesModel,
    hst_loads: &sim_orbital::EnvironmentLoads,
    t0: TdbEpoch,
    hst: &ContinuousPlantState,
    dt_s: f64,
) -> Result<ContinuousPlantState, ScenarioError> {
    let env_law = sim_orbital::EnvironmentLaw {
        inner: &CoastControlLaw,
        loads: hst_loads,
        context: sim_orbital::EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            hst_mass,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let out = propagate_plant_interval(
        hst,
        t0,
        t0.advanced_seconds(dt_s),
        None,
        &orbital_coast_tols(),
        hst_mass,
        PropellantMode::FiniteVariableMass,
        HST_RW_MODE,
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
    )?;
    Ok(out.final_state)
}

pub(super) fn standoff_cg_point(
    hst: &ContinuousPlantState,
    hst_port: &Apas95PortSpec,
    serv_port: &Apas95PortSpec,
    dist_m: f64,
) -> DVec3 {
    let q_hst = quat_normalize_portable(hst.q_body_to_icrf);
    let pa = hst.pos_rel_icrf_m + quat_rotate_vec_portable(q_hst, hst_port.pos_body_m);
    let na = quat_rotate_vec_portable(q_hst, hst_port.outward_axis_body);
    pa + na * dist_m - quat_rotate_vec_portable(q_hst, serv_port.pos_body_m)
}

pub(super) fn burn_prograde_impulse(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    target_dv_m_s: f64,
) -> Result<(), ScenarioError> {
    let burn_tols = orbital_burn_tols();
    let mut rem_dv = target_dv_m_s.max(0.0);
    for _ in 0..80_u32 {
        if rem_dv <= 0.02 {
            break;
        }
        let dir = unit_or(acc.serv.vel_rel_icrf_m_s, DVec3::Y);
        let nose =
            quat_rotate_vec_portable(quat_normalize_portable(acc.serv.q_body_to_icrf), DVec3::Y);
        let max_a =
            (ctx.rdv_thrust_n / ctx.serv_mass.total_mass_kg(acc.serv.propellant_mass_kg)).min(1.5);
        let cmd_a = if angle_between_units_rad(nose, dir) > 0.08 {
            0.0
        } else {
            (rem_dv / 0.5).min(max_a)
        };
        let dt = if cmd_a == 0.0 {
            2.0
        } else {
            (rem_dv / cmd_a).clamp(0.2, 2.0)
        };
        let dv_before = acc.dv_total;
        acc.step_both(ctx, dt, &burn_tols, &make_law(ctx, cmd_a, dir, DVec3::ZERO))?;
        rem_dv -= (acc.dv_total - dv_before).max(0.0);
    }
    Ok(())
}

pub(super) fn coast_until_phase_lag_deg(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    target_lag_deg: f64,
) -> Result<(), ScenarioError> {
    for _ in 0..120_u32 {
        let h_hat = unit_or(
            acc.hst.pos_rel_icrf_m.cross(acc.hst.vel_rel_icrf_m_s),
            DVec3::Z,
        );
        let u_hst = unit_or(acc.hst.pos_rel_icrf_m, DVec3::X);
        let u_serv = unit_or(acc.serv.pos_rel_icrf_m, DVec3::X);
        let sin_lag = u_serv.cross(u_hst).dot(h_hat);
        let cos_lag = u_serv.dot(u_hst);
        let lag_deg = libm::atan2(sin_lag, cos_lag).to_degrees();
        if lag_deg <= target_lag_deg {
            break;
        }
        let dt = ((lag_deg - target_lag_deg) / 0.00035).clamp(10.0, 120.0);
        coast_both(ctx, acc, dt)?;
    }
    Ok(())
}
