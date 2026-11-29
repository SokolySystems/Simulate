//! Integration trade-study verification for parametric `HST` (`NORAD 20580`)
//! servicer vehicles comparing chemical, electric, bimodal, and COTS rideshare
//! architectures across mission modes and photovoltaic feasibility regions.

use std::io::Write as _;

use sim_scenario::{
    EclipseThrustPolicy, MissionProfileMode, ParametricServicerSpec, PropellantToxicity,
    PropulsionKind, RideshareTier, ServicerEvaluationReport, ServicerMissionConstraints,
    SolarArrayPointing, TradeStudyReport, TransferRegime, cots_rideshare_candidates,
    default_servicer_candidates, evaluate_hst_servicer, map_pv_power_feasibility_region,
    run_hst_servicer_trade_study, sweep_servicer_parameters,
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
        ..ServicerMissionConstraints::default()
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
    assert!(best_chem.is_some(), "at least one feasible chemical");
    assert!(best_elec.is_some(), "at least one feasible electric");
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
        assert!((595_000.0..=605_000.0).contains(&ev.final_perigee_altitude_m));
        assert!((595_000.0..=605_000.0).contains(&ev.final_apogee_altitude_m));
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
        ..ParametricServicerSpec::default()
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
        ..ServicerMissionConstraints::default()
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
    let grid = sweep_servicer_parameters(
        &base,
        &[550.0, 1_050.0],
        &[0.40, 1.50, 400.0],
        &[250.0, 1_600.0, 3_000.0],
        &constraints,
    )
    .expect("parametric grid sweep succeeds");
    assert_eq!(grid.len(), 18);
    let (chunks, _) = grid.as_chunks::<3>();
    for chunk in chunks {
        for pair in chunk.windows(2) {
            assert!(pair[1].required_propellant_kg < pair[0].required_propellant_kg);
        }
    }
}

#[test]
fn cots_rideshare_trade_across_all_three_mission_modes() {
    let mut out = std::io::stdout();
    for mode in [
        MissionProfileMode::DetachAndSelfDeorbit,
        MissionProfileMode::StayAttachedStationKeep,
        MissionProfileMode::StayAttachedWithControlledDeorbit,
    ] {
        let constraints = ServicerMissionConstraints {
            max_reboost_days: 180.0,
            verify_multi_orbit_spiral: false,
            mission_mode: mode,
            ..ServicerMissionConstraints::default()
        };
        let candidates = cots_rideshare_candidates(mode);
        let rep =
            run_hst_servicer_trade_study(&candidates, &constraints).expect("COTS trade succeeds");
        writeln!(
            out,
            "\n=== COTS 28.5-deg Rideshare Trade: {} ===",
            mode.label()
        )
        .expect("stdout");
        write!(out, "{}", rep.format_cots_comparison_table()).expect("stdout");
        assert_mode_invariants(mode, &rep);
    }

    let strict_constraints = ServicerMissionConstraints {
        max_reboost_days: 180.0,
        verify_multi_orbit_spiral: false,
        mission_mode: MissionProfileMode::DetachAndSelfDeorbit,
        strict_non_toxic_rideshare: true,
        ..ServicerMissionConstraints::default()
    };
    let strict_rep = run_hst_servicer_trade_study(
        &cots_rideshare_candidates(MissionProfileMode::DetachAndSelfDeorbit),
        &strict_constraints,
    )
    .expect("strict non-toxic trade succeeds");
    for ev in &strict_rep.evaluations {
        if ev.toxicity == PropellantToxicity::HypergolicToxic {
            assert!(!ev.feasible);
            assert!(!ev.cost_breakdown.rideshare_compatible);
        }
    }
}

fn assert_mode_invariants(mode: MissionProfileMode, rep: &TradeStudyReport) {
    let find_ev = |name: &str| rep.evaluations.iter().find(|e| e.spec.name == name);
    let bht600 = find_ev("Busek BHT-600");
    let leros = find_ev("Nammo LEROS 1c");
    let b200 = find_ev("Dawn B200");
    let bimodal = find_ev("2xBHT1500+B200");
    let bht5000 = find_ev("Busek BHT-5000");
    assert!(
        bht600.is_some()
            && leros.is_some()
            && b200.is_some()
            && bimodal.is_some()
            && bht5000.is_some()
    );
    let (Some(bht600), Some(leros), Some(b200), Some(bimodal), Some(bht5000)) =
        (bht600, leros, b200, bimodal, bht5000)
    else {
        return;
    };
    assert!(!bht600.feasible, "BHT-600 exceeds 180-day cap");
    assert!(leros.cost_breakdown.toxic_surcharge_musd > 1.5);
    assert_eq!(b200.cost_breakdown.toxic_surcharge_musd, 0.0);

    match mode {
        MissionProfileMode::DetachAndSelfDeorbit => {
            assert!(bht5000.feasible && b200.feasible && bimodal.feasible);
            assert!(bht5000.rideshare_tier != RideshareTier::DedicatedOrCustom);
        }
        MissionProfileMode::StayAttachedStationKeep => {
            assert!(bht5000.feasible);
            assert!(bht5000.launch_wet_mass_kg < b200.launch_wet_mass_kg);
        }
        MissionProfileMode::StayAttachedWithControlledDeorbit => {
            for ev in &rep.evaluations {
                if ev.spec.propulsion_kind.is_electric() {
                    assert!(
                        !ev.feasible,
                        "pure EP {} must fail controlled deorbit",
                        ev.spec.name
                    );
                }
            }
            assert!(find_ev("ECAPS HPGP 4x22N").is_some_and(|e| !e.feasible));
            assert!(find_ev("ECAPS HPGP 8x22N").is_some_and(|e| e.feasible));
            assert!(b200.feasible && bimodal.feasible);
            assert!(bimodal.launch_wet_mass_kg < b200.launch_wet_mass_kg);
        }
    }
}

#[test]
fn pv_power_feasibility_region_maps_starved_and_feasible_zones() {
    let constraints = ServicerMissionConstraints {
        max_reboost_days: 90.0,
        verify_multi_orbit_spiral: false,
        ..ServicerMissionConstraints::default()
    };
    let region =
        map_pv_power_feasibility_region(SolarArrayPointing::TwoAxisSunTracking, &constraints)
            .expect("PV feasibility map succeeds");
    let mut out = std::io::stdout();
    writeln!(
        out,
        "\n=== (PV Area x EP Power) Feasibility Region (2-Axis Sun Tracking, 90d Cap) ==="
    )
    .expect("stdout");
    write!(out, "{}", region.format_matrix_table()).expect("stdout");

    assert_eq!(region.points.len(), 35);
    let starved = region
        .points
        .iter()
        .find(|p| (p.pv_area_m2 - 5.0).abs() < 0.1 && (p.ep_power_kw - 3.0).abs() < 0.1)
        .expect("5m2 x 3kW point");
    assert!(starved.pv_throttle_scale < 0.6);
    assert!(!starved.feasible);

    let sweet_spot = region
        .points
        .iter()
        .find(|p| (p.pv_area_m2 - 18.0).abs() < 0.1 && (p.ep_power_kw - 3.0).abs() < 0.1)
        .expect("18m2 x 3kW point");
    assert!(sweet_spot.feasible);
    assert!((sweet_spot.pv_throttle_scale - 1.0).abs() < 1.0e-6);

    let slow_600w = region
        .points
        .iter()
        .find(|p| (p.pv_area_m2 - 70.0).abs() < 0.1 && (p.ep_power_kw - 0.6).abs() < 0.1)
        .expect("70m2 x 0.6kW point");
    assert!(!slow_600w.feasible);

    let mut two_axis = cots_rideshare_candidates(MissionProfileMode::DetachAndSelfDeorbit)
        .into_iter()
        .find(|s| s.name == "2x BHT-1500")
        .expect("2x BHT-1500");
    two_axis.array_pointing = SolarArrayPointing::TwoAxisSunTracking;
    let mut roll_axis = two_axis.clone();
    roll_axis.array_pointing = SolarArrayPointing::SingleAxisBodyRoll;
    let rep_2ax = evaluate_hst_servicer(&two_axis, &constraints).expect("2-axis");
    let rep_1ax = evaluate_hst_servicer(&roll_axis, &constraints).expect("1-axis roll");
    assert!(rep_2ax.solar_power_budget.worst_beta_deg.abs() < 3.0);
    assert!(
        rep_2ax.solar_power_budget.worst_case_sunlit_frac
            <= rep_2ax.solar_power_budget.nominal_sunlit_frac + 1.0e-6
    );
    assert!(
        rep_1ax.solar_power_budget.min_required_pv_area_m2
            > rep_2ax.solar_power_budget.min_required_pv_area_m2
    );
    assert!(rep_1ax.transfer_days > rep_2ax.transfer_days);
}
