//! Phase 1 (coplanar phasing + Lambert / low-thrust rendezvous) and Phase 2 (`APAS-95` mate)
//! for [`crate::ParametricServicerSpec`] servicer vehicles.

use glam::DVec3;
use sim_orbital::{
    Apas95PortSpec, BuiltinSolarSystem2026_2028, CoastControlLaw, ContinuousPlantState,
    DockedAssemblyRecord, ForceModel, MassPropertiesModel, ReactionWheelMode,
    STANDARD_GRAVITY_G0_M_S2, TdbEpoch, check_apas95_capture_gate, clamp_vec_norm,
    quat_normalize_portable, quat_rotate_vec_portable, solve_lambert_universal,
};

use super::{
    catalog::ShortlistServicerBuild,
    physics_math::{
        EARTH_MU_M3_S2, HST_RW_MODE, angle_between_units_rad, coplanar_lower_phasing_state,
        mission_err, orbital_burn_tols, orbital_coast_tols, propagate_finite_with_env,
        servicer_env_loads, servicer_mass_model, unit_or, vec_norm,
    },
    terminal_dock::{
        SERVICER_RCS_MAX_ACCEL_M_S2, STANDOFF_DIST_M, ServicerRdvLaw, burn_prograde_impulse,
        coast_until_phase_lag_deg, mate_and_verify_momentum, measure_capture, predict_hst_state,
        run_terminal_corridor_closure, standoff_cg_point,
    },
};
use crate::{ParametricServicerSpec, ScenarioError};

const SERVICER_RW_MODE: ReactionWheelMode = ReactionWheelMode::ConserveMomentum {
    h_max_nms: 120.0,
    tau_max_nm: 8.0,
};
const SERVICER_NOSE_PORT_OFFSET_M: f64 = 1.25;

/// Measured `APAS-95` soft-capture port metrics at mate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShortlistCaptureMetrics {
    /// Axial port gap (`m`, in `[0.0, 0.12]`).
    pub axial_gap_m: f64,
    /// Lateral radial misalignment (`m`, `<= 0.15`).
    pub radial_offset_m: f64,
    /// Relative closing speed (`m/s`, `<= 0.35`).
    pub closing_speed_m_s: f64,
    /// Antiparallel angular alignment error (`deg`, `<= 5.0`).
    pub alignment_error_deg: f64,
    /// Relative angular rate (`deg/s`, `<= 1.5`).
    pub rel_omega_deg_s: f64,
}

/// Output of Phase 1–2 rendezvous and rigid momentum-conserving docking.
pub(super) struct RendezvousOutcome {
    pub(super) epoch: TdbEpoch,
    pub(super) rdv_dv_m_s: f64,
    pub(super) rdv_prop_consumed_kg: f64,
    pub(super) capture_metrics: ShortlistCaptureMetrics,
    pub(super) dock_rel_dp: f64,
    pub(super) dock_rel_dh: f64,
    pub(super) dock_record: DockedAssemblyRecord,
    pub(super) mated_state: ContinuousPlantState,
    pub(super) mated_mass: MassPropertiesModel,
    pub(super) ep_prop_remaining_kg: f64,
    pub(super) kick_prop_remaining_kg: f64,
    pub(super) mass_conservation_exempt: bool,
}

pub(super) struct RdvContext<'a> {
    pub(super) solar: &'a BuiltinSolarSystem2026_2028,
    pub(super) force_model: &'a ForceModel,
    pub(super) hst_mass: &'a MassPropertiesModel,
    pub(super) hst_port: &'a Apas95PortSpec,
    pub(super) hst_loads: &'a sim_orbital::EnvironmentLoads,
    pub(super) serv_mass: &'a MassPropertiesModel,
    pub(super) serv_port: &'a Apas95PortSpec,
    pub(super) serv_loads: &'a sim_orbital::EnvironmentLoads,
    pub(super) rdv_thrust_n: f64,
    pub(super) rdv_exhaust_vel_m_s: f64,
}

pub(super) struct RdvAccumulator {
    pub(super) epoch: TdbEpoch,
    pub(super) hst: ContinuousPlantState,
    pub(super) serv: ContinuousPlantState,
    pub(super) dv_total: f64,
    pub(super) peak_accel: f64,
    pub(super) exempt: bool,
}

impl RdvAccumulator {
    pub(super) fn step_both(
        &mut self,
        ctx: &RdvContext<'_>,
        dt_s: f64,
        tols: &sim_orbital::Dop853Tolerances,
        law: &ServicerRdvLaw,
    ) -> Result<(), ScenarioError> {
        let (t_next, hst_next, _, _, hst_ex) = propagate_finite_with_env(
            ctx.solar,
            ctx.force_model,
            self.epoch,
            dt_s,
            &self.hst,
            ctx.hst_mass,
            ctx.hst_loads,
            HST_RW_MODE,
            tols,
            &CoastControlLaw,
        )?;
        let (_, serv_next, dv, peak, serv_ex) = propagate_finite_with_env(
            ctx.solar,
            ctx.force_model,
            self.epoch,
            dt_s,
            &self.serv,
            ctx.serv_mass,
            ctx.serv_loads,
            SERVICER_RW_MODE,
            tols,
            law,
        )?;
        self.epoch = t_next;
        self.hst = hst_next;
        self.serv = serv_next;
        self.dv_total += dv;
        self.peak_accel = self.peak_accel.max(peak);
        self.exempt |= hst_ex || serv_ex;
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_shortlist_rendezvous_and_dock(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    t0: TdbEpoch,
    initial_hst: &ContinuousPlantState,
    hst_mass: &MassPropertiesModel,
    hst_port: &Apas95PortSpec,
    hst_loads: &sim_orbital::EnvironmentLoads,
    build: &ShortlistServicerBuild,
) -> Result<RendezvousOutcome, ScenarioError> {
    let spec = &build.spec;
    let is_bimodal = spec.propulsion_kind.is_bimodal() && spec.secondary_kick_thrust_n > 0.0;
    let (rdv_thrust_n, rdv_isp_s) = if is_bimodal {
        (spec.secondary_kick_thrust_n, spec.secondary_kick_isp_s)
    } else {
        (spec.nominal_thrust_n, spec.isp_s)
    };
    let init_prop = if is_bimodal {
        spec.secondary_kick_propellant_kg
    } else {
        spec.propellant_capacity_kg
    };
    let serv_mass = servicer_mass_model(spec);
    let serv_port =
        Apas95PortSpec::standard(DVec3::new(0.0, SERVICER_NOSE_PORT_OFFSET_M, 0.0), DVec3::Y);
    let serv_loads = servicer_env_loads(spec);
    let ctx = RdvContext {
        solar,
        force_model,
        hst_mass,
        hst_port,
        hst_loads,
        serv_mass: &serv_mass,
        serv_port: &serv_port,
        serv_loads: &serv_loads,
        rdv_thrust_n,
        rdv_exhaust_vel_m_s: rdv_isp_s * STANDARD_GRAVITY_G0_M_S2,
    };
    let (alt_offset_m, phase_lag_deg) = if rdv_thrust_n >= 20.0 {
        (25_000.0, 1.0)
    } else {
        let t_orb = sim_hst::hst_orbit_summary(initial_hst).period_s;
        let a_ep = rdv_thrust_n / spec.launch_wet_mass_kg().max(1.0);
        let r0 = vec_norm(initial_hst.pos_rel_icrf_m);
        let v0 = vec_norm(initial_hst.vel_rel_icrf_m_s).max(1.0);
        let alt = (2.0 * r0 * (a_ep * t_orb) / v0).clamp(2_000.0, 8_000.0);
        (alt, 0.40)
    };
    let mut acc = RdvAccumulator {
        epoch: t0,
        hst: *initial_hst,
        serv: coplanar_lower_phasing_state(initial_hst, alt_offset_m, phase_lag_deg, init_prop),
        dv_total: 0.0,
        peak_accel: 0.0,
        exempt: false,
    };
    run_phasing_and_capture(&ctx, &mut acc, alt_offset_m, spec)?;
    let rdv_prop_consumed_kg = (init_prop - acc.serv.propellant_mass_kg).max(0.0);
    let (ep_rem, kick_rem) = if is_bimodal {
        (
            spec.propellant_capacity_kg,
            acc.serv.propellant_mass_kg.max(0.0),
        )
    } else {
        (acc.serv.propellant_mass_kg.max(0.0), 0.0)
    };
    mate_and_verify_momentum(
        &acc,
        hst_mass,
        hst_port,
        &serv_mass,
        &serv_port,
        rdv_prop_consumed_kg,
        measure_capture(&acc.hst, hst_port, &acc.serv, &serv_port),
        ep_rem,
        kick_rem,
    )
}

fn run_phasing_and_capture(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    alt_offset_m: f64,
    spec: &ParametricServicerSpec,
) -> Result<(), ScenarioError> {
    if ctx.rdv_thrust_n >= 20.0 {
        run_impulsive_lambert_phasing(ctx, acc)?;
    } else {
        run_low_thrust_phasing(ctx, acc, alt_offset_m, spec)?;
    }
    run_terminal_corridor_closure(ctx, acc, 220.0)?;
    if acc.dv_total > spec.solo_rendezvous_dv_m_s {
        return Err(mission_err(&format!(
            "{} rendezvous dv {:.2} m/s exceeded solo budget {:.1} m/s",
            spec.name, acc.dv_total, spec.solo_rendezvous_dv_m_s
        )));
    }
    check_apas95_capture_gate(&acc.hst, ctx.hst_port, &acc.serv, ctx.serv_port)?;
    Ok(())
}

fn run_impulsive_lambert_phasing(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
) -> Result<(), ScenarioError> {
    coast_until_phase_lag_deg(ctx, acc, 0.49)?;
    let r_serv = vec_norm(acc.serv.pos_rel_icrf_m);
    let v_serv = vec_norm(acc.serv.vel_rel_icrf_m_s);
    let r_hst = vec_norm(acc.hst.pos_rel_icrf_m);
    let dv_hoh = 0.25 * v_serv * ((r_hst - r_serv).max(1_000.0) / r_serv);
    burn_prograde_impulse(ctx, acc, dv_hoh)?;
    coast_both(ctx, acc, 2_790.0)?;
    burn_prograde_impulse(ctx, acc, dv_hoh)?;

    let transfer_s = 700.0_f64;
    let t_arrival = acc.epoch.advanced_seconds(transfer_s);
    let hst_arr = predict_hst_state(
        ctx.solar,
        ctx.force_model,
        ctx.hst_mass,
        ctx.hst_loads,
        acc.epoch,
        &acc.hst,
        transfer_s,
    )?;
    let aim = standoff_cg_point(&hst_arr, ctx.hst_port, ctx.serv_port, STANDOFF_DIST_M);
    let sol_0 = solve_lambert_universal(
        acc.serv.pos_rel_icrf_m,
        aim,
        transfer_s,
        EARTH_MU_M3_S2,
        false,
    )?;
    let slew_dir = unit_or(sol_0.v1_m_s - acc.serv.vel_rel_icrf_m_s, DVec3::Y);
    acc.step_both(
        ctx,
        10.0,
        &orbital_burn_tols(),
        &make_law(ctx, 0.0, slew_dir, DVec3::ZERO),
    )?;
    execute_lambert_burn(ctx, acc, t_arrival, aim, 1.5)?;
    let dv_arr_est = vec_norm(hst_arr.vel_rel_icrf_m_s - acc.serv.vel_rel_icrf_m_s);
    let a_est = (ctx.rdv_thrust_n / ctx.serv_mass.total_mass_kg(acc.serv.propellant_mass_kg))
        .clamp(0.05, 1.5);
    let lead_s = (0.5 * (dv_arr_est / a_est)).clamp(4.0, 45.0);
    let rem_coast = (t_arrival.signed_offset_seconds_from(acc.epoch) - lead_s - 20.0).max(0.0);
    coast_both(ctx, acc, rem_coast)?;
    let pre_slew_s = (t_arrival.signed_offset_seconds_from(acc.epoch) - lead_s).clamp(0.0, 20.0);
    if pre_slew_s > 0.0 {
        let match_dir = unit_or(
            hst_arr.vel_rel_icrf_m_s - acc.serv.vel_rel_icrf_m_s,
            DVec3::Y,
        );
        acc.step_both(
            ctx,
            pre_slew_s,
            &orbital_coast_tols(),
            &make_law(ctx, 0.0, match_dir, DVec3::ZERO),
        )?;
    }
    execute_arrival_velocity_match(ctx, acc, 1.5)?;
    Ok(())
}

fn execute_arrival_velocity_match(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    accel_cap_m_s2: f64,
) -> Result<(), ScenarioError> {
    let burn_tols = orbital_burn_tols();
    for _ in 0..200_u32 {
        let dv_vec = acc.hst.vel_rel_icrf_m_s - acc.serv.vel_rel_icrf_m_s;
        let dv_mag = vec_norm(dv_vec);
        if dv_mag <= 0.12 {
            break;
        }
        let dir = dv_vec / dv_mag;
        let nose =
            quat_rotate_vec_portable(quat_normalize_portable(acc.serv.q_body_to_icrf), DVec3::Y);
        let max_a = (ctx.rdv_thrust_n / ctx.serv_mass.total_mass_kg(acc.serv.propellant_mass_kg))
            .min(accel_cap_m_s2);
        let cmd_a = if angle_between_units_rad(nose, dir) > 0.10 {
            0.0
        } else {
            (dv_mag / 0.5).min(max_a)
        };
        let dt = if cmd_a == 0.0 {
            2.0
        } else {
            (dv_mag / cmd_a).clamp(0.2, 2.0)
        };
        acc.step_both(ctx, dt, &burn_tols, &make_law(ctx, cmd_a, dir, DVec3::ZERO))?;
    }
    Ok(())
}

fn run_low_thrust_phasing(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    alt_offset_m: f64,
    spec: &ParametricServicerSpec,
) -> Result<(), ScenarioError> {
    let a_hst = sim_hst::hst_orbit_summary(&acc.hst).semi_major_axis_m;
    let v_hst = libm::sqrt(EARTH_MU_M3_S2 / a_hst.max(1.0));
    let n_hst = libm::sqrt(EARTH_MU_M3_S2 / (a_hst * a_hst * a_hst));
    let r_serv = a_hst - alt_offset_m;
    let n_serv = libm::sqrt(EARTH_MU_M3_S2 / (r_serv * r_serv * r_serv));
    let dn = (n_serv - n_hst).max(1.0e-9);
    let dv_raise = 0.5 * v_hst * (alt_offset_m / a_hst);
    let t_burn = (dv_raise / (ctx.rdv_thrust_n / spec.launch_wet_mass_kg().max(1.0))).max(60.0);
    let target_lag_deg = (0.5 * dn * t_burn + 300.0 / a_hst).to_degrees();
    coast_until_phase_lag_deg(ctx, acc, target_lag_deg)?;

    let chunks = 60_u32;
    let dt_chunk = t_burn / f64::from(chunks);
    for _ in 0..chunks {
        let dir = unit_or(acc.serv.vel_rel_icrf_m_s, DVec3::Y);
        let a_cmd = ctx.rdv_thrust_n / ctx.serv_mass.total_mass_kg(acc.serv.propellant_mass_kg);
        acc.step_both(
            ctx,
            dt_chunk,
            &orbital_coast_tols(),
            &make_law(ctx, a_cmd, dir, DVec3::ZERO),
        )?;
    }

    let intercept_s = 1_500.0_f64;
    let t_arrival = acc.epoch.advanced_seconds(intercept_s);
    let hst_arr = predict_hst_state(
        ctx.solar,
        ctx.force_model,
        ctx.hst_mass,
        ctx.hst_loads,
        acc.epoch,
        &acc.hst,
        intercept_s,
    )?;
    let aim = standoff_cg_point(&hst_arr, ctx.hst_port, ctx.serv_port, STANDOFF_DIST_M);
    for gate_s in [600.0_f64, 180.0_f64] {
        execute_rcs_lambert_trim(ctx, acc, t_arrival, aim)?;
        let rem = (t_arrival.signed_offset_seconds_from(acc.epoch) - gate_s).max(0.0);
        coast_both(ctx, acc, rem)?;
    }
    execute_rcs_lambert_trim(ctx, acc, t_arrival, aim)?;
    let rem_end = t_arrival.signed_offset_seconds_from(acc.epoch).max(0.0);
    coast_both(ctx, acc, rem_end)?;
    execute_rcs_velocity_match(ctx, acc)?;
    Ok(())
}

fn execute_rcs_velocity_match(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
) -> Result<(), ScenarioError> {
    let dt = 1.0_f64;
    let burn_tols = orbital_burn_tols();
    let hst_y = quat_rotate_vec_portable(quat_normalize_portable(acc.hst.q_body_to_icrf), DVec3::Y);
    for _ in 0..200_u32 {
        let dv_vec = acc.hst.vel_rel_icrf_m_s - acc.serv.vel_rel_icrf_m_s;
        if vec_norm(dv_vec) <= 0.12 {
            break;
        }
        let rcs_acc = clamp_vec_norm(dv_vec / dt, SERVICER_RCS_MAX_ACCEL_M_S2);
        acc.step_both(ctx, dt, &burn_tols, &make_law(ctx, 0.0, hst_y, rcs_acc))?;
    }
    Ok(())
}

fn execute_rcs_lambert_trim(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    t_arrival: TdbEpoch,
    aim: DVec3,
) -> Result<(), ScenarioError> {
    let tof = t_arrival.signed_offset_seconds_from(acc.epoch);
    if tof <= 15.0 {
        return Ok(());
    }
    let sol = solve_lambert_universal(acc.serv.pos_rel_icrf_m, aim, tof, EARTH_MU_M3_S2, false)?;
    let mut dv_rem = sol.v1_m_s - acc.serv.vel_rel_icrf_m_s;
    let burn_tols = orbital_burn_tols();
    for _ in 0..240_u32 {
        let mag = vec_norm(dv_rem);
        if mag <= 0.01 || t_arrival.signed_offset_seconds_from(acc.epoch) <= 10.0 {
            break;
        }
        let dt = (mag / SERVICER_RCS_MAX_ACCEL_M_S2).clamp(0.1, 2.0);
        let rcs_acc = clamp_vec_norm(dv_rem / dt, SERVICER_RCS_MAX_ACCEL_M_S2);
        let hst_y =
            quat_rotate_vec_portable(quat_normalize_portable(acc.hst.q_body_to_icrf), DVec3::Y);
        acc.step_both(ctx, dt, &burn_tols, &make_law(ctx, 0.0, hst_y, rcs_acc))?;
        dv_rem -= rcs_acc * dt;
    }
    Ok(())
}

fn execute_lambert_burn(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    t_arrival: TdbEpoch,
    aim: DVec3,
    accel_cap_m_s2: f64,
) -> Result<(), ScenarioError> {
    let burn_tols = orbital_burn_tols();
    for _ in 0..200_u32 {
        let tof = t_arrival.signed_offset_seconds_from(acc.epoch);
        if tof <= 5.0 {
            break;
        }
        let sol =
            solve_lambert_universal(acc.serv.pos_rel_icrf_m, aim, tof, EARTH_MU_M3_S2, false)?;
        let dv_vec = sol.v1_m_s - acc.serv.vel_rel_icrf_m_s;
        let dv_mag = vec_norm(dv_vec);
        if dv_mag <= 0.03 {
            break;
        }
        let dir = dv_vec / dv_mag;
        let nose =
            quat_rotate_vec_portable(quat_normalize_portable(acc.serv.q_body_to_icrf), DVec3::Y);
        let max_a = (ctx.rdv_thrust_n / ctx.serv_mass.total_mass_kg(acc.serv.propellant_mass_kg))
            .min(accel_cap_m_s2);
        let cmd_a = if angle_between_units_rad(nose, dir) > 0.10 {
            0.0
        } else {
            (dv_mag / 0.5).min(max_a)
        };
        let dt = if cmd_a == 0.0 {
            2.0
        } else {
            (dv_mag / cmd_a).clamp(0.25, 2.0)
        };
        acc.step_both(ctx, dt, &burn_tols, &make_law(ctx, cmd_a, dir, DVec3::ZERO))?;
    }
    Ok(())
}

pub(super) fn coast_both(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    duration_s: f64,
) -> Result<(), ScenarioError> {
    if duration_s <= 0.0 {
        return Ok(());
    }
    let hst_y = quat_rotate_vec_portable(quat_normalize_portable(acc.hst.q_body_to_icrf), DVec3::Y);
    acc.step_both(
        ctx,
        duration_s,
        &orbital_coast_tols(),
        &make_law(ctx, 0.0, hst_y, DVec3::ZERO),
    )
}

pub(super) fn make_law(
    ctx: &RdvContext<'_>,
    commanded_main_accel_m_s2: f64,
    desired_body_y_icrf: DVec3,
    desired_rcs_accel_icrf_m_s2: DVec3,
) -> ServicerRdvLaw {
    ServicerRdvLaw {
        serv_mass: *ctx.serv_mass,
        main_thrust_n: ctx.rdv_thrust_n,
        main_exhaust_vel_m_s: ctx.rdv_exhaust_vel_m_s,
        commanded_main_accel_m_s2,
        desired_body_y_icrf,
        desired_omega_icrf: DVec3::ZERO,
        desired_rcs_accel_icrf_m_s2,
    }
}
