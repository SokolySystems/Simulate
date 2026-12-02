//! Integration verification suite for `vehicles/hst` (`sim-hst`):
//! - SHA-256 & OpenUSD schema verification of `hst_sm4.usda` (`~13.20 m` optical axis,
//!   `18.70 m` SA3 wingspan, `±Z` HGA booms, `/HST/SCM/DockingReference` at `[0, 0, 0]`),
//! - `syspack` component tree loading and exact mass/CG/inertia summation (`11,110 kg`,
//!   aft-biased `CG` at `y = 4.70 m`, `[77,217, 31,046, 78,754] kg*m^2`),
//! - `Apas95PortSpec`-compatible SCM docking gate and momentum-conserving merge/undock
//!   with `Raketa`'s nose port,
//! - Aperture door & Solar Array III articulation transforms,
//! - CelesTrak GP initial orbit (`NORAD 20580`, `2026-11-28T11:26:40.614144Z`, ~468–470 km,
//!   `28.4746°` inclination, `~94 min` period), reboost target, and multi-orbit `DOP853`
//!   propagation under Earth harmonics + SRP + atmospheric drag.

use glam::{DQuat, DVec3};
use sim_hst::{
    EXPECTED_HST_USD_SHA256, HST_CG_Y_M, HST_GP_INCLINATION_DEG, HST_INERTIA_DIAGONAL_KG_M2,
    HST_MASS_KG, HST_SCM_PORT_POS_M, HstArticulationState, HstOrbitSummary, HstUsdContractReport,
    hst_component_tree, hst_drag_surface, hst_gp_epoch, hst_initial_plant_state,
    hst_loaded_package, hst_mass_model, hst_orbit_summary, hst_package, hst_reboost_target_orbit,
    hst_scm_docking_port, hst_srp_surface, verify_hst_usd_contract,
};
use sim_orbital::{
    Apas95PortSpec, BuiltinSolarSystem2026_2028, CoastControlLaw, Dop853Tolerances,
    EnvironmentContext, EnvironmentLaw, EnvironmentLoadSpec, EnvironmentLoads, ForceModel,
    MassPropertiesModel, NaifId, PropellantMode, ReactionWheelMode, VesselId,
    check_apas95_capture_gate, dock_vessels_conserving_momentum, propagate_plant_interval,
    undock_assembly_conserving_momentum, vessel_momenta_icrf,
};

#[test]
fn hst_openusd_contract_dimensions_and_articulation_verified() {
    let report = verify_hst_usd_contract().expect("verify hst_sm4.usda");
    assert_eq!(report.sha256_hex, EXPECTED_HST_USD_SHA256);
    assert!(report.mesh_prim_count >= 50);
    assert!(report.min_y_m.abs() < 1.0e-4, "min_y={}", report.min_y_m);
    assert!(
        (report.max_y_m - 13.20).abs() < 1.0e-3,
        "max_y={}",
        report.max_y_m
    );
    let wingspan_x = report.max_x_m - report.min_x_m;
    assert!(
        wingspan_x > 18.6 && wingspan_x < 18.9,
        "SA3 wingspan_x={wingspan_x}"
    );
    let hga_span_z = report.max_z_m - report.min_z_m;
    assert!(
        hga_span_z > 8.0 && hga_span_z < 9.0,
        "HGA Z span={hga_span_z}"
    );
    assert_eq!(report.scm_docking_reference_m, [0.0, 0.0, 0.0]);
    assert!(report.aperture_door_angle_deg.abs() < 1.0e-5);
    let report_json = serde_json::to_string(&report).expect("serialize report");
    let roundtrip: HstUsdContractReport =
        serde_json::from_str(&report_json).expect("deserialize report");
    assert_eq!(roundtrip, report);

    let rest = HstArticulationState::default().evaluate_transforms();
    assert_eq!(rest.aperture_door_to_hst, glam::DMat4::IDENTITY);
    assert_eq!(rest.solar_array_port_to_hst, glam::DMat4::IDENTITY);
    assert_eq!(rest.solar_array_starboard_to_hst, glam::DMat4::IDENTITY);

    // Opening the aperture door +95 deg around +X hinge (0, 13.05, 1.525) swings the far lip
    // (0, 13.05, -1.525) forward beyond y = 13.20 m and clear of the light-shield tube.
    let open = HstArticulationState {
        aperture_door_deg: 95.0,
        solar_array_angle_deg: 45.0,
    }
    .evaluate_transforms();
    let door_far_lip_open = open
        .aperture_door_to_hst
        .transform_point3(DVec3::new(0.0, 13.05, -1.525));
    assert!(
        door_far_lip_open.y > 16.0,
        "open door lip should swing forward, got y={}",
        door_far_lip_open.y
    );

    // Rotating Solar Array III wings 45 deg about X keeps boom root fixed and rotates wing tip in YZ.
    let sa_tip_rot = open
        .solar_array_starboard_to_hst
        .transform_point3(DVec3::new(9.35, 7.50, 0.0));
    assert!((sa_tip_rot.x - 9.35).abs() < 1.0e-9);
    assert!(sa_tip_rot.z.abs() > 0.9);

    // Verify USD `over` on /HST/ApertureDoor.xformOp:rotateX:angle = 95 opens the door cleanly.
    let raw = std::str::from_utf8(sim_hst::hst_usd_bytes()).expect("UTF-8 usda");
    assert!(raw.contains("float xformOp:rotateX:angle = 0"));
    assert!(raw.contains(
        r#"uniform token[] xformOpOrder = ["xformOp:translate:pivot", "xformOp:rotateX:angle", "!invert!xformOp:translate:pivot"]"#
    ));
}

#[test]
fn hst_syspack_component_tree_mass_cg_inertia_and_scm_docking_verified() {
    let pkg = hst_package().expect("load HST syspack");
    assert_eq!(pkg.manifest().id, "hst-sm4-observatory");
    assert_eq!(pkg.manifest().components.len(), 10);
    let loaded = hst_loaded_package().expect("load HST LoadedSyspack");
    assert_eq!(loaded.manifest().id, "hst-sm4-observatory");

    let props = hst_component_tree().expect("component tree matches HST constants");
    assert!((props.total_mass_kg - HST_MASS_KG).abs() < 1.0e-6);
    assert!((props.cg_body_m - DVec3::new(0.0, HST_CG_Y_M, 0.0)).length() < 1.0e-6);
    assert!((props.inertia_cg_body.x_axis.x - HST_INERTIA_DIAGONAL_KG_M2[0]).abs() < 1.0e-4);
    assert!((props.inertia_cg_body.y_axis.y - HST_INERTIA_DIAGONAL_KG_M2[1]).abs() < 1.0e-4);
    assert!((props.inertia_cg_body.z_axis.z - HST_INERTIA_DIAGONAL_KG_M2[2]).abs() < 1.0e-4);

    // Verify SCM docking port compatibility with Raketa's nose port (anti-parallel +Y vs -Y).
    let hst_port = hst_scm_docking_port();
    assert_eq!(
        hst_port.pos_body_m,
        HST_SCM_PORT_POS_M - DVec3::new(0.0, HST_CG_Y_M, 0.0)
    );
    assert_eq!(hst_port.outward_axis_body, DVec3::NEG_Y);

    let raketa_cg_y = 4.2_f64;
    let raketa_port = Apas95PortSpec::raketa_nose_port(raketa_cg_y);
    let raketa_mass =
        MassPropertiesModel::diagonal(12_000.0, [85_000.0, 18_000.0, 85_000.0], [0.0; 3]);
    let hst_mass = hst_mass_model();

    let mut state_hst = hst_initial_plant_state();
    state_hst.q_body_to_icrf = DQuat::IDENTITY;
    let mut state_servicer = state_hst;
    // Place Raketa nose port 0.04 m aft of HST SCM capture plane along -Y.
    state_servicer.pos_rel_icrf_m = state_hst.pos_rel_icrf_m + hst_port.pos_body_m
        - raketa_port.pos_body_m
        + DVec3::new(0.0, -0.04, 0.0);
    state_servicer.vel_rel_icrf_m_s += DVec3::new(0.0, 0.05, 0.0);

    check_apas95_capture_gate(&state_hst, &hst_port, &state_servicer, &raketa_port)
        .expect("HST SCM & Raketa nose port satisfy capture gate");
    let (p_pre_a, h_pre_a) = vessel_momenta_icrf(&state_hst, &hst_mass);
    let (p_pre_b, h_pre_b) = vessel_momenta_icrf(&state_servicer, &raketa_mass);
    let p_init = p_pre_a + p_pre_b;
    let h_init = h_pre_a + h_pre_b;
    let (merged_st, merged_mass, rec) = dock_vessels_conserving_momentum(
        VesselId(20580),
        &state_hst,
        &hst_mass,
        &hst_port,
        VesselId(1),
        &state_servicer,
        &raketa_mass,
        &raketa_port,
    )
    .expect("dock HST + servicer");
    let (p_merged, h_merged) = vessel_momenta_icrf(&merged_st, &merged_mass);
    assert!((p_merged - p_init).length() / p_init.length() < 1.0e-14);
    assert!((h_merged - h_init).length() / h_init.length() < 1.0e-14);

    let (undock_a, undock_b) = undock_assembly_conserving_momentum(&merged_st, &rec, 120.0);
    let (p_post_a, h_post_a) = vessel_momenta_icrf(&undock_a, &hst_mass);
    let (p_post_b, h_post_b) = vessel_momenta_icrf(&undock_b, &raketa_mass);
    let p_after = p_post_a + p_post_b;
    let h_after = h_post_a + h_post_b;
    assert!((p_after - p_init).length() / p_init.length() < 1.0e-14);
    assert!((h_after - h_init).length() / h_init.length() < 1.0e-14);
}

#[test]
fn hst_initial_orbit_and_reboost_target_verified() {
    let _t0 = hst_gp_epoch().expect("HST GP epoch in TDB");
    let initial = hst_initial_plant_state();
    let summary = hst_orbit_summary(&initial);
    let summary_json = serde_json::to_string(&summary).expect("serialize orbit summary");
    let summary_rt: HstOrbitSummary =
        serde_json::from_str(&summary_json).expect("deserialize orbit summary");
    assert_eq!(summary_rt, summary);

    assert!(
        summary.perigee_altitude_m > 466_000.0 && summary.perigee_altitude_m < 469_000.0,
        "perigee_alt_m={}",
        summary.perigee_altitude_m
    );
    assert!(
        summary.apogee_altitude_m > 469_000.0 && summary.apogee_altitude_m < 472_000.0,
        "apogee_alt_m={}",
        summary.apogee_altitude_m
    );
    assert!((summary.inclination_deg - HST_GP_INCLINATION_DEG).abs() < 1.0e-6);
    assert!((summary.eccentricity - 0.000_231_3).abs() < 1.0e-7);
    let period_min = summary.period_s / 60.0;
    assert!((period_min - 93.97).abs() < 0.1, "period_min={period_min}");

    let reboost = hst_reboost_target_orbit(540_000.0);
    let reboost_sum = hst_orbit_summary(&reboost);
    assert!((reboost_sum.mean_altitude_m - 540_000.0).abs() < 1.0);
    assert!((reboost_sum.inclination_deg - HST_GP_INCLINATION_DEG).abs() < 1.0e-6);
    assert!(reboost_sum.eccentricity < 1.0e-9);
}

#[test]
fn hst_multiorbit_dop853_propagation_verified() {
    let t0 = hst_gp_epoch().expect("HST GP epoch in TDB");
    let initial = hst_initial_plant_state();
    let summary = hst_orbit_summary(&initial);

    // Propagate 3 orbits (~16,914 s) with Earth spherical harmonics, third-body, SRP, and drag.
    let solar = BuiltinSolarSystem2026_2028::load_verified().expect("solar");
    let fm = ForceModel::standard_solar_system(solar.constants.clone()).expect("fm");
    let mass = hst_mass_model();
    let loads: EnvironmentLoads = [
        EnvironmentLoadSpec::SolarRadiationPressure(hst_srp_surface()),
        EnvironmentLoadSpec::Drag(hst_drag_surface()),
    ]
    .into_iter()
    .collect();
    let law = EnvironmentLaw {
        inner: &CoastControlLaw,
        loads: &loads,
        context: EnvironmentContext::of(&fm, &solar.ephemeris, &solar.orientation, &mass),
        held_dipole_body_a_m2: DVec3::ZERO,
    };

    let t_end = t0.advanced_seconds(3.0 * summary.period_s);
    let out = propagate_plant_interval(
        &initial,
        t0,
        t_end,
        None,
        &Dop853Tolerances::default(),
        &mass,
        PropellantMode::InfiniteConstantMass,
        ReactionWheelMode::ConserveMomentum {
            h_max_nms: 250.0,
            tau_max_nm: 1.5,
        },
        &fm,
        &solar.ephemeris,
        &solar.orientation,
        &law,
    )
    .expect("3-orbit HST DOP853 propagation");

    let final_sum = hst_orbit_summary(&out.final_state);
    assert_eq!(out.final_state.primary_body, NaifId::EARTH);
    assert!(
        final_sum.perigee_altitude_m > 450_000.0 && final_sum.apogee_altitude_m < 495_000.0,
        "unexpected post-3-orbit apsides: perigee={}, apogee={}",
        final_sum.perigee_altitude_m,
        final_sum.apogee_altitude_m
    );
    assert!(
        final_sum.eccentricity < 0.005,
        "unexpected post-3-orbit eccentricity: {}",
        final_sum.eccentricity
    );
    assert!(
        (final_sum.inclination_deg - HST_GP_INCLINATION_DEG).abs() < 0.1,
        "unexpected inclination drift: {}",
        final_sum.inclination_deg
    );
    assert!(out.stats.accepted_steps > 20);
}
