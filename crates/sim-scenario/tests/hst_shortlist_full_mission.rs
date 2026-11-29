//! End-to-end 6-DoF `DOP853` (`PropellantMode::FiniteVariableMass`) verification
//! of the 5-option cost-driven COTS `HST` servicer shortlist across Baseline (`None`),
//! `+1 RSU Rescue` (`+85 kg`), and `+3 RSU Refresh` (`+115 kg`) bonus gyro missions.

use std::io::Write as _;

use sim_scenario::{
    GyroBonusOption, HST_BAY2_REACH_REQUIRED_M, MissionProfileMode, ShortlistCandidateId,
    ShortlistFullMissionReport, ShortlistMissionConfig, format_shortlist_summary_table,
    run_all_shortlist_missions, run_shortlist_full_mission,
};

#[test]
fn hst_shortlist_end_to_end_missions_baseline_and_gyro_kits()
-> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout();

    let baseline = run_all_shortlist_missions(GyroBonusOption::None)?;
    writeln!(
        out,
        "\n=== HST COTS Shortlist Full 6-DoF DOP853 Missions: Baseline (No Gyro Kit) ==="
    )?;
    write!(out, "{}", format_shortlist_summary_table(&baseline))?;
    for rep in &baseline {
        assert_shortlist_report(rep, GyroBonusOption::None);
    }

    let single_rsu = run_all_shortlist_missions(GyroBonusOption::SingleRsuRescue)?;
    writeln!(
        out,
        "\n=== HST COTS Shortlist Full 6-DoF DOP853 Missions: +1 RSU Rescue (+85 kg, +$4.80M) ==="
    )?;
    write!(out, "{}", format_shortlist_summary_table(&single_rsu))?;
    for rep in &single_rsu {
        assert_shortlist_report(rep, GyroBonusOption::SingleRsuRescue);
    }

    let mut refresh_reports = Vec::with_capacity(3);
    for candidate_id in [
        ShortlistCandidateId::Leros1cSprint,
        ShortlistCandidateId::DualBht1500StationKeep,
        ShortlistCandidateId::BimodalEpLerosControlledDeorbit,
    ] {
        let cfg = ShortlistMissionConfig {
            candidate_id,
            gyro_bonus: GyroBonusOption::FullThreeRsuRefresh,
            ..ShortlistMissionConfig::default()
        };
        let rep = run_shortlist_full_mission(&cfg)?;
        assert_shortlist_report(&rep, GyroBonusOption::FullThreeRsuRefresh);
        refresh_reports.push(rep);
    }
    writeln!(
        out,
        "\n=== HST COTS Shortlist Full 6-DoF DOP853 Missions: +3 RSU Refresh (+115 kg, +$6.80M) ==="
    )?;
    write!(out, "{}", format_shortlist_summary_table(&refresh_reports))?;

    print_per_phase_telemetry(&mut out, &single_rsu)?;
    print_per_phase_telemetry(&mut out, &refresh_reports)?;
    Ok(())
}

fn assert_shortlist_report(rep: &ShortlistFullMissionReport, expected_bonus: GyroBonusOption) {
    assert!(
        rep.feasible,
        "{} must be feasible",
        rep.config.candidate_id.label()
    );
    assert!(
        !rep.mass_conservation_exempt,
        "{} must obey FiniteVariableMass",
        rep.config.candidate_id.label()
    );
    assert_eq!(rep.config.gyro_bonus, expected_bonus);

    assert!(rep.capture_metrics.axial_gap_m >= -0.02 && rep.capture_metrics.axial_gap_m <= 0.12);
    assert!(rep.capture_metrics.radial_offset_m <= 0.15);
    assert!(rep.capture_metrics.closing_speed_m_s <= 0.35);
    assert!(rep.capture_metrics.alignment_error_deg <= 5.0);
    assert!(rep.capture_metrics.rel_omega_deg_s <= 1.5);
    assert!(rep.rdv_dv_m_s <= rep.build.spec.solo_rendezvous_dv_m_s);

    assert!(rep.dock_rel_dp < 1.0e-13);
    assert!(rep.dock_rel_dh < 1.0e-13);

    if expected_bonus == GyroBonusOption::None {
        assert!(!rep.gyro_ops.executed);
    } else {
        assert!(rep.gyro_ops.executed);
        assert!(rep.gyro_ops.arm_reach_m >= HST_BAY2_REACH_REQUIRED_M);
        assert!(rep.gyro_ops.clearance_margin_m > 0.50);
        assert!(rep.gyro_ops.peak_attitude_error_deg < 0.5);
        assert!(rep.gyro_ops.peak_body_rate_deg_s < 0.05);
        assert!(rep.gyro_ops.peak_rw_momentum_nms <= 4_000.0);
    }

    assert!(
        (595_000.0..=605_000.0).contains(&rep.post_reboost_orbit.mean_altitude_m),
        "{} post-reboost mean_alt_m={}",
        rep.config.candidate_id.label(),
        rep.post_reboost_orbit.mean_altitude_m
    );
    assert!(rep.peak_reboost_accel_m_s2 <= rep.config.max_docked_accel_m_s2 + 1.0e-5);
    assert!(rep.eol.remaining_propellant_kg > 0.0);
    assert!(!rep.eol.mass_conservation_exempt);

    match rep.build.mission_mode {
        MissionProfileMode::DetachAndSelfDeorbit => {
            assert!(rep.eol.undock_rel_dp.is_some_and(|dp| dp < 1.0e-13));
            assert!(rep.eol.undock_rel_dh.is_some_and(|dh| dh < 1.0e-13));
            assert!(
                rep.eol
                    .servicer_deorbit_perigee_km
                    .is_some_and(|peri| peri < 80.0),
                "servicer perigee {:?} >= 80 km",
                rep.eol.servicer_deorbit_perigee_km
            );
            assert!((594_000.0..=606_000.0).contains(&rep.eol.hst_post_eol_orbit.mean_altitude_m));
        }
        MissionProfileMode::StayAttachedStationKeep => {
            assert!(rep.eol.undock_rel_dp.is_none());
            assert!((594_000.0..=606_000.0).contains(&rep.eol.hst_post_eol_orbit.mean_altitude_m));
        }
        MissionProfileMode::StayAttachedWithControlledDeorbit => {
            assert!(rep.eol.undock_rel_dp.is_none());
            assert!(
                rep.eol
                    .stack_deorbit_perigee_km
                    .is_some_and(|peri| peri < 60.0),
                "12t stack perigee {:?} >= 60 km",
                rep.eol.stack_deorbit_perigee_km
            );
            assert!(rep.eol.peak_eol_accel_m_s2 <= rep.config.max_docked_accel_m_s2 + 1.0e-5);
        }
    }
}

fn print_per_phase_telemetry(
    out: &mut std::io::Stdout,
    reports: &[ShortlistFullMissionReport],
) -> std::io::Result<()> {
    writeln!(out, "\n--- Detailed 6-DoF Phase Telemetry ---")?;
    for rep in reports {
        writeln!(
            out,
            "{} [{}]: wet={:.1}kg dry={:.1}kg rom=${:.2}M | P1-2 rdv_dv={:.2}m/s prop={:.2}kg gap={:.4}m rad={:.4}m spd={:.4}m/s dP={:.2e} dH={:.2e} | P3 arm_err={:.4}deg rate={:.5}deg/s rw={:.1}Nms pv={:.0}W | P4 days={:.2} dv={:.2}m/s prop={:.2}kg post_alt={:.2}km | P5 eol_dv={:.2}m/s eol_prop={:.2}kg rem_prop={:.2}kg",
            rep.config.candidate_id.label(),
            rep.config.gyro_bonus.label(),
            rep.build.spec.launch_wet_mass_kg(),
            rep.build.spec.total_dry_mass_kg(),
            rep.cost_breakdown.total_mission_rom_musd,
            rep.rdv_dv_m_s,
            rep.rdv_prop_consumed_kg,
            rep.capture_metrics.axial_gap_m,
            rep.capture_metrics.radial_offset_m,
            rep.capture_metrics.closing_speed_m_s,
            rep.dock_rel_dp,
            rep.dock_rel_dh,
            rep.gyro_ops.peak_attitude_error_deg,
            rep.gyro_ops.peak_body_rate_deg_s,
            rep.gyro_ops.peak_rw_momentum_nms,
            rep.gyro_ops.orbit_avg_pv_w,
            rep.transfer_days,
            rep.reboost_dv_m_s,
            rep.reboost_prop_consumed_kg,
            rep.post_reboost_orbit.mean_altitude_m / 1_000.0,
            rep.eol.eol_burn_dv_m_s,
            rep.eol.eol_prop_consumed_kg,
            rep.eol.remaining_propellant_kg,
        )?;
    }
    Ok(())
}
