//! High-thrust (`a_stack >= 0.005 m/s^2`) two-burn finite-thrust Hohmann transfer
//! evaluated under 6-DoF `DOP853` `PropellantMode::FiniteVariableMass`.

use core::f64::consts::TAU;

use glam::DVec3;
use sim_hst::hst_orbit_summary;
use sim_orbital::{
    BuiltinSolarSystem2026_2028, ContinuousControlLaw, ContinuousPlantState, Dop853Tolerances,
    DragSurface, EnvironmentContext, EnvironmentLaw, EnvironmentLoads, ForceModel,
    MassPropertiesModel, PlantTrajectorySegment, PropellantMode, TdbEpoch,
    propagate_plant_until_step,
};

use crate::ScenarioError;

use super::{
    physics::{
        BranchMetrics, EARTH_EQ_RADIUS_M, EARTH_MU_M3_S2, SECONDS_PER_DAY,
        ServicerMissionConstraints, TransferRegime,
    },
    spec::ParametricServicerSpec,
    vehicle_model::{
        ServicerProgradeLaw, align_state_prograde, build_composite_loads,
        build_composite_mass_model, composite_rw_mode, orbit_tols_burn, orbit_tols_fast,
        sample_drag_force_n, vec_norm,
    },
};

struct BurnCtx<'a> {
    solar: &'a BuiltinSolarSystem2026_2028,
    force_model: &'a ForceModel,
    mass_model: &'a MassPropertiesModel,
    loads: &'a EnvironmentLoads,
    drag: &'a DragSurface,
    spec: &'a ParametricServicerSpec,
}

#[derive(Default)]
struct BurnStats {
    dv_m_s: f64,
    drag_dv_m_s: f64,
    drag_force_integral_n_s: f64,
    peak_proper_accel_m_s2: f64,
    mass_conservation_exempt: bool,
}

impl BurnStats {
    fn merge_coast(&mut self, other: &Self) {
        self.drag_dv_m_s += other.drag_dv_m_s;
        self.drag_force_integral_n_s += other.drag_force_integral_n_s;
        self.peak_proper_accel_m_s2 = self
            .peak_proper_accel_m_s2
            .max(other.peak_proper_accel_m_s2);
        self.mass_conservation_exempt |= other.mass_conservation_exempt;
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_high_thrust_reboost(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    t0: TdbEpoch,
    initial_hst: &ContinuousPlantState,
    spec: &ParametricServicerSpec,
    constraints: &ServicerMissionConstraints,
    prop_at_mate_kg: f64,
    ideal_dv_1_m_s: f64,
) -> Result<BranchMetrics, ScenarioError> {
    let mass_model = build_composite_mass_model(spec);
    let est_needed = (mass_model.dry_mass_kg + prop_at_mate_kg)
        * (1.0 - libm::exp(-(1.5 * ideal_dv_1_m_s) / spec.exhaust_velocity_m_s()));
    let sim_prop = prop_at_mate_kg.max(est_needed.max(150.0));
    let (loads, drag) = build_composite_loads(spec, mass_model.total_mass_kg(sim_prop));
    let ctx = BurnCtx {
        solar,
        force_model,
        mass_model: &mass_model,
        loads: &loads,
        drag: &drag,
        spec,
    };
    let mut state = align_state_prograde(initial_hst, sim_prop);
    let mut epoch = t0;

    let b1 = run_burn1(&ctx, &mut epoch, &mut state, constraints.target_altitude_m)?;
    let coast = coast_to_apogee(&ctx, &mut epoch, &mut state, constraints.target_altitude_m)?;
    let b2 = run_burn2_multi_pass(&ctx, &mut epoch, &mut state, constraints.target_altitude_m)?;
    Ok(assemble_high_thrust_metrics(
        &ctx,
        t0,
        epoch,
        &state,
        sim_prop,
        (&b1, &coast, &b2),
    ))
}

fn assemble_high_thrust_metrics(
    ctx: &BurnCtx<'_>,
    t0: TdbEpoch,
    epoch: TdbEpoch,
    state: &ContinuousPlantState,
    sim_prop: f64,
    (b1, coast, b2): (&BurnStats, &BurnStats, &BurnStats),
) -> BranchMetrics {
    let final_orb = hst_orbit_summary(state);
    let total_dur_s = epoch.signed_offset_seconds_from(t0);
    let total_drag_int =
        b1.drag_force_integral_n_s + coast.drag_force_integral_n_s + b2.drag_force_integral_n_s;
    let avg_drag_n = total_drag_int / total_dur_s.max(1.0);
    let eff_thrust = ctx
        .spec
        .nominal_thrust_n
        .min(ctx.spec.max_docked_accel_m_s2 * ctx.mass_model.total_mass_kg(sim_prop));
    BranchMetrics {
        branch: TransferRegime::HighThrustHohmann,
        mass_conservation_exempt: b1.mass_conservation_exempt
            || coast.mass_conservation_exempt
            || b2.mass_conservation_exempt,
        single_cycle_coupled_dv_m_s: b1.dv_m_s + b2.dv_m_s,
        burn1_dv_m_s: b1.dv_m_s,
        burn2_dv_m_s: b2.dv_m_s,
        single_cycle_drag_loss_m_s: b1.drag_dv_m_s + coast.drag_dv_m_s + b2.drag_dv_m_s,
        single_cycle_days: total_dur_s / SECONDS_PER_DAY,
        peak_docked_accel_m_s2: b1
            .peak_proper_accel_m_s2
            .max(coast.peak_proper_accel_m_s2)
            .max(b2.peak_proper_accel_m_s2),
        avg_sunlit_duty_frac: 1.0,
        avg_drag_n,
        thrust_to_drag_ratio: eff_thrust / avg_drag_n.max(1.0e-12),
        final_perigee_altitude_m: final_orb.perigee_altitude_m,
        final_apogee_altitude_m: final_orb.apogee_altitude_m,
        final_mean_altitude_m: final_orb.mean_altitude_m,
        final_eccentricity: final_orb.eccentricity,
        spiral_3orbit_da_m: None,
        spiral_3orbit_dm_kg: None,
        station_probes: Vec::new(),
        extra_infeasible_reason: None,
    }
}

fn make_law<'a>(
    ctx: &BurnCtx<'a>,
    thrust_active: bool,
    apogee_gate_only: bool,
) -> ServicerProgradeLaw<'a> {
    ServicerProgradeLaw {
        mass_model: *ctx.mass_model,
        nominal_thrust_n: ctx.spec.nominal_thrust_n,
        exhaust_vel_m_s: ctx.spec.exhaust_velocity_m_s(),
        max_docked_accel_m_s2: ctx.spec.max_docked_accel_m_s2,
        thrust_active,
        apogee_gate_only,
        eclipse_policy: ctx.spec.eclipse_policy,
        sunlit_throttle: 1.0,
        eclipse_duty: 1.0,
        sunlight: ctx.force_model.body_catalog().solar_flux_model(),
        ephemeris: &ctx.solar.ephemeris,
    }
}

fn run_burn1(
    ctx: &BurnCtx<'_>,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    target_alt_m: f64,
) -> Result<BurnStats, ScenarioError> {
    let m0 = ctx.mass_model.total_mass_kg(state.propellant_mass_kg);
    let eff_a = (ctx.spec.nominal_thrust_n / m0).min(ctx.spec.max_docked_accel_m_s2);
    let law = make_law(ctx, true, false);
    if eff_a < 0.05 {
        let burn1_target_apo = target_alt_m - 400.0;
        return propagate_burn_until(
            ctx,
            epoch,
            state,
            18_000.0,
            &orbit_tols_burn(),
            &law,
            &|seg| hst_orbit_summary(&seg.end_state).apogee_altitude_m >= burn1_target_apo,
        );
    }
    let mut total = propagate_burn_until(
        ctx,
        epoch,
        state,
        18_000.0,
        &orbit_tols_burn(),
        &law,
        &|seg| hst_orbit_summary(&seg.end_state).apogee_altitude_m >= target_alt_m - 1_000.0,
    )?;
    for _ in 0..20_u32 {
        let pred_alt = predict_apogee_alt_m(ctx, *epoch, state)?;
        let err = target_alt_m - pred_alt;
        if err <= 250.0 {
            break;
        }
        let dv_trim = (err / 3_500.0).clamp(0.05, 6.0);
        let dt = (dv_trim / eff_a.max(1.0e-3)).clamp(0.2, 12.0);
        let trim =
            propagate_burn_until(ctx, epoch, state, dt, &orbit_tols_burn(), &law, &|_| false)?;
        total.dv_m_s += trim.dv_m_s;
        total.merge_coast(&trim);
    }
    Ok(total)
}

fn predict_apogee_alt_m(
    ctx: &BurnCtx<'_>,
    epoch: TdbEpoch,
    state: &ContinuousPlantState,
) -> Result<f64, ScenarioError> {
    let dt_apo = time_to_apogee_s(state);
    let env_law = EnvironmentLaw {
        inner: &sim_orbital::CoastControlLaw,
        loads: ctx.loads,
        context: EnvironmentContext::of(
            ctx.force_model,
            &ctx.solar.ephemeris,
            &ctx.solar.orientation,
            ctx.mass_model,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let out = sim_orbital::propagate_plant_interval(
        state,
        epoch,
        epoch.advanced_seconds(dt_apo),
        None,
        &orbit_tols_fast(),
        ctx.mass_model,
        PropellantMode::FiniteVariableMass,
        composite_rw_mode(),
        ctx.force_model,
        &ctx.solar.ephemeris,
        &ctx.solar.orientation,
        &env_law,
    )?;
    Ok(hst_orbit_summary(&out.final_state).apogee_altitude_m)
}

fn coast_to_apogee(
    ctx: &BurnCtx<'_>,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    target_alt_m: f64,
) -> Result<BurnStats, ScenarioError> {
    let mut total = BurnStats::default();
    let law = make_law(ctx, false, false);
    // Two-stage coast eliminates J2 apsis-precession drift over full-orbit waits.
    for frac in [0.80_f64, 1.0_f64] {
        let coast_s = compute_apogee_coast_s(ctx, state, target_alt_m) * frac;
        let c = propagate_burn_until(
            ctx,
            epoch,
            state,
            coast_s,
            &orbit_tols_fast(),
            &law,
            &|_| false,
        )?;
        total.merge_coast(&c);
    }
    Ok(total)
}

fn compute_apogee_coast_s(
    ctx: &BurnCtx<'_>,
    state: &ContinuousPlantState,
    target_alt_m: f64,
) -> f64 {
    let orb = hst_orbit_summary(state);
    let dt_apo = time_to_apogee_s(state);
    let half_burn = 0.5 * est_burn2_pass_s(ctx, state, target_alt_m, 300.0);
    if dt_apo >= half_burn {
        dt_apo - half_burn
    } else if dt_apo < 0.35 * half_burn {
        (dt_apo + orb.period_s - half_burn).max(0.0)
    } else {
        0.0
    }
}

fn run_burn2_multi_pass(
    ctx: &BurnCtx<'_>,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    target_alt_m: f64,
) -> Result<BurnStats, ScenarioError> {
    let orb0 = hst_orbit_summary(state);
    if orb0.mean_altitude_m >= target_alt_m - 150.0 {
        return Ok(BurnStats::default());
    }
    let gated_law = make_law(ctx, true, true);
    propagate_burn_until(
        ctx,
        epoch,
        state,
        20.0 * orb0.period_s,
        &orbit_tols_fast(),
        &gated_law,
        &|seg| hst_orbit_summary(&seg.end_state).mean_altitude_m >= target_alt_m,
    )
}

fn est_burn2_pass_s(
    ctx: &BurnCtx<'_>,
    state: &ContinuousPlantState,
    target_alt_m: f64,
    max_pass_s: f64,
) -> f64 {
    let orb = hst_orbit_summary(state);
    let r_a = EARTH_EQ_RADIUS_M + orb.apogee_altitude_m;
    let v_a = libm::sqrt((EARTH_MU_M3_S2 * (2.0 / r_a - 1.0 / orb.semi_major_axis_m)).max(0.0));
    let v_circ = target_orbit_speed_m_s(r_a, target_alt_m);
    let dv_rem = (v_circ - v_a).max(0.0);
    let m_tot = ctx.mass_model.total_mass_kg(state.propellant_mass_kg);
    let eff_a = (ctx.spec.nominal_thrust_n / m_tot).min(ctx.spec.max_docked_accel_m_s2);
    (dv_rem / eff_a.max(1.0e-5)).min(max_pass_s)
}

fn propagate_burn_until<P>(
    ctx: &BurnCtx<'_>,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    max_duration_s: f64,
    tols: &Dop853Tolerances,
    law: &ServicerProgradeLaw<'_>,
    stop_fn: &P,
) -> Result<BurnStats, ScenarioError>
where
    P: Fn(&PlantTrajectorySegment) -> bool,
{
    if max_duration_s <= 0.0 {
        return Ok(BurnStats::default());
    }
    let start_ep = *epoch;
    let env_law = EnvironmentLaw {
        inner: law,
        loads: ctx.loads,
        context: EnvironmentContext::of(
            ctx.force_model,
            &ctx.solar.ephemeris,
            &ctx.solar.orientation,
            ctx.mass_model,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let m0 = ctx.mass_model.total_mass_kg(state.propellant_mass_kg);
    let (mut peak_proper, mut drag_dv, mut drag_int, mut elapsed_s) = (0.0, 0.0, 0.0, 0.0);
    let out = propagate_plant_until_step(
        state,
        start_ep,
        start_ep.advanced_seconds(max_duration_s),
        None,
        tols,
        ctx.mass_model,
        PropellantMode::FiniteVariableMass,
        composite_rw_mode(),
        ctx.force_model,
        &ctx.solar.ephemeris,
        &ctx.solar.orientation,
        &env_law,
        false,
        &mut |seg| {
            accumulate_seg(
                ctx,
                &env_law,
                seg,
                &mut peak_proper,
                &mut drag_dv,
                &mut drag_int,
            );
            elapsed_s += seg.duration_s;
            stop_fn(seg)
        },
    )?;
    let m1 = ctx
        .mass_model
        .total_mass_kg(out.final_state.propellant_mass_kg);
    let dv = if law.thrust_active && m0 > m1 && m1 > 0.0 {
        law.exhaust_vel_m_s * libm::log(m0 / m1)
    } else {
        0.0
    };
    *epoch = start_ep.advanced_seconds(elapsed_s);
    *state = out.final_state;
    Ok(BurnStats {
        dv_m_s: dv,
        drag_dv_m_s: drag_dv,
        drag_force_integral_n_s: drag_int,
        peak_proper_accel_m_s2: peak_proper,
        mass_conservation_exempt: out.audit.mass_conservation_exempt,
    })
}

fn accumulate_seg(
    ctx: &BurnCtx<'_>,
    env_law: &EnvironmentLaw<'_>,
    seg: &PlantTrajectorySegment,
    peak_proper: &mut f64,
    drag_dv: &mut f64,
    drag_int: &mut f64,
) {
    let t_seg = seg.start_epoch.advanced_seconds(seg.duration_s);
    let m_seg = ctx
        .mass_model
        .total_mass_kg(seg.end_state.propellant_mass_kg);
    if let Ok(w) = env_law.evaluate_stage_checked(0.0, t_seg, &seg.end_state) {
        let prop_acc = vec_norm(w.main_thrust_body_n + w.rcs_force_body_n + w.env_force_body_n)
            / m_seg.max(1.0);
        *peak_proper = peak_proper.max(prop_acc);
    }
    if let Ok(f_drag) = sample_drag_force_n(
        ctx.drag,
        ctx.force_model,
        ctx.solar,
        ctx.mass_model,
        t_seg,
        &seg.end_state,
    ) {
        *drag_int += f_drag * seg.duration_s;
        *drag_dv += (f_drag / m_seg.max(1.0)) * seg.duration_s;
    }
}

fn time_to_apogee_s(state: &ContinuousPlantState) -> f64 {
    let sum = hst_orbit_summary(state);
    let e = sum.eccentricity.clamp(0.0, 0.99);
    let half_nu = 0.5 * sum.true_anomaly_deg.to_radians();
    let e_anom = 2.0
        * libm::atan2(
            libm::sqrt(1.0 - e) * libm::sin(half_nu),
            libm::sqrt(1.0 + e) * libm::cos(half_nu),
        );
    let mean_anom = wrap_0_tau(e_anom - e * libm::sin(e_anom));
    let dm = wrap_0_tau(core::f64::consts::PI - mean_anom);
    sum.period_s * (dm / TAU)
}

fn target_orbit_speed_m_s(r_mag_m: f64, target_alt_m: f64) -> f64 {
    let a_target = EARTH_EQ_RADIUS_M + target_alt_m;
    let inv_term = (2.0 / r_mag_m.max(1.0) - 1.0 / a_target).max(0.0);
    libm::sqrt(EARTH_MU_M3_S2 * inv_term)
}

fn wrap_0_tau(ang_rad: f64) -> f64 {
    let r = libm::fmod(ang_rad, TAU);
    if r < 0.0 { r + TAU } else { r }
}
