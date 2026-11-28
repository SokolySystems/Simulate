//! Integration trade-study verification for parametric `HST` (`NORAD 20580`)
//! servicer vehicles comparing chemical vs. electric propulsion across single and
//! multi-cycle reboost missions.

use std::io::Write as _;

use sim_scenario::{
    EclipseThrustPolicy, ParametricServicerSpec, PropulsionKind, ServicerEvaluationReport,
    ServicerMissionConstraints, TradeStudyReport, TransferRegime, default_servicer_candidates,
    evaluate_hst_servicer, run_hst_servicer_trade_study, sweep_servicer_parameters,
};

#[test]
fn single_reboost_trade_study_and_pareto_frontier() {
    let candidates = default_servicer_candidates();
    let constraints = ServicerMissionConstraints {
        target_altitude_m: 600_000.0,
        max_docked_accel_m_s2: 0.25,
        max_reboost_days: 90.0,
        extra_reboost_cycles: 0,
        verify_multi_orbit_spiral: true,
    };

    let report = run_hst_servicer_trade_study(&candidates, &constraints)
        .expect("single-reboost trade study succeeds");
    print_trade_summary(
        "Single Reboost (468.5 -> 600 km) Servicer Trade Study",
        &report,
    )
    .expect("stdout write");
    assert_single_reboost_invariants(&report, &constraints);
}

fn print_trade_summary(title: &str, report: &TradeStudyReport) -> std::io::Result<()> {
    let mut out = std::io::stdout();
    writeln!(out, "\n=== {title} ===")?;
    write!(out, "{}", report.format_comparison_table())?;
    let pareto_names: Vec<&str> = report
        .pareto_indices
        .iter()
        .filter_map(|&i| report.evaluations.get(i).map(|e| e.spec.name.as_str()))
        .collect();
    writeln!(out, "Pareto frontier (*): {pareto_names:?}")?;
    if let Some(e) = report
        .best_chemical_index
        .and_then(|idx| report.evaluations.get(idx))
    {
        writeln!(
            out,
            "Best chemical : {} (wet={:.1} kg, prop_req={:.1} kg, days={:.3})",
            e.spec.name, e.launch_wet_mass_kg, e.required_propellant_kg, e.transfer_days
        )?;
    }
    if let Some(e) = report
        .best_electric_index
        .and_then(|idx| report.evaluations.get(idx))
    {
        writeln!(
            out,
            "Best electric : {} (wet={:.1} kg, prop_req={:.1} kg, days={:.2})",
            e.spec.name, e.launch_wet_mass_kg, e.required_propellant_kg, e.transfer_days
        )?;
    }
    Ok(())
}

fn assert_single_reboost_invariants(
    report: &TradeStudyReport,
    constraints: &ServicerMissionConstraints,
) {
    assert!(!report.pareto_indices.is_empty());
    let best_chem = report
        .best_chemical_index
        .and_then(|i| report.evaluations.get(i));
    let best_elec = report
        .best_electric_index
        .and_then(|i| report.evaluations.get(i));
    assert!(
        best_chem.is_some(),
        "at least one feasible chemical candidate"
    );
    assert!(
        best_elec.is_some(),
        "at least one feasible electric candidate"
    );
    if let (Some(c), Some(e)) = (best_chem, best_elec) {
        assert!(c.transfer_days < 1.0);
        assert!(e.required_propellant_kg < c.required_propellant_kg);
    }

    for ev in &report.evaluations {
        assert_candidate_physics(ev, constraints);
    }

    let hall_10_sun = report
        .evaluations
        .iter()
        .find(|e| e.spec.name == "Hall-10kW-Sun");
    let hall_10_batt = report
        .evaluations
        .iter()
        .find(|e| e.spec.name == "Hall-10kW-Batt");
    assert!(hall_10_sun.is_some() && hall_10_batt.is_some());
    if let (Some(sun), Some(batt)) = (hall_10_sun, hall_10_batt) {
        assert!(batt.transfer_days < sun.transfer_days);
        assert!(batt.total_dry_mass_kg > sun.total_dry_mass_kg);
    }
}

fn assert_candidate_physics(
    ev: &ServicerEvaluationReport,
    constraints: &ServicerMissionConstraints,
) {
    assert!(
        !ev.mass_conservation_exempt,
        "{} violated FiniteVariableMass",
        ev.spec.name
    );
    if ev.branch == TransferRegime::HighThrustHohmann {
        assert!(
            (595_000.0..=605_000.0).contains(&ev.final_perigee_altitude_m),
            "{} perigee={:.1} m apogee={:.1} m",
            ev.spec.name,
            ev.final_perigee_altitude_m,
            ev.final_apogee_altitude_m
        );
        assert!(
            (595_000.0..=605_000.0).contains(&ev.final_apogee_altitude_m),
            "{} apogee={:.1} m",
            ev.spec.name,
            ev.final_apogee_altitude_m
        );
        assert!(ev.transfer_days < 1.0);
        assert!(ev.peak_docked_accel_m_s2 <= constraints.max_docked_accel_m_s2 + 1.0e-5);
        return;
    }
    assert_eq!(ev.station_probes.len(), 3);
    if ev.feasible {
        assert!(ev.spiral_3orbit_da_m.is_some_and(|da| da > 0.0));
        assert!(ev.spiral_3orbit_dm_kg.is_some_and(|dm| dm > 0.0));
        assert!(ev.thrust_to_drag_ratio >= 1.25);
        assert!(ev.avg_sunlit_duty_frac > 0.4 && ev.avg_sunlit_duty_frac < 0.9);
    }
}

#[test]
fn infeasibility_gates_reject_excessive_drag_and_structural_overload() {
    let constraints = ServicerMissionConstraints {
        verify_multi_orbit_spiral: false,
        ..ServicerMissionConstraints::default()
    };

    let tiny_high_drag = ParametricServicerSpec {
        name: "Tiny-HighDrag".to_owned(),
        propulsion_kind: PropulsionKind::HallElectric,
        bus_dry_mass_kg: 450.0,
        propulsion_eps_dry_mass_kg: 300.0,
        propellant_capacity_kg: 100.0,
        nominal_thrust_n: 0.02,
        isp_s: 1_600.0,
        electric_power_kw: 40.0,
        body_drag_area_m2: 10.0,
        solar_array_area_m2: 500.0,
        cd: 2.2,
        cr: 1.25,
        eclipse_policy: EclipseThrustPolicy::SunlitOnly,
        max_docked_accel_m_s2: 0.25,
        solo_rendezvous_dv_m_s: 95.0,
        post_mission_disposal_dv_m_s: 110.0,
    };
    let tiny_rep = evaluate_hst_servicer(&tiny_high_drag, &constraints)
        .expect("tiny high-drag evaluation returns report");
    assert!(!tiny_rep.feasible);
    assert!(tiny_rep.thrust_to_drag_ratio < 1.25 || tiny_rep.transfer_days > 90.0);

    let uncapped_chem = ParametricServicerSpec::sized_chemical(
        "Biprop-4000N-Uncapped",
        PropulsionKind::Bipropellant,
        4_000.0,
        315.0,
        450.0,
        0.60,
    );
    let overload_rep = evaluate_hst_servicer(&uncapped_chem, &constraints)
        .expect("uncapped evaluation returns report");
    assert!(!overload_rep.feasible);
    assert!(overload_rep.peak_docked_accel_m_s2 > constraints.max_docked_accel_m_s2);
}

#[test]
fn multi_reboost_life_extension_shows_chemical_to_electric_crossover() {
    let constraints = ServicerMissionConstraints {
        target_altitude_m: 600_000.0,
        max_docked_accel_m_s2: 0.25,
        max_reboost_days: 180.0,
        extra_reboost_cycles: 3,
        verify_multi_orbit_spiral: false,
    };
    let sized_candidates = four_cycle_candidates();
    let report = run_hst_servicer_trade_study(&sized_candidates, &constraints)
        .expect("4-cycle trade study succeeds");
    print_trade_summary(
        "Multi-Reboost (4 Cycles, ~290 m/s coupled) Crossover Trade",
        &report,
    )
    .expect("stdout write");

    let best_chem = report
        .best_chemical_index
        .and_then(|i| report.evaluations.get(i))
        .expect("feasible 4-cycle chemical candidate");
    let best_elec = report
        .best_electric_index
        .and_then(|i| report.evaluations.get(i))
        .expect("feasible 4-cycle electric candidate");
    let mut out = std::io::stdout();
    writeln!(
        out,
        "4-cycle crossover: best electric {} wet={:.1} kg (min_wet={:.1} kg) vs best chemical {} wet={:.1} kg (min_wet={:.1} kg)",
        best_elec.spec.name,
        best_elec.launch_wet_mass_kg,
        best_elec.minimum_mission_wet_mass_kg,
        best_chem.spec.name,
        best_chem.launch_wet_mass_kg,
        best_chem.minimum_mission_wet_mass_kg,
    )
    .expect("stdout");

    assert!(best_elec.launch_wet_mass_kg < best_chem.launch_wet_mass_kg);
    assert!(best_elec.minimum_mission_wet_mass_kg < best_chem.minimum_mission_wet_mass_kg);
}

fn four_cycle_candidates() -> Vec<ParametricServicerSpec> {
    vec![
        ParametricServicerSpec::sized_chemical(
            "Mono-1500N-4x",
            PropulsionKind::Monopropellant,
            1_500.0,
            225.0,
            1_860.0,
            0.25,
        ),
        ParametricServicerSpec::sized_chemical(
            "Biprop-440N-4x",
            PropulsionKind::Bipropellant,
            440.0,
            315.0,
            1_300.0,
            0.25,
        ),
        ParametricServicerSpec::sized_chemical(
            "Biprop-2000N-4x",
            PropulsionKind::Bipropellant,
            2_000.0,
            315.0,
            1_300.0,
            0.25,
        ),
        ParametricServicerSpec::sized_electric(
            "Hall-10kW-Sun-4x",
            PropulsionKind::HallElectric,
            0.60,
            1_600.0,
            10.0,
            270.0,
            EclipseThrustPolicy::SunlitOnly,
        ),
        ParametricServicerSpec::sized_electric(
            "Hall-20kW-Sun-4x",
            PropulsionKind::HallElectric,
            1.20,
            1_600.0,
            20.0,
            270.0,
            EclipseThrustPolicy::SunlitOnly,
        ),
        ParametricServicerSpec::sized_electric(
            "Ion-14kW-Sun-4x",
            PropulsionKind::GriddedIon,
            0.50,
            3_200.0,
            14.0,
            150.0,
            EclipseThrustPolicy::SunlitOnly,
        ),
    ]
}

#[test]
fn parametric_grid_sweep_verifies_isp_and_thrust_scaling() {
    let base = ParametricServicerSpec::sized_electric(
        "Param-Sweep",
        PropulsionKind::Custom,
        1.0,
        1_600.0,
        15.0,
        700.0,
        EclipseThrustPolicy::SunlitOnly,
    );
    let constraints = ServicerMissionConstraints {
        verify_multi_orbit_spiral: false,
        ..ServicerMissionConstraints::default()
    };
    let dry_masses = [550.0, 1_050.0];
    let thrusts = [0.40, 1.50, 400.0];
    let isps = [250.0, 1_600.0, 3_000.0];

    let grid = sweep_servicer_parameters(&base, &dry_masses, &thrusts, &isps, &constraints)
        .expect("parametric grid sweep succeeds");
    assert_eq!(grid.len(), dry_masses.len() * thrusts.len() * isps.len());

    let n_isp = isps.len();
    for chunk in grid.chunks_exact(n_isp) {
        for pair in chunk.windows(2) {
            let low_isp = &pair[0];
            let high_isp = &pair[1];
            assert!(
                high_isp.required_propellant_kg < low_isp.required_propellant_kg,
                "{} prop={:.2} not < {} prop={:.2}",
                high_isp.spec.name,
                high_isp.required_propellant_kg,
                low_isp.spec.name,
                low_isp.required_propellant_kg,
            );
        }
    }
}
