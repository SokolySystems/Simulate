//! Integration tests for torque-free tumble propagation, forced-motion sync,
//! post-capture detumble, sweeping AbortCam escape, and all 6 RPO scenarios.

use std::error::Error;

use glam::{DMat3, DQuat, DVec3};
use sim_orbital::{
    ContinuousControlLaw, ContinuousPlantState, MassPropertiesModel, NaifId, TdbEpoch,
    quat_normalize_portable, quat_rotate_vec_portable,
};
use sim_rpo::{
    DockingPortMount, ForcedMotionInput, RpoActuatorConfig, RpoControlMode, RpoDockingController,
    RpoPhase, RpoSafetyConfig, RpoScenarioKind, RpoScenarioResult, TargetOrbitReference,
    compute_forced_motion_kinematics, propagate_torque_free_attitude_rk4, run_rpo_scenario,
    sweeping_tumble_escape_direction, torque_free_omega_dot,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn assert_tab_1_1_capture_and_momentum(res: &RpoScenarioResult) -> TestResult {
    assert!(res.docked, "{:?} failed to dock", res.kind);
    assert!(
        !res.cam_triggered,
        "{:?} triggered unexpected CAM",
        res.kind
    );
    assert!(
        res.peak_closing_speed_m_s < 0.20,
        "{:?} peak closing speed {:.4} m/s violated < 0.20 m/s",
        res.kind,
        res.peak_closing_speed_m_s
    );
    let v_ax = res
        .capture_closing_speed_m_s
        .ok_or("missing capture_closing_speed_m_s")?;
    let lat = res
        .capture_lateral_offset_m
        .ok_or("missing capture_lateral_offset_m")?;
    let att = res
        .capture_attitude_error_deg
        .ok_or("missing capture_attitude_error_deg")?;
    let roll = res
        .capture_roll_error_deg
        .ok_or("missing capture_roll_error_deg")?;
    let rate = res
        .capture_angular_rate_deg_s
        .ok_or("missing capture_angular_rate_deg_s")?;
    assert!((0.01524..=0.04572).contains(&v_ax), "v_ax = {v_ax}");
    assert!(lat <= 0.08128, "lat = {lat}");
    assert!(att <= 3.0, "att = {att}");
    assert!(roll.abs() <= 3.0, "roll = {roll}");
    assert!(rate <= 0.15, "rate = {rate}");

    let p_res = res
        .dock_linear_momentum_residual
        .ok_or("missing p residual")?;
    let h_res = res
        .dock_angular_momentum_residual
        .ok_or("missing h residual")?;
    assert!(p_res < 1.0e-13, "linear momentum residual = {p_res}");
    assert!(h_res < 1.0e-13, "angular momentum residual = {h_res}");
    Ok(())
}

#[test]
fn torque_free_rk4_conserves_angular_momentum_and_energy() -> TestResult {
    let inertia = DMat3::from_diagonal(DVec3::new(77_000.0, 31_000.0, 79_000.0));
    let q0 = quat_normalize_portable(DQuat::from_euler(glam::EulerRot::XYZ, 0.2, -0.4, 0.7));
    let w0 = DVec3::new(
        0.55_f64.to_radians(),
        1.10_f64.to_radians(),
        -0.45_f64.to_radians(),
    );

    let h0_icrf = quat_rotate_vec_portable(q0, inertia * w0);
    let t0 = 0.5 * w0.dot(inertia * w0);

    let (q1, w1, w_dot1) = propagate_torque_free_attitude_rk4(q0, w0, Some(inertia), 120.0, 1_200)?;
    let h1_icrf = quat_rotate_vec_portable(q1, inertia * w1);
    let t1 = 0.5 * w1.dot(inertia * w1);

    let h_err =
        libm::sqrt((h1_icrf - h0_icrf).length_squared()) / libm::sqrt(h0_icrf.length_squared());
    let e_err = (t1 - t0).abs() / t0;
    assert!(h_err < 1.0e-10, "H conservation error {h_err}");
    assert!(e_err < 1.0e-10, "energy conservation error {e_err}");
    assert!(libm::sqrt(w_dot1.length_squared()) > 1.0e-6);

    let (_, w_const, w_dot_zero) = propagate_torque_free_attitude_rk4(q0, w0, None, 10.0, 10)?;
    assert_eq!(w_const, w0);
    assert_eq!(w_dot_zero, DVec3::ZERO);

    let singular = DMat3::from_diagonal(DVec3::new(100.0, 0.0, 100.0));
    assert!(torque_free_omega_dot(w0, singular).is_err());
    Ok(())
}

#[test]
fn forced_motion_kinematics_and_sweeping_escape_identities() -> TestResult {
    let qt = quat_normalize_portable(DQuat::from_euler(glam::EulerRot::YXZ, 0.3, -0.2, 0.1));
    let omega_t_body = DVec3::new(0.01, 0.02, -0.015);
    let inertia_t = DMat3::from_diagonal(DVec3::new(77_000.0, 31_000.0, 79_000.0));
    let omega_dot_t_body = torque_free_omega_dot(omega_t_body, inertia_t)?;
    let r_pt_body = DVec3::new(0.0, -3.2, 0.0);
    let r_pc_body = DVec3::new(0.0, 3.0, 0.0);
    let qc = qt;
    let d_icrf = quat_rotate_vec_portable(qt, DVec3::new(0.3, -8.0, 0.4));
    let omega_t_icrf = quat_rotate_vec_portable(qt, omega_t_body);
    let omega_c_body = quat_rotate_vec_portable(qc.conjugate(), omega_t_icrf);

    let r_t = DVec3::new(6_918_137.0, 0.0, 0.0);
    let v_t = DVec3::new(0.0, 7_590.0, 0.0);
    let r_pc_icrf = quat_rotate_vec_portable(qc, r_pc_body);
    let r_pt_icrf = quat_rotate_vec_portable(qt, r_pt_body);
    let r_c = r_t + r_pt_icrf + d_icrf - r_pc_icrf;
    let v_pt = v_t + omega_t_icrf.cross(r_pt_icrf);
    let v_c = v_pt + omega_t_icrf.cross(d_icrf) - omega_t_icrf.cross(r_pc_icrf);

    let fm = compute_forced_motion_kinematics(&ForcedMotionInput {
        chaser_pos_icrf_m: r_c,
        chaser_vel_icrf_m_s: v_c,
        chaser_q_body_to_icrf: qc,
        chaser_omega_body_rad_s: omega_c_body,
        chaser_port_body_m: r_pc_body,
        target_pos_icrf_m: r_t,
        target_vel_icrf_m_s: v_t,
        target_q_body_to_icrf: qt,
        target_omega_body_rad_s: omega_t_body,
        target_omega_dot_body_rad_s2: omega_dot_t_body,
        target_port_body_m: r_pt_body,
    });
    assert!(libm::sqrt(fm.v_corot_icrf_m_s.length_squared()) < 1.0e-11);

    let n_out = quat_rotate_vec_portable(qt, DVec3::NEG_Y);
    let esc = sweeping_tumble_escape_direction(d_icrf, n_out, omega_t_icrf);
    assert!((libm::sqrt(esc.length_squared()) - 1.0).abs() < 1.0e-12);
    assert!(esc.dot(n_out) > 0.7);
    assert!(esc.cross(n_out).length_squared() > 0.05);
    Ok(())
}

#[test]
fn scenario_1_nominal_vbar_approach_docks_within_tab_1_1() -> TestResult {
    let res = run_rpo_scenario(RpoScenarioKind::NominalVbarApproach)?;
    assert_tab_1_1_capture_and_momentum(&res)?;
    assert!(!res.samples.is_empty());
    Ok(())
}

#[test]
fn scenario_2_rbar_passive_safe_approach_docks_from_nadir() -> TestResult {
    let res = run_rpo_scenario(RpoScenarioKind::RbarPassiveSafeApproach)?;
    assert!(res.saw_rbar_approach);
    assert_tab_1_1_capture_and_momentum(&res)?;
    let first = res.samples.first().ok_or("missing first sample")?;
    let init_rbar = first.chaser_pos_icrf_m;
    let init_tgt = first.target_pos_icrf_m;
    let r_c = libm::sqrt(DVec3::from_array(init_rbar).length_squared());
    let r_t = libm::sqrt(DVec3::from_array(init_tgt).length_squared());
    assert!(
        r_c < r_t - 20.0,
        "expected chaser below target on nadir R-bar"
    );
    Ok(())
}

#[test]
fn scenario_3_single_axis_spin_capture_and_detumble() -> TestResult {
    let res = run_rpo_scenario(RpoScenarioKind::SingleAxisSpinCaptureAndDetumble)?;
    assert!(res.saw_spin_rate_sync, "must enter SpinRateSync phase");
    assert_tab_1_1_capture_and_momentum(&res)?;
    let det = res.detumble.as_ref().ok_or("missing detumble report")?;
    assert!(det.settled, "detumble failed to settle");
    assert!(
        det.final_omega_deg_s < 0.02,
        "final omega = {}",
        det.final_omega_deg_s
    );
    assert!(det.peak_torque_nm <= 250.0 + 1.0e-9);
    assert!(!res.detumble_samples.is_empty());
    Ok(())
}

#[test]
fn scenario_4_three_axis_tumble_capture_and_detumble() -> TestResult {
    let res = run_rpo_scenario(RpoScenarioKind::ThreeAxisTumbleCaptureAndDetumble)?;
    assert!(res.saw_spin_rate_sync, "must enter SpinRateSync phase");
    assert_tab_1_1_capture_and_momentum(&res)?;
    let det = res.detumble.as_ref().ok_or("missing detumble report")?;
    assert!(det.settled, "3-axis detumble failed to settle");
    assert!(
        det.final_omega_deg_s < 0.02,
        "final omega = {}",
        det.final_omega_deg_s
    );
    assert!(det.peak_torque_nm <= 250.0 + 1.0e-9);
    assert!(!res.detumble_samples.is_empty());

    let first = res.samples.first().ok_or("missing first sample")?;
    let last = res.samples.last().ok_or("missing last sample")?;
    let dw = DVec3::from_array(last.target_omega_body_rad_s)
        - DVec3::from_array(first.target_omega_body_rad_s);
    assert!(
        libm::sqrt(dw.length_squared()) > 1.0e-4,
        "expected 3-axis nutation variation"
    );
    Ok(())
}

#[test]
fn scenario_5_excessive_tumble_triggers_sweeping_abort_cam() -> TestResult {
    let res = run_rpo_scenario(RpoScenarioKind::ExcessiveTumbleSweepAbortCam)?;
    assert!(!res.docked, "must abort rather than dock");
    assert!(res.cam_triggered, "must trigger AbortCam");
    assert!(
        res.max_separation_m > 200.0,
        "max_sep = {}",
        res.max_separation_m
    );
    assert!(
        res.max_axial_range_m > 200.0,
        "max_ax = {}",
        res.max_axial_range_m
    );
    assert!(
        res.min_separation_m > 10.0,
        "collision risk: min_sep = {}",
        res.min_separation_m
    );
    Ok(())
}

#[test]
fn scenario_6_sensor_blackout_hold_and_recovery_docks_safely() -> TestResult {
    let res = run_rpo_scenario(RpoScenarioKind::SensorBlackoutHoldAndRecovery)?;
    assert!(res.saw_blackout_hold, "must enter SensorBlackoutHold");
    assert_tab_1_1_capture_and_momentum(&res)?;

    let mut blackout_t0: Option<f64> = None;
    let mut blackout_t1 = 0.0_f64;
    for s in &res.samples {
        if s.phase == RpoPhase::SensorBlackoutHold {
            if blackout_t0.is_none() {
                blackout_t0 = Some(s.t_s);
            }
            blackout_t1 = s.t_s;
            assert!(
                s.axial_range_m > 10.0,
                "drifted too close during blackout: {}",
                s.axial_range_m
            );
        }
    }
    let hold_dur = blackout_t1 - blackout_t0.ok_or("missing blackout start")?;
    assert!(hold_dur >= 55.0, "hold duration {hold_dur} s too short");
    Ok(())
}

#[test]
fn target_orbit_reference_supports_nutation_in_continuous_control_law() -> TestResult {
    let inertia = DMat3::from_diagonal(DVec3::new(77_000.0, 31_000.0, 79_000.0));
    let target = ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: DVec3::new(6_918_137.0, 0.0, 0.0),
        vel_rel_icrf_m_s: DVec3::new(0.0, 7_590.0, 0.0),
        q_body_to_icrf: DQuat::IDENTITY,
        omega_body_rad_s: DVec3::new(0.01, 0.02, -0.01),
        propellant_mass_kg: 0.0,
        h_rw_body_nms: DVec3::ZERO,
    };
    let tref = TargetOrbitReference::new(TdbEpoch::J2000, target, 3.986_004_418e14)
        .with_inertia_body(inertia);
    let epoch_25 = TdbEpoch::J2000.advanced_seconds(25.0);
    let (prop_state, w_dot) = tref.state_and_omega_dot_at(epoch_25)?;
    assert!(libm::sqrt(w_dot.length_squared()) > 1.0e-6);

    let chaser = ContinuousPlantState {
        pos_rel_icrf_m: prop_state.pos_rel_icrf_m + DVec3::new(0.0, -20.0, 0.5),
        vel_rel_icrf_m_s: prop_state.vel_rel_icrf_m_s,
        ..target
    };
    let mut ctrl = RpoDockingController::new(
        RpoPhase::KosEntryClosingS2,
        RpoSafetyConfig::default(),
        RpoActuatorConfig::default(),
        DockingPortMount::new(DVec3::new(0.0, 3.0, 0.0), DVec3::Y, DVec3::Z),
        DockingPortMount::hst_aft_scm_port(3.2),
        MassPropertiesModel::diagonal(2_400.0, [4_500.0, 1_800.0, 4_500.0], [0.0; 3]),
    );
    ctrl.mode = RpoControlMode::UncontrolledSpinSyncDock;
    ctrl.target_reference = Some(tref);
    let wrench = ctrl.evaluate_stage(25.0, epoch_25, &chaser);
    assert!(wrench.rcs_force_body_n.length_squared() > 0.0);
    assert!(wrench.rw_torque_cmd_body_nm.length_squared() > 0.0);
    Ok(())
}

#[test]
fn spin_sync_handles_2_5_deg_s_target_and_detumbles() -> TestResult {
    use sim_orbital::{VesselId, dock_vessels_conserving_momentum};
    use sim_rpo::{DockingPortEnvelope, PostCaptureDetumbleConfig, simulate_post_capture_detumble};

    let mu = 3.986_004_418e14;
    let chaser_mount = DockingPortMount::new(DVec3::new(0.0, 3.0, 0.0), DVec3::Y, DVec3::Z);
    let chaser_mass = MassPropertiesModel::diagonal(2_400.0, [4_500.0, 1_800.0, 4_500.0], [0.0; 3]);
    let target_mount = DockingPortMount::hst_aft_scm_port(3.2);
    let target_mass =
        MassPropertiesModel::diagonal(11_110.0, [77_000.0, 15_000.0, 77_000.0], [0.0; 3]);
    let v_circ = libm::sqrt(mu / 6_918_137.0);
    let mut target = ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: DVec3::new(6_918_137.0, 0.0, 0.0),
        vel_rel_icrf_m_s: DVec3::new(0.0, v_circ, 0.0),
        q_body_to_icrf: DQuat::IDENTITY,
        omega_body_rad_s: DVec3::new(0.0, 2.5_f64.to_radians(), 0.0),
        propellant_mass_kg: 0.0,
        h_rw_body_nms: DVec3::ZERO,
    };
    let mut chaser = ContinuousPlantState {
        pos_rel_icrf_m: target.pos_rel_icrf_m + DVec3::new(0.0, -18.2, 0.4),
        omega_body_rad_s: DVec3::ZERO,
        propellant_mass_kg: 150.0,
        ..target
    };
    let envelope = DockingPortEnvelope::lids54_hst_tab_1_1();
    let mut ctrl = RpoDockingController::new(
        RpoPhase::KosEntryClosingS2,
        RpoSafetyConfig::default(),
        RpoActuatorConfig::default(),
        chaser_mount,
        target_mount,
        chaser_mass,
    )
    .with_target_inertia_body(target_mass.inertia_tensor(0.0));
    ctrl.mode = RpoControlMode::UncontrolledSpinSyncDock;

    let mut docked = false;
    for _ in 0..3_600_u32 {
        let out = ctrl.evaluate_rpo_step(&chaser, &target, &chaser_mass, &envelope)?;
        assert!(out.telemetry.closing_speed_m_s < 0.20);
        if out.next_phase == RpoPhase::HardDockComplete {
            docked = true;
            break;
        }
        step_pair_test(
            &mut chaser,
            &chaser_mass,
            &mut target,
            target_mass.inertia_tensor(0.0),
            out.wrench.rcs_force_body_n,
            out.wrench.rw_torque_cmd_body_nm,
            mu,
        )?;
    }
    assert!(docked, "failed to dock 2.5 deg/s spinning target");
    let tgt_apas =
        envelope.to_apas95_port_spec(target_mount.pos_body_m, target_mount.outward_axis_body);
    let chs_apas =
        envelope.to_apas95_port_spec(chaser_mount.pos_body_m, chaser_mount.outward_axis_body);
    let (merged, m_mass, _) = dock_vessels_conserving_momentum(
        VesselId(1),
        &target,
        &target_mass,
        &tgt_apas,
        VesselId(2),
        &chaser,
        &chaser_mass,
        &chs_apas,
    )?;
    let det =
        simulate_post_capture_detumble(&merged, &m_mass, &PostCaptureDetumbleConfig::default())?;
    assert!(det.settled && det.final_omega_deg_s < 0.02);
    Ok(())
}

fn step_pair_test(
    chaser: &mut ContinuousPlantState,
    chaser_mass: &MassPropertiesModel,
    target: &mut ContinuousPlantState,
    target_inertia: DMat3,
    f_body: DVec3,
    tau_body: DVec3,
    mu: f64,
) -> TestResult {
    let h = 0.25;
    let qc = quat_normalize_portable(chaser.q_body_to_icrf);
    let (rc, vc) = sim_orbital::propagate_kepler_universal(
        chaser.pos_rel_icrf_m,
        chaser.vel_rel_icrf_m_s,
        h,
        mu,
    );
    let a =
        quat_rotate_vec_portable(qc, f_body) / chaser_mass.total_mass_kg(chaser.propellant_mass_kg);
    (chaser.pos_rel_icrf_m, chaser.vel_rel_icrf_m_s) = (rc + 0.5 * a * h * h, vc + a * h);
    let ic = chaser_mass.inertia_tensor(chaser.propellant_mass_kg);
    let wc = chaser.omega_body_rad_s;
    chaser.q_body_to_icrf =
        quat_normalize_portable(qc + sim_orbital::quat_omega_derivative(qc, wc) * h);
    chaser.omega_body_rad_s +=
        (ic.inverse() * (tau_body - wc.cross(ic * wc + chaser.h_rw_body_nms))) * h;
    chaser.h_rw_body_nms -= tau_body * h;
    (target.pos_rel_icrf_m, target.vel_rel_icrf_m_s) = sim_orbital::propagate_kepler_universal(
        target.pos_rel_icrf_m,
        target.vel_rel_icrf_m_s,
        h,
        mu,
    );
    (target.q_body_to_icrf, target.omega_body_rad_s, _) = propagate_torque_free_attitude_rk4(
        target.q_body_to_icrf,
        target.omega_body_rad_s,
        Some(target_inertia),
        h,
        2,
    )?;
    Ok(())
}
