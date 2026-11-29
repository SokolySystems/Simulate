//! Low-thrust / Electric Propulsion (`a_stack < 0.005 m/s^2`) 3-station 1-orbit `DOP853`
//! probes with live `SolarFluxModel` eclipse gating, `NRLMSISE-00` coupled drag, Simpson
//! spiral integration, and optional 3-orbit continuous `DOP853` spiral verification.

use glam::DVec3;
use sim_hst::{HstOrbitSummary, hst_orbit_summary, hst_reboost_target_orbit};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, ContinuousControlLaw, ContinuousPlantState, DragSurface,
    EnvironmentContext, EnvironmentLaw, EnvironmentLoads, ForceModel, MassPropertiesModel,
    PlantPropagationOutput, PropellantMode, TdbEpoch, propagate_plant_interval,
};

use crate::ScenarioError;

use super::{
    physics::{
        BranchMetrics, LowThrustStationProbe, SECONDS_PER_DAY, ServicerMissionConstraints,
        TransferRegime,
    },
    solar_power::SolarPowerBudget,
    spec::ParametricServicerSpec,
    vehicle_model::{
        ServicerProgradeLaw, align_state_prograde, build_composite_loads,
        build_composite_mass_model, composite_rw_mode, effective_duty_from_lit, orbit_tols_fast,
        sample_drag_force_n, sample_lit_fraction, vec_norm,
    },
};

struct StationOutcome {
    probe: LowThrustStationProbe,
    dv_thrust_orbit_m_s: f64,
    dv_drag_orbit_m_s: f64,
    peak_proper_accel_m_s2: f64,
    mass_conservation_exempt: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_low_thrust_reboost(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    t0: TdbEpoch,
    initial_hst: &ContinuousPlantState,
    spec: &ParametricServicerSpec,
    constraints: &ServicerMissionConstraints,
    power_budget: &SolarPowerBudget,
    prop_at_mate_kg: f64,
    ideal_dv_1_m_s: f64,
) -> Result<BranchMetrics, ScenarioError> {
    let mass_model = build_composite_mass_model(spec);
    let sim_prop = prop_at_mate_kg.max(120.0);
    let (loads, drag) = build_composite_loads(spec, mass_model.total_mass_kg(sim_prop));
    let init_orb = hst_orbit_summary(initial_hst);
    let h0 = init_orb.mean_altitude_m;
    let hf = constraints.target_altitude_m;
    let mut outcomes = Vec::with_capacity(3);
    for h_station in [h0, 0.5 * (h0 + hf), hf] {
        outcomes.push(run_single_orbit_station_probe(
            solar,
            force_model,
            t0,
            h_station,
            &mass_model,
            (&loads, &drag),
            spec,
            power_budget,
            sim_prop,
        )?);
    }
    integrate_low_thrust_stations(
        solar,
        force_model,
        t0,
        initial_hst,
        &init_orb,
        &mass_model,
        &loads,
        spec,
        constraints,
        power_budget,
        sim_prop,
        ideal_dv_1_m_s,
        &outcomes,
    )
}

struct StationSummary {
    probes: Vec<LowThrustStationProbe>,
    any_exempt: bool,
    peak_accel: f64,
    avg_sunlit: f64,
    avg_drag: f64,
    min_t_over_d: f64,
}

fn summarize_station_outcomes(
    s0: &StationOutcome,
    s1: &StationOutcome,
    s2: &StationOutcome,
    outcomes: &[StationOutcome],
) -> StationSummary {
    StationSummary {
        probes: outcomes.iter().map(|s| s.probe).collect(),
        any_exempt: outcomes.iter().any(|s| s.mass_conservation_exempt),
        peak_accel: outcomes
            .iter()
            .map(|s| s.peak_proper_accel_m_s2)
            .fold(0.0_f64, f64::max),
        avg_sunlit: simpson(
            1.0,
            s0.probe.sunlit_duty_frac,
            s1.probe.sunlit_duty_frac,
            s2.probe.sunlit_duty_frac,
        ),
        avg_drag: simpson(
            1.0,
            s0.probe.avg_drag_n,
            s1.probe.avg_drag_n,
            s2.probe.avg_drag_n,
        ),
        min_t_over_d: outcomes
            .iter()
            .map(|s| s.probe.thrust_to_drag_ratio)
            .fold(f64::INFINITY, f64::min),
    }
}

#[allow(clippy::too_many_arguments)]
fn integrate_low_thrust_stations(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    t0: TdbEpoch,
    initial_hst: &ContinuousPlantState,
    init_orb: &HstOrbitSummary,
    mass_model: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    spec: &ParametricServicerSpec,
    constraints: &ServicerMissionConstraints,
    power_budget: &SolarPowerBudget,
    sim_prop: f64,
    ideal_dv_1_m_s: f64,
    outcomes: &[StationOutcome],
) -> Result<BranchMetrics, ScenarioError> {
    let [s0, s1, s2] = outcomes else {
        return Err(ScenarioError::OrbitalMission {
            detail: "expected 3 low-thrust station probes".to_owned(),
        });
    };
    let summary = summarize_station_outcomes(s0, s1, s2, outcomes);
    if outcomes.iter().any(|s| s.probe.net_climb_rate_m_day <= 0.0) {
        return Ok(stalled_low_thrust_metrics(
            summary.any_exempt,
            ideal_dv_1_m_s,
            summary.peak_accel,
            summary.avg_sunlit,
            summary.avg_drag,
            summary.min_t_over_d,
            *init_orb,
            summary.probes,
        ));
    }
    let (transfer_days, coupled_dv, drag_loss) = simpson_station_integrals(
        init_orb.mean_altitude_m,
        constraints.target_altitude_m,
        s0,
        s1,
        s2,
    );
    let (spiral_da, spiral_dm, spiral_exempt) = if constraints.verify_multi_orbit_spiral {
        let (da, dm, ex) = run_three_orbit_spiral_check(
            solar,
            force_model,
            t0,
            initial_hst,
            mass_model,
            loads,
            spec,
            power_budget,
            sim_prop,
        )?;
        (Some(da), Some(dm), ex)
    } else {
        (None, None, false)
    };
    Ok(build_low_thrust_branch_metrics(
        summary,
        spiral_exempt,
        coupled_dv,
        drag_loss,
        transfer_days,
        constraints.target_altitude_m,
        init_orb.eccentricity.min(0.0005),
        spiral_da,
        spiral_dm,
    ))
}

#[allow(clippy::too_many_arguments)]
fn build_low_thrust_branch_metrics(
    summary: StationSummary,
    spiral_exempt: bool,
    coupled_dv: f64,
    drag_loss: f64,
    transfer_days: f64,
    target_altitude_m: f64,
    final_eccentricity: f64,
    spiral_3orbit_da_m: Option<f64>,
    spiral_3orbit_dm_kg: Option<f64>,
) -> BranchMetrics {
    BranchMetrics {
        branch: TransferRegime::LowThrustSpiral,
        mass_conservation_exempt: summary.any_exempt || spiral_exempt,
        single_cycle_coupled_dv_m_s: coupled_dv,
        burn1_dv_m_s: 0.0,
        burn2_dv_m_s: 0.0,
        single_cycle_drag_loss_m_s: drag_loss,
        single_cycle_days: transfer_days,
        peak_docked_accel_m_s2: summary.peak_accel,
        avg_sunlit_duty_frac: summary.avg_sunlit,
        avg_drag_n: summary.avg_drag,
        thrust_to_drag_ratio: summary.min_t_over_d,
        final_perigee_altitude_m: target_altitude_m,
        final_apogee_altitude_m: target_altitude_m,
        final_mean_altitude_m: target_altitude_m,
        final_eccentricity,
        spiral_3orbit_da_m,
        spiral_3orbit_dm_kg,
        station_probes: summary.probes,
        extra_infeasible_reason: None,
    }
}

fn simpson_station_integrals(
    h0: f64,
    hf: f64,
    s0: &StationOutcome,
    s1: &StationOutcome,
    s2: &StationOutcome,
) -> (f64, f64, f64) {
    let da_total = (hf - h0).max(1.0);
    let transfer_days = simpson(
        da_total,
        1.0 / s0.probe.net_climb_rate_m_day,
        1.0 / s1.probe.net_climb_rate_m_day,
        1.0 / s2.probe.net_climb_rate_m_day,
    );
    let coupled_dv = simpson(
        da_total,
        s0.dv_thrust_orbit_m_s / s0.probe.delta_a_per_orbit_m,
        s1.dv_thrust_orbit_m_s / s1.probe.delta_a_per_orbit_m,
        s2.dv_thrust_orbit_m_s / s2.probe.delta_a_per_orbit_m,
    );
    let drag_loss = simpson(
        da_total,
        s0.dv_drag_orbit_m_s / s0.probe.delta_a_per_orbit_m,
        s1.dv_drag_orbit_m_s / s1.probe.delta_a_per_orbit_m,
        s2.dv_drag_orbit_m_s / s2.probe.delta_a_per_orbit_m,
    );
    (transfer_days, coupled_dv, drag_loss)
}

fn simpson(span: f64, f0: f64, f1: f64, f2: f64) -> f64 {
    (span / 6.0) * (f0 + 4.0 * f1 + f2)
}

#[allow(clippy::too_many_arguments)]
fn run_single_orbit_station_probe(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    t0: TdbEpoch,
    station_alt_m: f64,
    mass_model: &MassPropertiesModel,
    (loads, drag): (&EnvironmentLoads, &DragSurface),
    spec: &ParametricServicerSpec,
    power_budget: &SolarPowerBudget,
    sim_prop_kg: f64,
) -> Result<StationOutcome, ScenarioError> {
    let init_state = align_state_prograde(&hst_reboost_target_orbit(station_alt_m), sim_prop_kg);
    let orb0 = hst_orbit_summary(&init_state);
    let end_ep = t0.advanced_seconds(orb0.period_s);
    let sunlight = force_model.body_catalog().solar_flux_model();
    let law = ServicerProgradeLaw {
        mass_model: *mass_model,
        nominal_thrust_n: spec.nominal_thrust_n,
        exhaust_vel_m_s: spec.exhaust_velocity_m_s(),
        max_docked_accel_m_s2: spec.max_docked_accel_m_s2,
        thrust_active: true,
        apogee_gate_only: false,
        eclipse_policy: spec.eclipse_policy,
        sunlit_throttle: power_budget.sunlit_thrust_throttle,
        eclipse_duty: power_budget.eclipse_thrust_duty,
        sunlight,
        ephemeris: &solar.ephemeris,
    };
    let env_law = EnvironmentLaw {
        inner: &law,
        loads,
        context: EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            mass_model,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let out = propagate_plant_interval(
        &init_state,
        t0,
        end_ep,
        None,
        &orbit_tols_fast(),
        mass_model,
        PropellantMode::FiniteVariableMass,
        composite_rw_mode(),
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
    )?;
    summarize_station_probe(
        solar,
        force_model,
        station_alt_m,
        mass_model,
        drag,
        spec,
        power_budget,
        &init_state,
        &orb0,
        &env_law,
        &out,
    )
}

#[allow(clippy::too_many_arguments)]
fn summarize_station_probe(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    station_alt_m: f64,
    mass_model: &MassPropertiesModel,
    drag: &DragSurface,
    spec: &ParametricServicerSpec,
    power_budget: &SolarPowerBudget,
    init_state: &ContinuousPlantState,
    orb0: &HstOrbitSummary,
    env_law: &EnvironmentLaw<'_>,
    out: &PlantPropagationOutput,
) -> Result<StationOutcome, ScenarioError> {
    let sunlight = force_model.body_catalog().solar_flux_model();
    let (mut lit_int, mut duty_int, mut drag_int, mut drag_dv, mut dur_sum, mut peak_proper) =
        (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for seg in &out.segments {
        let t_seg = seg.start_epoch.advanced_seconds(seg.duration_s);
        let lit = sample_lit_fraction(sunlight, &solar.ephemeris, t_seg, &seg.end_state)?;
        let duty = effective_duty_from_lit(
            spec.eclipse_policy,
            lit,
            power_budget.sunlit_thrust_throttle,
            power_budget.eclipse_thrust_duty,
        );
        let f_drag =
            sample_drag_force_n(drag, force_model, solar, mass_model, t_seg, &seg.end_state)?;
        let m_seg = mass_model.total_mass_kg(seg.end_state.propellant_mass_kg);
        let w = env_law.evaluate_stage_checked(0.0, t_seg, &seg.end_state)?;
        let proper = vec_norm(w.main_thrust_body_n + w.env_force_body_n) / m_seg.max(1.0);
        lit_int += lit * seg.duration_s;
        duty_int += duty * seg.duration_s;
        drag_int += f_drag * seg.duration_s;
        drag_dv += (f_drag / m_seg.max(1.0)) * seg.duration_s;
        dur_sum += seg.duration_s;
        peak_proper = peak_proper.max(proper);
    }
    let orb1 = hst_orbit_summary(&out.final_state);
    let da = orb1.semi_major_axis_m - orb0.semi_major_axis_m;
    let eff_duty = duty_int / dur_sum.max(1.0);
    let avg_drag_n = drag_int / dur_sum.max(1.0);
    let m0 = mass_model.total_mass_kg(init_state.propellant_mass_kg);
    let m1 = mass_model.total_mass_kg(out.final_state.propellant_mass_kg);
    let prop_burned = (init_state.propellant_mass_kg - out.final_state.propellant_mass_kg).max(0.0);
    let dv_thrust = if m0 > m1 && m1 > 0.0 {
        spec.exhaust_velocity_m_s() * libm::log(m0 / m1)
    } else {
        0.0
    };
    Ok(StationOutcome {
        probe: LowThrustStationProbe {
            station_altitude_m: station_alt_m,
            sunlit_duty_frac: lit_int / dur_sum.max(1.0),
            effective_thrust_duty_frac: eff_duty,
            avg_drag_n,
            thrust_to_drag_ratio: (spec.nominal_thrust_n * eff_duty) / avg_drag_n.max(1.0e-12),
            delta_a_per_orbit_m: da,
            net_climb_rate_m_day: da / (orb0.period_s / SECONDS_PER_DAY),
            delta_e_per_orbit: orb1.eccentricity - orb0.eccentricity,
            prop_burned_per_orbit_kg: prop_burned,
        },
        dv_thrust_orbit_m_s: dv_thrust,
        dv_drag_orbit_m_s: drag_dv,
        peak_proper_accel_m_s2: peak_proper,
        mass_conservation_exempt: out.audit.mass_conservation_exempt,
    })
}

#[allow(clippy::too_many_arguments)]
fn run_three_orbit_spiral_check(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    t0: TdbEpoch,
    initial_hst: &ContinuousPlantState,
    mass_model: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    spec: &ParametricServicerSpec,
    power_budget: &SolarPowerBudget,
    sim_prop_kg: f64,
) -> Result<(f64, f64, bool), ScenarioError> {
    let init_state = align_state_prograde(initial_hst, sim_prop_kg);
    let orb0 = hst_orbit_summary(&init_state);
    let end_ep = t0.advanced_seconds(3.0 * orb0.period_s);
    let law = ServicerProgradeLaw {
        mass_model: *mass_model,
        nominal_thrust_n: spec.nominal_thrust_n,
        exhaust_vel_m_s: spec.exhaust_velocity_m_s(),
        max_docked_accel_m_s2: spec.max_docked_accel_m_s2,
        thrust_active: true,
        apogee_gate_only: false,
        eclipse_policy: spec.eclipse_policy,
        sunlit_throttle: power_budget.sunlit_thrust_throttle,
        eclipse_duty: power_budget.eclipse_thrust_duty,
        sunlight: force_model.body_catalog().solar_flux_model(),
        ephemeris: &solar.ephemeris,
    };
    let env_law = EnvironmentLaw {
        inner: &law,
        loads,
        context: EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            mass_model,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let out = propagate_plant_interval(
        &init_state,
        t0,
        end_ep,
        None,
        &orbit_tols_fast(),
        mass_model,
        PropellantMode::FiniteVariableMass,
        composite_rw_mode(),
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
    )?;
    let orb1 = hst_orbit_summary(&out.final_state);
    let da = orb1.semi_major_axis_m - orb0.semi_major_axis_m;
    let dm = (init_state.propellant_mass_kg - out.final_state.propellant_mass_kg).max(0.0);
    Ok((da, dm, out.audit.mass_conservation_exempt))
}

#[allow(clippy::too_many_arguments)]
fn stalled_low_thrust_metrics(
    mass_conservation_exempt: bool,
    ideal_dv_1_m_s: f64,
    peak_docked_accel_m_s2: f64,
    avg_sunlit_duty_frac: f64,
    avg_drag_n: f64,
    thrust_to_drag_ratio: f64,
    init_orb: HstOrbitSummary,
    station_probes: Vec<LowThrustStationProbe>,
) -> BranchMetrics {
    BranchMetrics {
        branch: TransferRegime::LowThrustSpiral,
        mass_conservation_exempt,
        single_cycle_coupled_dv_m_s: ideal_dv_1_m_s,
        burn1_dv_m_s: 0.0,
        burn2_dv_m_s: 0.0,
        single_cycle_drag_loss_m_s: 0.0,
        single_cycle_days: f64::INFINITY,
        peak_docked_accel_m_s2,
        avg_sunlit_duty_frac,
        avg_drag_n,
        thrust_to_drag_ratio,
        final_perigee_altitude_m: init_orb.perigee_altitude_m,
        final_apogee_altitude_m: init_orb.apogee_altitude_m,
        final_mean_altitude_m: init_orb.mean_altitude_m,
        final_eccentricity: init_orb.eccentricity,
        spiral_3orbit_da_m: None,
        spiral_3orbit_dm_kg: None,
        station_probes,
        extra_infeasible_reason: Some(
            "atmospheric drag exceeds average electric thrust (net climb rate <= 0)".to_owned(),
        ),
    }
}
