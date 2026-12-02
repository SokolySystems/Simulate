//! Phase 1 (coplanar phasing + Lambert transfer + `-Y` capture corridor closure)
//! and Phase 2 (`APAS-95` soft capture & momentum-conserving rigid mate).

use glam::DVec3;
use sim_orbital::{
    Apas95PortSpec, BuiltinSolarSystem2026_2028, CoastControlLaw, ContinuousPlantState,
    DockedAssemblyRecord, FOUR_G_PROPER_ACCEL_M_S2, ForceModel, MassPropertiesModel,
    ReactionWheelMode, TdbEpoch, VesselId, check_apas95_capture_gate,
    dock_vessels_conserving_momentum, propagate_plant_interval, quat_normalize_portable,
    quat_rotate_vec_portable, solve_lambert_universal,
};
use sim_raketa::raketa_default_rw_mode;

use super::{
    HstReboostConfig, HstReboostPhase, HstReboostPhaseSummary,
    control::{RaketaRendezvousLaw, orbital_burn_tols, orbital_coast_tols, propagate_with_env},
    orbit_math::{
        Apas95GateMetrics, EARTH_MU_M3_S2, angle_between_units_rad, coplanar_lower_phasing_state,
        measure_apas95_gate, mission_err, relative_momentum_residuals, unit_or, vec_norm,
    },
};
use crate::ScenarioError;

const HST_RW_MODE: ReactionWheelMode = ReactionWheelMode::ConserveMomentum {
    h_max_nms: 250.0,
    tau_max_nm: 1.5,
};
const STANDOFF_DIST_M: f64 = 120.0;
const SLEW_TIME_S: f64 = 12.0;

struct RdvContext<'a> {
    solar: &'a BuiltinSolarSystem2026_2028,
    force_model: &'a ForceModel,
    hst_mass: &'a MassPropertiesModel,
    hst_port: &'a Apas95PortSpec,
    hst_loads: &'a sim_orbital::EnvironmentLoads,
    rak_mass: &'a MassPropertiesModel,
    rak_port: &'a Apas95PortSpec,
    rak_loads: &'a sim_orbital::EnvironmentLoads,
}

struct RdvAccumulator {
    epoch: TdbEpoch,
    hst: ContinuousPlantState,
    rak: ContinuousPlantState,
    dv_total: f64,
    peak_accel: f64,
}

impl RdvAccumulator {
    fn step_both(
        &mut self,
        ctx: &RdvContext<'_>,
        dt_s: f64,
        tols: &sim_orbital::Dop853Tolerances,
        rak_law: &RaketaRendezvousLaw,
    ) -> Result<(), ScenarioError> {
        let (t_next, hst_next, _, _) = propagate_with_env(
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
        let (_, rak_next, dv, peak) = propagate_with_env(
            ctx.solar,
            ctx.force_model,
            self.epoch,
            dt_s,
            &self.rak,
            ctx.rak_mass,
            ctx.rak_loads,
            raketa_default_rw_mode(),
            tols,
            rak_law,
        )?;
        self.epoch = t_next;
        self.hst = hst_next;
        self.rak = rak_next;
        self.dv_total += dv;
        self.peak_accel = self.peak_accel.max(peak);
        Ok(())
    }
}

pub(super) fn execute_phasing_and_rendezvous(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    t0: TdbEpoch,
    initial_hst: &ContinuousPlantState,
    (hst_mass, hst_port, hst_loads): (
        &MassPropertiesModel,
        &Apas95PortSpec,
        &sim_orbital::EnvironmentLoads,
    ),
    (rak_mass, rak_port, rak_loads): (
        &MassPropertiesModel,
        &Apas95PortSpec,
        &sim_orbital::EnvironmentLoads,
    ),
    config: &HstReboostConfig,
) -> Result<
    (
        TdbEpoch,
        ContinuousPlantState,
        ContinuousPlantState,
        Apas95GateMetrics,
        HstReboostPhaseSummary,
    ),
    ScenarioError,
> {
    let ctx = RdvContext {
        solar,
        force_model,
        hst_mass,
        hst_port,
        hst_loads,
        rak_mass,
        rak_port,
        rak_loads,
    };
    let mut acc = RdvAccumulator {
        epoch: t0,
        hst: *initial_hst,
        rak: coplanar_lower_phasing_state(
            initial_hst,
            config.phasing_altitude_offset_m,
            config.initial_phase_lag_deg,
        ),
        dv_total: 0.0,
        peak_accel: 0.0,
    };

    let t_arrival = t0.advanced_seconds(config.phasing_transfer_duration_s);
    let hst_at_arrival =
        predict_hst_state(&ctx, t0, initial_hst, config.phasing_transfer_duration_s)?;
    let aim_standoff = standoff_cg_point(&hst_at_arrival, hst_port, rak_port, STANDOFF_DIST_M);

    run_lambert_transfer_phase(&ctx, &mut acc, t_arrival, aim_standoff)?;
    run_terminal_corridor_closure(&ctx, &mut acc, config.terminal_approach_duration_s)?;

    check_apas95_capture_gate(&acc.hst, hst_port, &acc.rak, rak_port)?;
    let gate = measure_apas95_gate(&acc.hst, hst_port, &acc.rak, rak_port);
    let summary = HstReboostPhaseSummary {
        phase: HstReboostPhase::Rendezvous,
        start_epoch: t0,
        end_epoch: acc.epoch,
        duration_s: acc.epoch.signed_offset_seconds_from(t0),
        delta_v_m_s: acc.dv_total,
        peak_proper_accel_m_s2: acc.peak_accel,
    };
    Ok((acc.epoch, acc.hst, acc.rak, gate, summary))
}

fn run_lambert_transfer_phase(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    t_arrival: TdbEpoch,
    aim_standoff: DVec3,
) -> Result<(), ScenarioError> {
    let tof_0 = t_arrival.signed_offset_seconds_from(acc.epoch);
    let sol_0 = solve_lambert_universal(
        acc.rak.pos_rel_icrf_m,
        aim_standoff,
        tof_0,
        EARTH_MU_M3_S2,
        false,
    )?;
    let slew_dir = unit_or(sol_0.v1_m_s - acc.rak.vel_rel_icrf_m_s, DVec3::Y);
    acc.step_both(
        ctx,
        SLEW_TIME_S,
        &orbital_burn_tols(),
        &RaketaRendezvousLaw {
            commanded_main_accel_m_s2: 0.0,
            max_proper_accel_m_s2: FOUR_G_PROPER_ACCEL_M_S2,
            desired_body_y_icrf: slew_dir,
            desired_omega_icrf: DVec3::ZERO,
            desired_rcs_accel_icrf_m_s2: DVec3::ZERO,
        },
    )?;

    execute_lambert_burn(ctx, acc, t_arrival, aim_standoff, 2.5)?;
    let mid_coast = 0.5 * t_arrival.signed_offset_seconds_from(acc.epoch);
    coast_both(ctx, acc, mid_coast)?;

    execute_lambert_burn(ctx, acc, t_arrival, aim_standoff, 1.0)?;
    let mcc2_coast = 0.75 * t_arrival.signed_offset_seconds_from(acc.epoch);
    coast_both(ctx, acc, mcc2_coast)?;

    execute_lambert_burn(ctx, acc, t_arrival, aim_standoff, 0.5)?;
    let rem_coast = t_arrival.signed_offset_seconds_from(acc.epoch);
    coast_both(ctx, acc, rem_coast)?;
    Ok(())
}

fn execute_lambert_burn(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    t_arrival: TdbEpoch,
    aim_standoff: DVec3,
    accel_m_s2: f64,
) -> Result<(), ScenarioError> {
    let burn_tols = orbital_burn_tols();
    for _ in 0..80_u32 {
        let tof = t_arrival.signed_offset_seconds_from(acc.epoch);
        if tof <= 5.0 {
            break;
        }
        let sol = solve_lambert_universal(
            acc.rak.pos_rel_icrf_m,
            aim_standoff,
            tof,
            EARTH_MU_M3_S2,
            false,
        )?;
        let dv_vec = sol.v1_m_s - acc.rak.vel_rel_icrf_m_s;
        let dv_mag = vec_norm(dv_vec);
        if dv_mag <= 0.03 {
            break;
        }
        let dir = dv_vec / dv_mag;
        let nose =
            quat_rotate_vec_portable(quat_normalize_portable(acc.rak.q_body_to_icrf), DVec3::Y);
        let cmd_a = if angle_between_units_rad(nose, dir) > 0.04 {
            0.0
        } else {
            (dv_mag / 0.5).min(accel_m_s2)
        };
        let dt = if cmd_a == 0.0 {
            4.0
        } else {
            (dv_mag / cmd_a).clamp(0.25, 2.0)
        };
        acc.step_both(
            ctx,
            dt,
            &burn_tols,
            &RaketaRendezvousLaw {
                commanded_main_accel_m_s2: cmd_a,
                max_proper_accel_m_s2: FOUR_G_PROPER_ACCEL_M_S2,
                desired_body_y_icrf: dir,
                desired_omega_icrf: DVec3::ZERO,
                desired_rcs_accel_icrf_m_s2: DVec3::ZERO,
            },
        )?;
    }
    Ok(())
}

fn coast_both(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    duration_s: f64,
) -> Result<(), ScenarioError> {
    if duration_s <= 0.0 {
        return Ok(());
    }
    let q_hst = quat_normalize_portable(acc.hst.q_body_to_icrf);
    let hst_y = quat_rotate_vec_portable(q_hst, DVec3::Y);
    acc.step_both(
        ctx,
        duration_s,
        &orbital_coast_tols(),
        &RaketaRendezvousLaw {
            commanded_main_accel_m_s2: 0.0,
            max_proper_accel_m_s2: FOUR_G_PROPER_ACCEL_M_S2,
            desired_body_y_icrf: hst_y,
            desired_omega_icrf: DVec3::ZERO,
            desired_rcs_accel_icrf_m_s2: DVec3::ZERO,
        },
    )
}

fn run_terminal_corridor_closure(
    ctx: &RdvContext<'_>,
    acc: &mut RdvAccumulator,
    total_duration_s: f64,
) -> Result<(), ScenarioError> {
    let dt_s = 1.0_f64;
    let max_steps = (total_duration_s / dt_s) as u32 + 60;
    let burn_tols = orbital_burn_tols();
    let t_start = acc.epoch;

    let mut step = 0_u32;
    while step < max_steps {
        let elapsed = acc.epoch.signed_offset_seconds_from(t_start);
        let gate = measure_apas95_gate(&acc.hst, ctx.hst_port, &acc.rak, ctx.rak_port);
        if elapsed >= 0.75 * total_duration_s
            && gate.axial_gap_m >= 0.01
            && gate.axial_gap_m <= 0.055
            && gate.radial_offset_m <= 0.03
            && gate.closing_speed_m_s <= 0.08
            && check_apas95_capture_gate(&acc.hst, ctx.hst_port, &acc.rak, ctx.rak_port).is_ok()
        {
            return Ok(());
        }

        let rcs_acc = terminal_rcs_accel(ctx, acc, elapsed, total_duration_s)?;
        let q_hst = quat_normalize_portable(acc.hst.q_body_to_icrf);
        let desired_y = quat_rotate_vec_portable(q_hst, DVec3::Y);
        let desired_omega = quat_rotate_vec_portable(q_hst, acc.hst.omega_body_rad_s);

        acc.step_both(
            ctx,
            dt_s,
            &burn_tols,
            &RaketaRendezvousLaw {
                commanded_main_accel_m_s2: 0.0,
                max_proper_accel_m_s2: FOUR_G_PROPER_ACCEL_M_S2,
                desired_body_y_icrf: desired_y,
                desired_omega_icrf: desired_omega,
                desired_rcs_accel_icrf_m_s2: rcs_acc,
            },
        )?;
        step = step.wrapping_add(1);
    }
    let gate = measure_apas95_gate(&acc.hst, ctx.hst_port, &acc.rak, ctx.rak_port);
    Err(mission_err(&format!(
        "terminal corridor closure did not satisfy APAS-95 capture gate: axial={:.4} m, radial={:.4} m, speed={:.4} m/s, angle={:.4} deg, omega={:.4} deg/s",
        gate.axial_gap_m,
        gate.radial_offset_m,
        gate.closing_speed_m_s,
        gate.alignment_error_deg,
        gate.rel_omega_deg_s,
    )))
}

fn terminal_rcs_accel(
    ctx: &RdvContext<'_>,
    acc: &RdvAccumulator,
    elapsed_s: f64,
    total_duration_s: f64,
) -> Result<DVec3, ScenarioError> {
    let q_hst = quat_normalize_portable(acc.hst.q_body_to_icrf);
    let q_rak = quat_normalize_portable(acc.rak.q_body_to_icrf);
    let na = quat_rotate_vec_portable(q_hst, ctx.hst_port.outward_axis_body);
    let pa = acc.hst.pos_rel_icrf_m + quat_rotate_vec_portable(q_hst, ctx.hst_port.pos_body_m);

    // Glide to 2.0 m standoff during first 80% of window, then close smoothly to 0.035 m.
    let approach_split = 0.80 * total_duration_s;
    let (des_gap_m, des_gap_rate_m_s) = if elapsed_s < approach_split {
        let u = (elapsed_s / approach_split.max(1.0)).clamp(0.0, 1.0);
        let s = u * u * (3.0 - 2.0 * u);
        let ds = 6.0 * u * (1.0 - u) / approach_split.max(1.0);
        (
            STANDOFF_DIST_M * (1.0 - s) + 2.0 * s,
            -(STANDOFF_DIST_M - 2.0) * ds,
        )
    } else {
        let rem_span = (total_duration_s - approach_split).max(1.0);
        let u = ((elapsed_s - approach_split) / rem_span).clamp(0.0, 1.0);
        let s = u * u * (3.0 - 2.0 * u);
        let ds = 6.0 * u * (1.0 - u) / rem_span;
        (2.0 * (1.0 - s) + 0.035 * s, -(2.0 - 0.035) * ds)
    };

    let rak_port_offset = quat_rotate_vec_portable(q_rak, ctx.rak_port.pos_body_m);
    let r_des_cg = pa + na * des_gap_m - rak_port_offset;
    let v_des_cg = acc.hst.vel_rel_icrf_m_s + na * des_gap_rate_m_s;

    let a_grav_hst = ctx.force_model.relative_gravitational_accel_icrf(
        acc.hst.primary_body,
        acc.hst.pos_rel_icrf_m,
        acc.epoch,
        &ctx.solar.ephemeris,
        &ctx.solar.orientation,
    )?;
    let a_grav_rak = ctx.force_model.relative_gravitational_accel_icrf(
        acc.rak.primary_body,
        acc.rak.pos_rel_icrf_m,
        acc.epoch,
        &ctx.solar.ephemeris,
        &ctx.solar.orientation,
    )?;

    let pos_err = r_des_cg - acc.rak.pos_rel_icrf_m;
    let d_err = vec_norm(pos_err);
    let v_brake = libm::sqrt(0.8 * sim_raketa::RAKETA_RCS_MAX_ACCEL_M_S2 * d_err);
    let v_approach = (0.25 * d_err).min(v_brake).min(25.0);
    let v_cmd = v_des_cg + unit_or(pos_err, DVec3::ZERO) * v_approach;
    Ok((a_grav_hst - a_grav_rak) + 1.2 * (v_cmd - acc.rak.vel_rel_icrf_m_s))
}

fn predict_hst_state(
    ctx: &RdvContext<'_>,
    t0: TdbEpoch,
    initial_hst: &ContinuousPlantState,
    dt_s: f64,
) -> Result<ContinuousPlantState, ScenarioError> {
    let env_law = sim_orbital::EnvironmentLaw {
        inner: &CoastControlLaw,
        loads: ctx.hst_loads,
        context: sim_orbital::EnvironmentContext::of(
            ctx.force_model,
            &ctx.solar.ephemeris,
            &ctx.solar.orientation,
            ctx.hst_mass,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let out = propagate_plant_interval(
        initial_hst,
        t0,
        t0.advanced_seconds(dt_s),
        None,
        &orbital_coast_tols(),
        ctx.hst_mass,
        sim_orbital::PropellantMode::InfiniteConstantMass,
        HST_RW_MODE,
        ctx.force_model,
        &ctx.solar.ephemeris,
        &ctx.solar.orientation,
        &env_law,
    )?;
    Ok(out.final_state)
}

fn standoff_cg_point(
    hst: &ContinuousPlantState,
    hst_port: &Apas95PortSpec,
    rak_port: &Apas95PortSpec,
    dist_m: f64,
) -> DVec3 {
    let q_hst = quat_normalize_portable(hst.q_body_to_icrf);
    let pa = hst.pos_rel_icrf_m + quat_rotate_vec_portable(q_hst, hst_port.pos_body_m);
    let na = quat_rotate_vec_portable(q_hst, hst_port.outward_axis_body);
    pa + na * dist_m - quat_rotate_vec_portable(q_hst, rak_port.pos_body_m)
}

pub(super) fn execute_docking(
    epoch: TdbEpoch,
    hst: &ContinuousPlantState,
    (hst_mass, hst_port): (&MassPropertiesModel, &Apas95PortSpec),
    rak: &ContinuousPlantState,
    (rak_mass, rak_port): (&MassPropertiesModel, &Apas95PortSpec),
) -> Result<
    (
        ContinuousPlantState,
        MassPropertiesModel,
        DockedAssemblyRecord,
        f64,
        f64,
        HstReboostPhaseSummary,
    ),
    ScenarioError,
> {
    let (mated_state, mated_mass, record) = dock_vessels_conserving_momentum(
        VesselId(20_580),
        hst,
        hst_mass,
        hst_port,
        VesselId(1),
        rak,
        rak_mass,
        rak_port,
    )?;
    let (lin_res, ang_res) = relative_momentum_residuals(
        (hst, hst_mass),
        Some((rak, rak_mass)),
        (&mated_state, &mated_mass),
        None,
    );
    if lin_res >= 1.0e-13 || ang_res >= 1.0e-13 {
        return Err(mission_err(&format!(
            "docking momentum residual exceeded 1e-13: lin={lin_res:.3e}, ang={ang_res:.3e}"
        )));
    }
    let summary = HstReboostPhaseSummary {
        phase: HstReboostPhase::SoftCaptureAndMate,
        start_epoch: epoch,
        end_epoch: epoch,
        duration_s: 0.0,
        delta_v_m_s: 0.0,
        peak_proper_accel_m_s2: 0.0,
    };
    Ok((mated_state, mated_mass, record, lin_res, ang_res, summary))
}
