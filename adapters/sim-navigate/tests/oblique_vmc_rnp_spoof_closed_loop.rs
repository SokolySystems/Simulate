//! Closed-loop C-172 oblique VMC/IMC RNP, 2 km GNSS spoof breakout,
//! Fisher-Consider self-calibration (with vs without Baro), and modular DME/DME seam benchmark.

#[cfg(test)]
#[path = "oblique_vmc_rnp_spoof_closed_loop/corridor.rs"]
mod corridor;
#[cfg(test)]
#[path = "oblique_vmc_rnp_spoof_closed_loop/replay_arms.rs"]
mod replay_arms;
#[cfg(test)]
#[path = "oblique_vmc_rnp_spoof_closed_loop/sensor_feeds.rs"]
mod sensor_feeds;

use std::io::Write;

use corridor::{
    CorridorWorld, build_corridor_world, record_oblique_and_drifted, verify_multi_aperture_rig,
};
use navigate_onboard::GnssIntegrityState;
use replay_arms::{ArmConfig, ArmReport, run_arm};

#[cfg(test)]
fn report_line(s: &str) {
    let mut err = std::io::stderr().lock();
    drop(err.write_all(s.as_bytes()));
    drop(err.write_all(b"\n"));
}

#[cfg(test)]
fn log_report(r: &ArmReport) {
    report_line(&format!(
        "{:<34} | imc_false={} | bk={:?} ({} post acc) [{}] | gnss={:?} @ {:?} | rms={:.2}m max={:.2}m | RNP0.3={:.1}% RNP1.0={:.1}% | HPL_max={:.1}m viol={} | df/f={:.4} verr={:.2}m | AP_xt={:.1}m",
        r.name,
        r.imc_false_fixes,
        r.breakout_keyframes,
        r.post_vmc_accepted,
        r.cam_sample_outcomes,
        r.final_gnss_state,
        r.excluded_at_s.map(|x| format!("{x:.1}s")),
        r.post_rms_nse_m,
        r.post_max_nse_m,
        r.post_rnp03_pct,
        r.post_rnp10_pct,
        r.max_hpl_post_m,
        r.hpl_violations,
        r.df_over_f_est,
        r.vertical_err_end_m,
        r.autopilot_max_xt_post_m,
    ));
}

#[cfg(test)]
fn arm_configs() -> [ArmConfig; 5] {
    [
        ArmConfig {
            name: "Arm1 Baseline Local-Only",
            calibrated: false,
            opportunistic_rnp: false,
            use_acquirer: false,
            enable_gnss_monitor: false,
            with_baro: true,
            with_cam: true,
            with_dme: false,
            with_vo_coast: false,
            continuous_imc: false,
            vmc_return_s: 115.0,
            inject_thermal: false,
            unaided_v_sigma_m: None,
        },
        ArmConfig {
            name: "Arm2 Multi-Nav RNP+SpoofBreakout",
            calibrated: true,
            opportunistic_rnp: true,
            use_acquirer: true,
            enable_gnss_monitor: true,
            with_baro: true,
            with_cam: true,
            with_dme: false,
            with_vo_coast: false,
            continuous_imc: false,
            vmc_return_s: 115.0,
            inject_thermal: true,
            unaided_v_sigma_m: None,
        },
        ArmConfig {
            name: "Arm3 No-Baro Fisher-Consider",
            calibrated: true,
            opportunistic_rnp: true,
            use_acquirer: true,
            enable_gnss_monitor: true,
            with_baro: false,
            with_cam: true,
            with_dme: false,
            with_vo_coast: false,
            continuous_imc: false,
            vmc_return_s: 42.0,
            inject_thermal: true,
            unaided_v_sigma_m: Some(60.0),
        },
        ArmConfig {
            name: "Arm4 DME/DME Seam (Cont. IMC)",
            calibrated: false,
            opportunistic_rnp: false,
            use_acquirer: false,
            enable_gnss_monitor: true,
            with_baro: true,
            with_cam: false,
            with_dme: true,
            with_vo_coast: false,
            continuous_imc: true,
            vmc_return_s: 115.0,
            inject_thermal: false,
            unaided_v_sigma_m: None,
        },
        ArmConfig {
            name: "Arm5 WhitenedVisualMotion Coast",
            calibrated: false,
            opportunistic_rnp: false,
            use_acquirer: false,
            enable_gnss_monitor: true,
            with_baro: true,
            with_cam: false,
            with_dme: false,
            with_vo_coast: true,
            continuous_imc: true,
            vmc_return_s: 115.0,
            inject_thermal: false,
            unaided_v_sigma_m: None,
        },
    ]
}

#[cfg(test)]
fn assert_arm_contracts(
    r1: &ArmReport,
    r2: &ArmReport,
    r3: &ArmReport,
    r4: &ArmReport,
    r5: &ArmReport,
) {
    assert_eq!(
        r1.post_vmc_accepted, 0,
        "baseline must hit visual blindness"
    );
    assert_eq!(r1.final_gnss_state, None);
    assert!(
        r1.post_max_nse_m > 1_800.0,
        "baseline drifted with spoof: {}",
        r1.post_max_nse_m
    );

    assert_eq!(r2.imc_false_fixes, 0);
    assert!(
        r2.breakout_keyframes.is_some_and(|k| k <= 6),
        "{:?}",
        r2.breakout_keyframes
    );
    assert_eq!(r2.final_gnss_state, Some(GnssIntegrityState::Excluded));
    assert!((r2.post_rnp03_pct - 100.0).abs() < 1e-6);
    assert!(r2.max_hpl_post_m < 555.6, "Arm2 HPL={}", r2.max_hpl_post_m);
    assert_eq!(r2.hpl_violations, 0);
    assert!(
        r2.df_over_f_est > 0.004 && r2.df_over_f_est < 0.025,
        "df/f={}",
        r2.df_over_f_est
    );

    assert_eq!(r3.imc_false_fixes, 0);
    assert!(
        r3.post_vmc_accepted >= 10,
        "no-baro nadir acc={}",
        r3.post_vmc_accepted
    );
    assert!(
        r3.df_over_f_est.abs() < 1e-6,
        "no-baro must freeze df/f={}",
        r3.df_over_f_est
    );
    assert!(
        r3.vertical_err_end_m < 40.0,
        "no-baro verr={}",
        r3.vertical_err_end_m
    );
    assert_eq!(r3.final_gnss_state, Some(GnssIntegrityState::Excluded));
    assert!((r3.post_rnp03_pct - 100.0).abs() < 1e-6);
    assert!(r3.max_hpl_post_m < 555.6, "Arm3 HPL={}", r3.max_hpl_post_m);
    assert_eq!(r3.hpl_violations, 0);

    assert_eq!(r4.imc_false_fixes, 0);
    assert_eq!(r4.final_gnss_state, Some(GnssIntegrityState::Excluded));
    assert!((r4.post_rnp10_pct - 100.0).abs() < 1e-6);
    assert!(r4.max_hpl_post_m < 1_852.0, "DME HPL={}", r4.max_hpl_post_m);
    assert_eq!(r4.hpl_violations, 0);

    assert_eq!(r5.imc_false_fixes, 0);
    assert_eq!(r5.final_gnss_state, Some(GnssIntegrityState::Excluded));
    assert!((r5.post_rnp10_pct - 100.0).abs() < 1e-6);
    assert_eq!(r5.hpl_violations, 0);
}

#[test]
fn c172_oblique_vmc_rnp_spoof_breakout_and_calibration_closed_loop() {
    verify_multi_aperture_rig();
    let world: CorridorWorld = build_corridor_world();
    let (req_nom, rec_nom, rec_drift) = record_oblique_and_drifted(&world, -45.0, 1.015);
    let (req_nadir, _, rec_nadir_drift) = record_oblique_and_drifted(&world, -90.0, 1.015);
    let cfgs = arm_configs();
    let r1 = run_arm(&world, &req_nom, &rec_nom, &cfgs[0]);
    let r2 = run_arm(&world, &req_nom, &rec_drift, &cfgs[1]);
    let r3 = run_arm(&world, &req_nadir, &rec_nadir_drift, &cfgs[2]);
    let r4 = run_arm(&world, &req_nom, &rec_nom, &cfgs[3]);
    let r5 = run_arm(&world, &req_nom, &rec_nom, &cfgs[4]);
    report_line("\n=== [PHASE-2A] Simulate C-172 Oblique VMC/IMC + 2 km Spoof + RNP Benchmark ===");
    for r in [&r1, &r2, &r3, &r4, &r5] {
        log_report(r);
    }
    assert_arm_contracts(&r1, &r2, &r3, &r4, &r5);
}
