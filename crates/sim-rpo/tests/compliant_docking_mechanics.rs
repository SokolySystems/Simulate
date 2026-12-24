//! Closed-form verification and full-sequence conservation checks for the
//! compliant 3-body `54" LIDS` / `SCM` docking dynamics in [`sim_rpo::docking`].

use glam::{DMat3, DQuat, DVec3};
use mbd_core::JointState;
use sim_rpo::docking::frames::Body;
use sim_rpo::docking::load_limits::SCM_CAPTURE_TORSION_NM;
use sim_rpo::docking::mechanism_sources::FREE_DRIFT_LIMIT_S;
use sim_rpo::docking::{
    CaptureLoadCheck, CaseDirections, ContactCase, ContactEnvelope, DockingBody, DockingInputs,
    DockingModel, DockingOutcome, DockingPhase, DockingSample, FixityLoadCheck, MechanismSpec,
    RunConfig, mated_interface_wrench, states_at_first_contact, states_hard_mated,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn servicer(mass_kg: f64) -> DockingBody {
    DockingBody {
        mass_kg,
        inertia_kg_m2: DMat3::from_diagonal(DVec3::new(0.45, 0.25, 0.45) * mass_kg),
        port_m: DVec3::new(0.0, 1.25, 0.0),
        port_rot: DQuat::from_mat3(&DMat3::from_cols(DVec3::Z, DVec3::X, DVec3::Y)),
    }
}

fn axial_target() -> DockingBody {
    DockingBody {
        mass_kg: 12_218.0,
        inertia_kg_m2: DMat3::from_diagonal(DVec3::new(39_206.0, 88_986.0, 93_890.0)),
        port_m: DVec3::new(-4.7, 0.0, 0.0),
        port_rot: DQuat::from_mat3(&DMat3::from_cols(DVec3::Y, DVec3::NEG_Z, DVec3::NEG_X)),
    }
}

fn tab_1_2_config1_client() -> DockingBody {
    let i_veh = DMat3::from_cols(
        DVec3::new(39_206.19, 359.29, -1_430.39),
        DVec3::new(359.29, 88_986.40, 363.36),
        DVec3::new(-1_430.39, 363.36, 93_890.40),
    );
    DockingBody::from_aft_vehicle_frame(
        12_218.417_67,
        i_veh,
        4.348_2,
        [0.68 * 0.0254, -7.34 * 0.0254],
    )
}

fn axial_factor(spec: &MechanismSpec) -> f64 {
    let h = &spec.hexapod;
    let cos = (h.ready_extension_m + h.base_depth_m) / h.length_at(h.ready_extension_m);
    6.0 * cos * cos
}

fn close(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance * expected.abs(),
        "{what}: {actual} against closed form {expected}"
    );
}

#[test]
fn elastic_axial_impact_matches_two_mass_closed_form() -> TestResult {
    let (body, client) = (servicer(600.0), axial_target());
    let mut spec = MechanismSpec::lids54_scm();
    spec.ring_mass_kg = 0.05;
    spec.hexapod.damping_n_s_m = 0.0;
    spec.hexapod.lunge_slip_n = 1.0e9;
    spec.magnets.precapture_resistance_n = 0.0;
    spec.magnets.pad_contact.damping_s_m = 0.0;
    spec.magnets.pad_contact.friction = 0.0;
    spec.sequence.contact_detect_n = 1.0e9;
    let v0 = 0.03;
    let model = DockingModel::new(&body, &client, spec)?;
    let (s0, c0) = states_at_first_contact(&body, &client, &spec, &ContactCase::aligned(v0));
    let config = RunConfig {
        output_dt_s: 0.0005,
        max_time_s: 0.4,
        tolerance: 1.0e-6,
        ..RunConfig::to_hard_dock()
    };
    let out = model.run(&s0, &c0, &config)?;

    let legs = axial_factor(&spec) * spec.hexapod.stiffness_n_m;
    let pads = 3.0 * spec.magnets.pad_contact.stiffness;
    let stiffness = legs * pads / (legs + pads);
    let reduced = body.mass_kg * client.mass_kg / (body.mass_kg + client.mass_kg);
    let peak = v0 * libm::sqrt(stiffness * reduced);
    let duration = core::f64::consts::PI * libm::sqrt(reduced / stiffness);
    let bounce = v0 * libm::sqrt(pads * spec.ring_mass_kg);
    let simulated = out.peaks.soft_capture.compression_n;
    assert!(simulated > 0.99 * peak && simulated < peak + 2.0 * bounce);

    let impulse: f64 = out.history.iter().map(|s| s.axial_n).sum::<f64>() * config.output_dt_s;
    close(impulse, 2.0 * reduced * v0, 0.01, "impulse");
    let cos = libm::sqrt(axial_factor(&spec) / 6.0);
    let carried = |s: &DockingSample| s.leg_force_n.iter().sum::<f64>() * cos;
    close(
        out.history.iter().map(carried).fold(0.0, f64::max),
        peak,
        0.01,
        "peak actuator load",
    );
    let touch = |s: &DockingSample| carried(s) > 0.002 * peak;
    let first = out.history.iter().position(touch).ok_or("never touched")?;
    let last = out
        .history
        .iter()
        .enumerate()
        .skip(first)
        .find_map(|(i, s)| (!touch(s)).then_some(i))
        .ok_or("never released")?;
    close(
        (last - first) as f64 * config.output_dt_s,
        duration,
        0.02,
        "contact duration",
    );
    let parting = (out.client.velocity_m_s - out.servicer.velocity_m_s).length();
    close(parting, v0, 0.01, "rebound speed");
    assert!(out.momentum.linear_drift_kg_m_s < 1.0e-8 * out.momentum.reference_kg_m_s);
    assert!(out.momentum.angular_drift_nms < 1.0e-6 * out.momentum.reference_kg_m_s);
    assert!(out.energy.residual_j().abs() < 1.0e-3 * out.energy.kinetic_start_j);
    assert!(out.energy.mechanism_work_j.abs() < 1.0e-2 * out.energy.kinetic_start_j);
    Ok(())
}

#[test]
fn ring_on_its_actuators_matches_damped_oscillator_closed_form() -> TestResult {
    let (body, client) = (servicer(2_000.0), axial_target());
    let mut spec = MechanismSpec::lids54_scm();
    spec.ring_mass_kg = 50.0;
    spec.hexapod.damping_n_s_m = 500.0;
    spec.hexapod.lunge_slip_n = 1.0e9;
    let model = DockingModel::new(&body, &client, spec)?;
    let (s0, mut c0) = states_hard_mated(&body, &client);
    c0.position_m += DVec3::Y * 50.0;
    let v0 = 0.01;
    let mut state = model.state(&s0, &c0)?;
    let kick = JointState::compliant_6dof(DVec3::ZERO, DVec3::Z * v0, DQuat::IDENTITY, DVec3::ZERO);
    model
        .model
        .set_joint_state(&mut state, Body::Ring.component(), &kick)?;
    let config = RunConfig {
        output_dt_s: 0.0005,
        max_time_s: 0.3,
        tolerance: 1.0e-8,
        ..RunConfig::to_hard_dock()
    };
    let out = model.run_state(state, v0, &config)?;

    let factor = axial_factor(&spec);
    let (k, c) = (
        factor * spec.hexapod.stiffness_n_m,
        factor * spec.hexapod.damping_n_s_m,
    );
    let reduced = (body.mass_kg - spec.ring_mass_kg) * spec.ring_mass_kg / body.mass_kg;
    let wn = libm::sqrt(k / reduced);
    let zeta = c / (2.0 * libm::sqrt(k * reduced));
    let wd = wn * libm::sqrt(1.0 - zeta * zeta);
    assert!(zeta < 1.0);
    let decay = |t: f64| libm::exp(-zeta * wn * t);
    let x = |t: f64| v0 / wd * decay(t) * libm::sin(wd * t);
    let v = |t: f64| v0 * decay(t) * (libm::cos(wd * t) - zeta * wn / wd * libm::sin(wd * t));
    let (mut worst_x, mut peak_force, mut peak_closed) = (0.0_f64, 0.0_f64, 0.0_f64);
    let cos = libm::sqrt(factor / 6.0);
    for s in &out.history {
        let ring_z = s.ring_in_port_m.get(2).copied().ok_or("no ring position")?;
        worst_x = worst_x.max((ring_z - spec.hexapod.ready_extension_m - x(s.time_s)).abs());
        peak_force = peak_force.max((s.leg_force_n.iter().sum::<f64>() * cos).abs());
        peak_closed = peak_closed.max((k * x(s.time_s) + c * v(s.time_s)).abs());
    }
    assert!(worst_x < 0.01 * (v0 / wd));
    close(peak_force, peak_closed, 0.01, "peak actuator force");
    let crossing = out
        .history
        .windows(2)
        .find_map(|w| match w {
            [a, b] => {
                let za = a.ring_in_port_m.get(2)? - spec.hexapod.ready_extension_m;
                let zb = b.ring_in_port_m.get(2)? - spec.hexapod.ready_extension_m;
                (za > 0.0 && zb <= 0.0).then_some(a.time_s + (b.time_s - a.time_s) * za / (za - zb))
            }
            _ => None,
        })
        .ok_or("the ring never returned")?;
    close(crossing, core::f64::consts::PI / wd, 0.005, "half period");
    assert!(out.energy.mechanism_work_j < 0.0);
    assert!(out.energy.residual_j().abs() < 1.0e-4 * out.energy.kinetic_start_j);
    assert!(out.momentum.linear_drift_kg_m_s < 1.0e-8 * out.momentum.reference_kg_m_s);
    Ok(())
}

#[test]
fn latched_interface_under_thrust_matches_rigid_body_statics() -> TestResult {
    let (body, client) = (servicer(1_282.0), tab_1_2_config1_client());
    let mut model = DockingModel::new(&body, &client, MechanismSpec::lids54_scm())?;
    model.mechanism.initial_phase = DockingPhase::HardDocked;
    model.mechanism.initial_extension_m = 0.0;
    let thrust = DVec3::new(0.0, 458.0, 0.0);
    let config = RunConfig {
        output_dt_s: 0.1,
        max_time_s: 8.0,
        settle_s: 8.0,
        inputs: DockingInputs {
            thrust_body_n: thrust,
            thrust_point_body_m: DVec3::ZERO,
        },
        ..RunConfig::to_hard_dock()
    };
    let (s0, c0) = states_hard_mated(&body, &client);
    let out = model.run(&s0, &c0, &config)?;
    assert_eq!(out.phase, DockingPhase::HardDocked);
    let last = out.history.last().ok_or("no history")?;
    let expected = mated_interface_wrench(&body, &client, thrust, DVec3::ZERO);
    close(last.axial_n, expected.force_n.z, 0.02, "axial load");
    close(
        last.bending_nm,
        libm::hypot(expected.moment_nm.x, expected.moment_nm.y),
        0.05,
        "bending moment",
    );
    assert!(out.momentum.linear_drift_kg_m_s < 1.0e-6 * out.momentum.thrust_impulse_ns);
    close(
        out.momentum.thrust_impulse_ns,
        458.0 * out.elapsed_s,
        1.0e-3,
        "impulse",
    );
    assert!(out.energy.residual_j().abs() < 1.0e-3 * out.energy.thrust_work_j);
    let fixity = FixityLoadCheck::of(&expected, &MechanismSpec::lids54_scm().hard_capture);
    assert!(fixity.least_margin() > 1.0);
    assert!(fixity.flange_reserve_n > 0.0);
    Ok(())
}

fn corner() -> ContactCase {
    ContactEnvelope::TAB_1_1.case(
        1.0,
        &CaseDirections {
            closing: 1.0,
            lateral_azimuth_rad: 0.3,
            lateral_rate_azimuth_rad: 2.0,
            tilt_azimuth_rad: 1.0,
            roll_sign: 1.0,
            angular_rate_signs: DVec3::new(1.0, -1.0, 1.0),
        },
    )
}

#[test]
fn integration_tolerance_is_converged() -> TestResult {
    let (body, client) = (servicer(600.0), tab_1_2_config1_client());
    let spec =
        MechanismSpec::lids54_scm_for(body.mass_kg, client.mass_kg).with_post_contact_thrust();
    let model = DockingModel::new(&body, &client, spec)?;
    let (s0, c0) = states_at_first_contact(&body, &client, &spec, &corner());
    let run = |tolerance: f64| {
        model.run(
            &s0,
            &c0,
            &RunConfig {
                tolerance,
                ..RunConfig::to_retraction()
            },
        )
    };
    let (coarse, fine) = (run(RunConfig::to_retraction().tolerance)?, run(1.0e-6)?);
    assert!(coarse.reached(DockingPhase::Retract) && fine.reached(DockingPhase::Retract));
    let (a, b) = (&coarse.peaks.soft_capture, &fine.peaks.soft_capture);
    close(a.shear_n, b.shear_n, 0.05, "peak shear");
    let seat = |o: &DockingOutcome| {
        o.peaks
            .striker_compression_n
            .iter()
            .copied()
            .fold(0.0, f64::max)
    };
    close(seat(&coarse), seat(&fine), 0.05, "peak striker seat");
    assert!(a.torsion_nm.max(b.torsion_nm) < 0.1 * SCM_CAPTURE_TORSION_NM);
    assert!(a.bending_nm.max(b.bending_nm) < 0.5 * SCM_CAPTURE_TORSION_NM);
    close(coarse.status.capture_s, fine.status.capture_s, 0.02, "cap");
    Ok(())
}

#[test]
fn complete_docking_reaches_preload_and_keeps_its_books() -> TestResult {
    let (body, client) = (servicer(600.0), tab_1_2_config1_client());
    let spec = MechanismSpec::lids54_scm_for(body.mass_kg, client.mass_kg);
    let model = DockingModel::new(&body, &client, spec)?;
    let (s0, c0) = states_at_first_contact(&body, &client, &spec, &ContactCase::aligned(0.03));
    let out = model.run(&s0, &c0, &RunConfig::to_hard_dock())?;
    assert_eq!(out.phase, DockingPhase::HardDocked);
    assert!(out.status.hard_dock_s < FREE_DRIFT_LIMIT_S);
    close(
        out.peaks.hook_n,
        spec.hard_capture.preload_n,
        0.05,
        "hook preload",
    );
    let cap = CaptureLoadCheck::of(&out.peaks);
    assert!(cap.least_margin() > 0.0, "{cap:?}");
    let last = out.history.last().ok_or("no history")?;
    let gap = last.scm_in_port_m.get(2).copied().ok_or("no gap")?;
    assert!(gap.abs() < 0.001, "flanges {gap} m apart");
    let rate = DVec3::from_array(last.scm_rate_in_port_m_s).length();
    assert!(rate < 1.0e-4, "relative rate {rate} m/s after lock");
    assert!(out.momentum.thrust_impulse_ns == 0.0);
    assert!(out.momentum.linear_drift_kg_m_s < 1.0e-6 * out.momentum.reference_kg_m_s);
    assert!(out.momentum.angular_drift_nms < 1.0e-3 * out.momentum.reference_kg_m_s);
    assert!(out.energy.residual_j().abs() < 0.01 * out.energy.kinetic_start_j);

    let pct_spec =
        MechanismSpec::lids54_scm_for(1_240.0, client.mass_kg).with_reach_within_thrust(36.2);
    assert!(pct_spec.sequence.post_contact_thrust_n <= 36.2 + 1.0e-9);
    assert!(pct_spec.sequence.post_contact_thrust_n > 0.0);
    Ok(())
}
