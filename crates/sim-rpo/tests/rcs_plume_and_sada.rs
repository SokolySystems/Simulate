//! Integration tests for pure 6-axis RCS pod authority, slew/wrench limits,
//! Simons/Hoffman far-field vacuum plume heating, and dual-spacecraft SADA sun tracking.

use glam::{DQuat, DVec3};
use sim_rpo::plume::{BLANKET_OUTER_LAYER, Plume};
use sim_rpo::rcs::{
    RcsMassProperties, RcsPod, RcsWrenchLimits, SlewLimits, pod_thrusters, rcs_authority,
    thruster_slew_propellant_kg,
};
use sim_rpo::sada::{
    CLIENT_SA3_REST_NORMAL, SERVICER_WING_REST_NORMAL, SadaSunTrackerState,
    active_panel_world_normal,
};

fn tetrahedral_pods() -> [RcsPod; 4] {
    [
        RcsPod {
            name: "FwdStbdPosZ",
            position_m: DVec3::new(0.72, -0.74, 0.72),
            roll_jet_cant_deg: 0.0,
            z_jet_cant_deg: 0.0,
        },
        RcsPod {
            name: "FwdPortNegZ",
            position_m: DVec3::new(-0.72, -0.74, -0.72),
            roll_jet_cant_deg: 0.0,
            z_jet_cant_deg: 0.0,
        },
        RcsPod {
            name: "AftStbdNegZ",
            position_m: DVec3::new(0.72, -2.55, -0.72),
            roll_jet_cant_deg: 0.0,
            z_jet_cant_deg: 0.0,
        },
        RcsPod {
            name: "AftPortPosZ",
            position_m: DVec3::new(-0.72, -2.55, 0.72),
            roll_jet_cant_deg: 0.0,
            z_jet_cant_deg: 0.0,
        },
    ]
}

#[test]
fn tetrahedral_pods_deliver_symmetric_six_axis_authority_and_slew_budget() {
    let pods = tetrahedral_pods();
    let thrusters = pod_thrusters(&pods, -1.645, 22.0);
    assert_eq!(thrusters.len(), 16);

    let wet_props = RcsMassProperties {
        mass_kg: 1_245.9,
        cg_m: DVec3::new(0.0, -1.578, 0.0),
        inertia_diagonal_kg_m2: [985.0, 575.0, 1_119.0],
    };
    let dry_props = RcsMassProperties {
        mass_kg: 760.0,
        cg_m: DVec3::new(0.0, -1.62, 0.0),
        inertia_diagonal_kg_m2: [800.0, 480.0, 900.0],
    };
    let wet = rcs_authority(&thrusters, &wet_props);
    let dry = rcs_authority(&thrusters, &dry_props);

    for axis in wet.translation.iter().chain(wet.rotation.iter()) {
        assert!(axis.pure_n_or_nm > 30.0, "weak axis: {axis:?}");
        assert!(axis.residual < 1.0e-3, "cross-axis residual: {axis:?}");
    }
    assert!(wet.min_translation_accel_m_s2() > 0.02);
    assert!(wet.min_axial_accel_m_s2() > 0.02);
    assert!(wet.min_angular_accel_rad_s2() > 0.04);

    let limits = RcsWrenchLimits::interpolate(&wet, &dry, 0.5, 228.0);
    assert!(limits.min_force_n() > 30.0);
    assert!(limits.min_torque_nm() > 50.0);

    let f_cmd = DVec3::new(200.0, 0.0, 0.0);
    let f_ach = limits.achievable_force(f_cmd);
    assert!(f_ach.x > 30.0 && f_ach.x <= limits.force_limit_along(DVec3::X) + 1.0e-9);
    assert!(limits.fired_for_force(f_ach) >= f_ach.length());
    assert!(limits.effective_exhaust_velocity_m_s(f_ach) <= limits.exhaust_velocity_m_s);

    let t_cmd = DVec3::new(0.0, 500.0, 0.0);
    let t_ach = limits.achievable_torque(t_cmd);
    assert!(t_ach.y > 40.0 && t_ach.y <= limits.torque_nm.get(2).copied().unwrap_or(0.0) + 1.0e-9);

    let slew = SlewLimits::wheels(0.4619, 27.71, 1_119.0);
    assert!(slew.duration_s(core::f64::consts::PI) > 100.0);
    assert!(slew.rate_for_remaining(0.5) <= slew.rate_rad_s);
    let prop_kg = thruster_slew_propellant_kg(&limits, 1_119.0, core::f64::consts::PI);
    assert!(prop_kg > 0.0 && prop_kg < 0.2);
}

#[test]
fn vacuum_plume_conserves_axial_momentum_and_decays_off_axis() {
    let plume = Plume::of(22.0, 228.0);
    assert!(plume.exit_mach > 5.0 && plume.limit_angle_rad.to_degrees() > 80.0);
    let outside_30 = plume.momentum_outside(30.0);
    let outside_45 = plume.momentum_outside(45.0);
    assert!(outside_30 > 0.15 && outside_30 < 0.40);
    assert!(outside_45 < 0.05);

    let q0 = plume.heating_w_m2(1.0, 0.0);
    let q30 = plume.heating_w_m2(1.0, 30.0_f64.to_radians());
    let q60 = plume.heating_w_m2(1.0, 60.0_f64.to_radians());
    assert!(q0 > q30 && q30 > q60);
    assert!(plume.keep_out_distance_m(30.0_f64.to_radians()) < plume.keep_out_distance_m(0.0));
    assert!(BLANKET_OUTER_LAYER.equilibrium_c(136.0) < BLANKET_OUTER_LAYER.continuous_max_c);
}

#[test]
fn dual_spacecraft_sada_aligns_both_arrays_and_enforces_brake_lock() {
    let sun = DVec3::new(0.0, 0.4, 0.9165).normalize();
    let q_serv = DQuat::from_rotation_x(0.35);
    let q_client = DQuat::from_rotation_x(-0.25);

    let mut tracker = SadaSunTrackerState::snapped_to_sun(sun, q_serv, q_client);
    let telem = tracker.telemetry(sun, q_serv, q_client);
    assert!(telem.inter_array_alignment_deg < 1.0e-6);
    assert!(telem.client_incidence_deg < 1.0e-6);
    assert!(telem.client_incidence_ok);

    let n_srv =
        active_panel_world_normal(SERVICER_WING_REST_NORMAL, q_serv, telem.servicer_wing_deg);
    let n_cli = active_panel_world_normal(CLIENT_SA3_REST_NORMAL, q_client, telem.client_sada_deg);
    assert!((n_srv.dot(n_cli) - 1.0).abs() < 1.0e-12);

    let shifted_sun = DVec3::new(0.0, -0.3, 0.9539).normalize();
    let held_client_deg = tracker.client_sada_deg;
    let locked_step = tracker.step_toward_sun(shifted_sun, q_serv, q_client, 5.0, true);
    assert!((locked_step.client_sada_deg - held_client_deg).abs() < 1.0e-12);

    for _ in 0..400 {
        tracker.step_toward_sun(shifted_sun, q_serv, q_client, 1.0, false);
    }
    let settled = tracker.telemetry(shifted_sun, q_serv, q_client);
    assert!(settled.inter_array_alignment_deg < 0.05);
    assert!(settled.client_incidence_ok);
}
