//! End-to-end `Raketa -> HST (~600 km)` rendezvous, `APAS-95` soft-capture docking,
//! structural-load-limited coupled reboost, and post-separation free-orbit integration test.

use std::io::Write as _;

use sim_hst::HST_GP_INCLINATION_DEG;
use sim_scenario::{HstReboostConfig, HstReboostPhase, HstReboostReport, run_raketa_hst_reboost};

#[test]
fn raketa_hst_reboost_end_to_end_mission() {
    let config = HstReboostConfig::default();
    let report = run_raketa_hst_reboost(&config).expect("Raketa -> HST reboost mission succeeds");
    print_telemetry(&report, &config).expect("write telemetry to stdout");
    assert_mission_phases_and_capture(&report);
    assert_reboost_and_orbit_invariants(&report, &config);
}

fn print_telemetry(report: &HstReboostReport, config: &HstReboostConfig) -> std::io::Result<()> {
    let mut out = std::io::stdout();
    writeln!(out, "=== Raketa -> HST (~600 km) Reboost Telemetry ===")?;
    writeln!(
        out,
        "Initial HST orbit : perigee={:.3} km, apogee={:.3} km, mean={:.3} km, e={:.7}, i={:.4} deg, T={:.2} min",
        report.initial_hst_orbit.perigee_altitude_m / 1_000.0,
        report.initial_hst_orbit.apogee_altitude_m / 1_000.0,
        report.initial_hst_orbit.mean_altitude_m / 1_000.0,
        report.initial_hst_orbit.eccentricity,
        report.initial_hst_orbit.inclination_deg,
        report.initial_hst_orbit.period_s / 60.0,
    )?;
    writeln!(
        out,
        "APAS-95 gate      : axial_gap={:.5} m, radial={:.5} m, closing={:.5} m/s, angle={:.4} deg, rel_omega={:.5} deg/s",
        report.capture_axial_gap_m,
        report.capture_radial_offset_m,
        report.capture_closing_speed_m_s,
        report.capture_alignment_error_deg,
        report.capture_rel_omega_deg_s,
    )?;
    writeln!(
        out,
        "Dock residuals    : |dP|/|P|={:.3e}, |dH|/|H|={:.3e}",
        report.dock_linear_momentum_residual, report.dock_angular_momentum_residual,
    )?;
    writeln!(
        out,
        "Coupled Burn 1    : dv={:.3} m/s, duration={:.2} s",
        report.burn1_delta_v_m_s, report.burn1_duration_s,
    )?;
    writeln!(
        out,
        "Coupled Burn 2    : dv={:.3} m/s, duration={:.2} s",
        report.burn2_delta_v_m_s, report.burn2_duration_s,
    )?;
    writeln!(
        out,
        "Peak docked accel : {:.5} m/s^2 (limit {:.3} m/s^2), prop_burned={:.2} kg, total_dv={:.3} m/s",
        report.peak_docked_accel_m_s2,
        config.max_docked_accel_m_s2,
        report.total_propellant_burned_kg,
        report.total_delta_v_m_s,
    )?;
    writeln!(
        out,
        "Post-burn HST     : perigee={:.3} km, apogee={:.3} km, mean={:.3} km, e={:.7}, i={:.4} deg, T={:.2} min",
        report.post_burn_hst_orbit.perigee_altitude_m / 1_000.0,
        report.post_burn_hst_orbit.apogee_altitude_m / 1_000.0,
        report.post_burn_hst_orbit.mean_altitude_m / 1_000.0,
        report.post_burn_hst_orbit.eccentricity,
        report.post_burn_hst_orbit.inclination_deg,
        report.post_burn_hst_orbit.period_s / 60.0,
    )?;
    writeln!(
        out,
        "Undock residuals  : |dP|/|P|={:.3e}, |dH|/|H|={:.3e}",
        report.undock_linear_momentum_residual, report.undock_angular_momentum_residual,
    )?;
    writeln!(
        out,
        "Final HST (1 orb) : perigee={:.3} km, apogee={:.3} km, mean={:.3} km, e={:.7}, i={:.4} deg, T={:.2} min",
        report.final_hst_orbit.perigee_altitude_m / 1_000.0,
        report.final_hst_orbit.apogee_altitude_m / 1_000.0,
        report.final_hst_orbit.mean_altitude_m / 1_000.0,
        report.final_hst_orbit.eccentricity,
        report.final_hst_orbit.inclination_deg,
        report.final_hst_orbit.period_s / 60.0,
    )?;
    Ok(())
}

fn assert_mission_phases_and_capture(report: &HstReboostReport) {
    let phases: Vec<HstReboostPhase> = report.phases.iter().map(|p| p.phase).collect();
    assert_eq!(
        phases,
        vec![
            HstReboostPhase::Rendezvous,
            HstReboostPhase::SoftCaptureAndMate,
            HstReboostPhase::CoupledReboost,
            HstReboostPhase::SeparationAndVerification,
        ]
    );

    assert!(report.initial_hst_orbit.perigee_altitude_m > 466_000.0);
    assert!(report.initial_hst_orbit.apogee_altitude_m < 471_000.0);
    assert!((report.initial_hst_orbit.inclination_deg - HST_GP_INCLINATION_DEG).abs() < 1.0e-5);

    assert!(report.capture_axial_gap_m >= 0.0 && report.capture_axial_gap_m <= 0.12);
    assert!(report.capture_radial_offset_m <= 0.15);
    assert!(report.capture_closing_speed_m_s <= 0.35);
    assert!(report.capture_alignment_error_deg <= 5.0);
    assert!(report.capture_rel_omega_deg_s <= 1.5);

    assert!(report.dock_linear_momentum_residual < 1.0e-13);
    assert!(report.dock_angular_momentum_residual < 1.0e-13);
    assert!(report.undock_linear_momentum_residual < 1.0e-13);
    assert!(report.undock_angular_momentum_residual < 1.0e-13);
}

fn assert_reboost_and_orbit_invariants(report: &HstReboostReport, config: &HstReboostConfig) {
    assert!(report.peak_docked_accel_m_s2 <= config.max_docked_accel_m_s2);
    assert!(report.peak_docked_accel_m_s2 <= 1.0);
    assert!(report.burn1_delta_v_m_s > 25.0 && report.burn1_delta_v_m_s < 55.0);
    assert!(report.burn2_delta_v_m_s > 25.0 && report.burn2_delta_v_m_s < 55.0);

    assert!(
        (595_000.0..=605_000.0).contains(&report.post_burn_hst_orbit.perigee_altitude_m),
        "post_burn perigee_m={}",
        report.post_burn_hst_orbit.perigee_altitude_m
    );
    assert!(
        (595_000.0..=605_000.0).contains(&report.post_burn_hst_orbit.apogee_altitude_m),
        "post_burn apogee_m={}",
        report.post_burn_hst_orbit.apogee_altitude_m
    );
    assert!(report.post_burn_hst_orbit.eccentricity < 0.002);
    assert!((report.post_burn_hst_orbit.inclination_deg - HST_GP_INCLINATION_DEG).abs() < 0.1);

    assert!(
        (594_000.0..=606_000.0).contains(&report.final_hst_orbit.perigee_altitude_m),
        "final perigee_m={}",
        report.final_hst_orbit.perigee_altitude_m
    );
    assert!(
        (594_000.0..=606_000.0).contains(&report.final_hst_orbit.apogee_altitude_m),
        "final apogee_m={}",
        report.final_hst_orbit.apogee_altitude_m
    );
    assert!(report.final_hst_orbit.eccentricity < 0.002);
    assert!((report.final_hst_orbit.inclination_deg - HST_GP_INCLINATION_DEG).abs() < 0.1);
}
