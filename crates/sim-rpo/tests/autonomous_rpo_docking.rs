//! Integration tests for autonomous RPO corridor capture, CAM abort escape,
//! LVLH/CW relative guidance, and reusable OpenUSD docking port generators.

use std::{borrow::Cow, error::Error, io, time::SystemTime};

use glam::{DMat3, DQuat, DVec3};
use openusd::{
    ar::{Asset, AssetBuffer, ResolvedPath, Resolver},
    sdf,
    usd::Stage,
};
use sim_orbital::{
    ContinuousControlLaw, ContinuousPlantState, MassPropertiesModel, NaifId, TdbEpoch,
    check_apas95_capture_gate, dock_vessels_conserving_momentum, propagate_kepler_universal,
    quat_normalize_portable, quat_omega_derivative, quat_rotate_vec_portable,
};
use sim_rpo::{
    DockingPortEnvelope, DockingPortMount, RpoActuatorConfig, RpoDockingController, RpoPhase,
    RpoSafetyConfig, TargetOrbitReference, cw_state_transition_pos_vel, cw_two_impulse_transfer,
    generate_apas95_usda, generate_lids54_active_usda, generate_lids54_passive_scm_usda,
    icrf_to_lvlh_frame, icrf_to_lvlh_relative, lvlh_to_icrf_relative,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const EARTH_MU_M3_S2: f64 = 3.986_004_418e14;
const LEO_RADIUS_M: f64 = 6_378_137.0 + 540_000.0;

fn circular_target_state()
-> TestResult<(ContinuousPlantState, DockingPortMount, MassPropertiesModel)> {
    let v_circ = libm::sqrt(EARTH_MU_M3_S2 / LEO_RADIUS_M);
    let pos = DVec3::new(LEO_RADIUS_M, 0.0, 0.0);
    let vel = DVec3::new(0.0, v_circ, 0.0);
    let (r_icrf_to_lvlh, omega_orb) = icrf_to_lvlh_frame(pos, vel)?;
    let r_lvlh_to_icrf = r_icrf_to_lvlh.transpose();
    // Target body +Y = +V-bar (LVLH +X), +Z = +H-bar (LVLH +Y), +X = -R-bar (LVLH +Z zenith).
    let v_hat = r_lvlh_to_icrf.x_axis;
    let h_hat = r_lvlh_to_icrf.y_axis;
    let r_hat = r_lvlh_to_icrf.z_axis;
    let q_t = quat_normalize_portable(DQuat::from_mat3(&DMat3::from_cols(r_hat, v_hat, h_hat)));
    let state = ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: pos,
        vel_rel_icrf_m_s: vel,
        q_body_to_icrf: q_t,
        omega_body_rad_s: DVec3::new(0.0, 0.0, omega_orb),
        propellant_mass_kg: 0.0,
        h_rw_body_nms: DVec3::ZERO,
    };
    let mount = DockingPortMount::new(DVec3::new(0.0, -3.2, 0.0), DVec3::NEG_Y, DVec3::Z);
    let mass = MassPropertiesModel::diagonal(11_110.0, [77_000.0, 15_000.0, 77_000.0], [0.0; 3]);
    Ok((state, mount, mass))
}

fn step_6dof_two_body(
    state: &mut ContinuousPlantState,
    mass: &MassPropertiesModel,
    rcs_force_body_n: DVec3,
    rw_torque_body_nm: DVec3,
    dt_s: f64,
) {
    let substeps = 4_u32;
    let h = dt_s / f64::from(substeps);
    let m = mass.total_mass_kg(state.propellant_mass_kg);
    let i_mat = mass.inertia_tensor(state.propellant_mass_kg);
    let inv_i = i_mat.inverse();

    let mut step = 0_u32;
    while step < substeps {
        let (r_k, v_k) = propagate_kepler_universal(
            state.pos_rel_icrf_m,
            state.vel_rel_icrf_m_s,
            h,
            EARTH_MU_M3_S2,
        );
        let q = quat_normalize_portable(state.q_body_to_icrf);
        let a_rcs_icrf = quat_rotate_vec_portable(q, rcs_force_body_n) / m;
        state.pos_rel_icrf_m = r_k + 0.5 * a_rcs_icrf * h * h;
        state.vel_rel_icrf_m_s = v_k + a_rcs_icrf * h;

        let w = state.omega_body_rad_s;
        let gyro = w.cross(i_mat * w + state.h_rw_body_nms);
        let w_dot = inv_i * (rw_torque_body_nm - gyro);
        let q_dot = quat_omega_derivative(q, w);
        state.q_body_to_icrf = quat_normalize_portable(q + q_dot * h);
        state.omega_body_rad_s = w + w_dot * h;
        state.h_rw_body_nms -= rw_torque_body_nm * h;
        step = step.wrapping_add(1);
    }
}

fn spawn_chaser_at_lvlh(
    target: &ContinuousPlantState,
    target_mount: &DockingPortMount,
    chaser_mount: &DockingPortMount,
    pos_lvlh_m: DVec3,
    vel_lvlh_m_s: DVec3,
    att_err_deg: f64,
    roll_err_deg: f64,
) -> TestResult<ContinuousPlantState> {
    let qt = quat_normalize_portable(target.q_body_to_icrf);
    let tgt_port_icrf =
        target.pos_rel_icrf_m + quat_rotate_vec_portable(qt, target_mount.pos_body_m);
    let tgt_lvlh = icrf_to_lvlh_relative(
        target.pos_rel_icrf_m,
        target.vel_rel_icrf_m_s,
        tgt_port_icrf,
        target.vel_rel_icrf_m_s,
    )?;
    let (_, omega_orb) = icrf_to_lvlh_frame(target.pos_rel_icrf_m, target.vel_rel_icrf_m_s)?;
    let chaser_lvlh = sim_rpo::LvlhState {
        pos_lvlh_m: tgt_lvlh.pos_lvlh_m + pos_lvlh_m,
        vel_lvlh_m_s,
        mean_motion_rad_s: omega_orb,
    };
    let (port_pos_icrf, port_vel_icrf) =
        lvlh_to_icrf_relative(target.pos_rel_icrf_m, target.vel_rel_icrf_m_s, &chaser_lvlh)?;
    let q_pert = DQuat::from_euler(
        glam::EulerRot::YZX,
        roll_err_deg.to_radians(),
        att_err_deg.to_radians(),
        0.0,
    );
    let qc = quat_normalize_portable(qt * q_pert);
    let cg_pos = port_pos_icrf - quat_rotate_vec_portable(qc, chaser_mount.pos_body_m);
    Ok(ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: cg_pos,
        vel_rel_icrf_m_s: port_vel_icrf,
        q_body_to_icrf: qc,
        omega_body_rad_s: DVec3::new(0.0, 0.0, omega_orb),
        propellant_mass_kg: 120.0,
        h_rw_body_nms: DVec3::ZERO,
    })
}

fn run_capture_loop(
    ctrl: &mut RpoDockingController,
    chaser: &mut ContinuousPlantState,
    chaser_mass: &MassPropertiesModel,
    target: &mut ContinuousPlantState,
    target_mass: &MassPropertiesModel,
    envelope: &DockingPortEnvelope,
) -> TestResult<(bool, bool, bool, bool, bool)> {
    let mut saw_correction = false;
    let mut saw_s3 = false;
    let mut saw_terminal = false;
    let mut saw_cam = false;
    let mut docked = false;
    for _ in 0..2_400_u32 {
        let out = ctrl.evaluate_rpo_step(chaser, target, chaser_mass, envelope)?;
        assert!(
            out.telemetry.closing_speed_m_s < 0.20,
            "closing speed {:.4} m/s violated < 0.20 m/s cap in phase {:?}",
            out.telemetry.closing_speed_m_s,
            out.next_phase
        );
        assert!(
            out.telemetry.target_closing_speed_m_s < 0.20,
            "target closing speed {:.4} m/s violated < 0.20 m/s cap",
            out.telemetry.target_closing_speed_m_s
        );
        match out.next_phase {
            RpoPhase::CorridorAlignmentCorrection => saw_correction = true,
            RpoPhase::FinalApproachS3 => saw_s3 = true,
            RpoPhase::TerminalSoftCapture => saw_terminal = true,
            RpoPhase::HardDockComplete => {
                docked = true;
                break;
            }
            RpoPhase::AbortCam => {
                saw_cam = true;
                break;
            }
            _ => {}
        }
        step_6dof_two_body(
            chaser,
            chaser_mass,
            out.wrench.rcs_force_body_n,
            out.wrench.rw_torque_cmd_body_nm,
            0.5,
        );
        step_6dof_two_body(target, target_mass, DVec3::ZERO, DVec3::ZERO, 0.5);
    }
    Ok((saw_correction, saw_s3, saw_terminal, docked, saw_cam))
}

#[test]
fn off_corridor_rpo_converges_and_satisfies_lids54_tab_1_1_all_axes() -> TestResult {
    let (mut target, target_mount, target_mass) = circular_target_state()?;
    let chaser_mount = DockingPortMount::new(DVec3::new(0.0, 3.0, 0.0), DVec3::Y, DVec3::Z);
    let chaser_mass = MassPropertiesModel::diagonal(2_400.0, [4_500.0, 1_800.0, 4_500.0], [0.0; 3]);
    let envelope = DockingPortEnvelope::lids54_hst_tab_1_1();

    let mut chaser = spawn_chaser_at_lvlh(
        &target,
        &target_mount,
        &chaser_mount,
        DVec3::new(-35.0, -1.8, 2.4),
        DVec3::new(0.06, 0.04, -0.05),
        10.0,
        9.8,
    )?;
    let initial_check =
        envelope.check_contact_envelope(&chaser, &chaser_mount, &target, &target_mount)?;
    let init_total_att = libm::hypot(
        initial_check.xy_rss_misalignment_deg,
        initial_check.z_twist_deg,
    );
    assert!(init_total_att > 13.5, "got {init_total_att}");

    let mut ctrl = RpoDockingController::new(
        RpoPhase::KosEntryClosingS2,
        RpoSafetyConfig::default(),
        RpoActuatorConfig::default(),
        chaser_mount,
        target_mount,
        chaser_mass,
    );
    ctrl.target_reference = Some(TargetOrbitReference {
        epoch0: TdbEpoch::J2000,
        initial_state: target,
        mu_m3_s2: EARTH_MU_M3_S2,
        target_inertia_body_kg_m2: None,
    });
    assert!(
        ctrl.evaluate_stage(0.0, TdbEpoch::J2000, &chaser)
            .rcs_force_body_n
            .length_squared()
            > 0.0
    );

    let (saw_correction, saw_s3, saw_terminal, docked, saw_cam) = run_capture_loop(
        &mut ctrl,
        &mut chaser,
        &chaser_mass,
        &mut target,
        &target_mass,
        &envelope,
    )?;
    assert!(!saw_cam, "unexpected CAM during off-corridor recovery");
    assert!(saw_correction && saw_s3 && saw_terminal && docked);

    let final_check =
        envelope.check_contact_envelope(&chaser, &chaser_mount, &target, &target_mount)?;
    assert!(final_check.passed, "Tab 1-1 failed: {final_check:?}");
    verify_sim_orbital_mate(
        &envelope,
        &target,
        &target_mass,
        &target_mount,
        &chaser,
        &chaser_mass,
        &chaser_mount,
    )
}

fn verify_sim_orbital_mate(
    envelope: &DockingPortEnvelope,
    target: &ContinuousPlantState,
    target_mass: &MassPropertiesModel,
    target_mount: &DockingPortMount,
    chaser: &ContinuousPlantState,
    chaser_mass: &MassPropertiesModel,
    chaser_mount: &DockingPortMount,
) -> TestResult {
    let tgt_apas =
        envelope.to_apas95_port_spec(target_mount.pos_body_m, target_mount.outward_axis_body);
    let chs_apas =
        envelope.to_apas95_port_spec(chaser_mount.pos_body_m, chaser_mount.outward_axis_body);
    check_apas95_capture_gate(target, &tgt_apas, chaser, &chs_apas)?;
    let (_, _, record) = dock_vessels_conserving_momentum(
        sim_orbital::VesselId(1),
        target,
        target_mass,
        &tgt_apas,
        sim_orbital::VesselId(2),
        chaser,
        chaser_mass,
        &chs_apas,
    )?;
    assert_eq!(record.vessel_a, sim_orbital::VesselId(1));
    Ok(())
}

#[test]
fn injected_kos_anomaly_triggers_abort_cam_and_escapes_kos() -> TestResult {
    let (mut target, target_mount, target_mass) = circular_target_state()?;
    let chaser_mount = DockingPortMount::new(DVec3::new(0.0, 3.0, 0.0), DVec3::Y, DVec3::Z);
    let chaser_mass = MassPropertiesModel::diagonal(2_400.0, [4_500.0, 1_800.0, 4_500.0], [0.0; 3]);
    let envelope = DockingPortEnvelope::lids54_hst_tab_1_1();

    let mut chaser = spawn_chaser_at_lvlh(
        &target,
        &target_mount,
        &chaser_mount,
        DVec3::new(-25.0, 6.5, 0.0),
        DVec3::new(0.75, 0.15, 0.0),
        1.0,
        0.0,
    )?;
    let mut ctrl = RpoDockingController::new(
        RpoPhase::FinalApproachS3,
        RpoSafetyConfig::default(),
        RpoActuatorConfig::default(),
        chaser_mount,
        target_mount,
        chaser_mass,
    );

    let first = ctrl.evaluate_rpo_step(&chaser, &target, &chaser_mass, &envelope)?;
    assert_eq!(first.next_phase, RpoPhase::AbortCam);
    assert!(first.telemetry.cam_triggered);
    assert_ne!(first.telemetry.jet_cluster_mask, 0);

    let mut max_range_m = first.telemetry.axial_range_m;
    for _ in 0..950_u32 {
        let out = ctrl.evaluate_rpo_step(&chaser, &target, &chaser_mass, &envelope)?;
        assert_eq!(out.next_phase, RpoPhase::AbortCam);
        max_range_m = max_range_m.max(out.telemetry.axial_range_m);
        step_6dof_two_body(
            &mut chaser,
            &chaser_mass,
            out.wrench.rcs_force_body_n,
            out.wrench.rw_torque_cmd_body_nm,
            0.5,
        );
        step_6dof_two_body(&mut target, &target_mass, DVec3::ZERO, DVec3::ZERO, 0.5);
    }
    assert!(
        max_range_m > ctrl.safety.kos_radius_m,
        "CAM must escape beyond 200 m KOS, reached {max_range_m:.2} m"
    );
    Ok(())
}

#[derive(Clone)]
struct MemResolver {
    name: String,
    bytes: AssetBuffer,
}

impl Resolver for MemResolver {
    fn create_identifier(&self, asset_path: &str, _anchor: Option<&ResolvedPath>) -> String {
        asset_path.trim_start_matches('/').to_owned()
    }
    fn resolve(&self, asset_path: &str) -> Option<ResolvedPath> {
        (asset_path.trim_start_matches('/') == self.name)
            .then(|| ResolvedPath::new(self.name.clone()))
    }
    fn resolve_for_new_asset(&self, asset_path: &str) -> Option<ResolvedPath> {
        self.resolve(asset_path)
    }
    fn open_asset(&self, resolved_path: &ResolvedPath) -> io::Result<Box<dyn Asset>> {
        if resolved_path.to_string_lossy() == self.name {
            Ok(Box::new(io::Cursor::new(self.bytes.clone())))
        } else {
            Err(io::Error::new(io::ErrorKind::NotFound, "missing"))
        }
    }
    fn in_memory_identifier<'a>(&self, asset_path: &'a str) -> Cow<'a, str> {
        Cow::Borrowed(asset_path)
    }
    fn get_modification_timestamp(&self, _: &str, _: &ResolvedPath) -> Option<SystemTime> {
        None
    }
    fn identity(&self) -> String {
        "sim-rpo-test-usd".to_owned()
    }
}

fn parse_and_verify_usda(file_name: &str, usda: &str, required_prims: &[&str]) -> TestResult {
    let stage = Stage::builder()
        .schema_registry(openusd_schemas::schema_registry())
        .resolver(MemResolver {
            name: file_name.to_owned(),
            bytes: AssetBuffer::from(usda.as_bytes().to_vec()),
        })
        .open(file_name)
        .map_err(|e| io::Error::other(e.to_string()))?;
    for prim_path in required_prims {
        let p = sdf::Path::try_from(*prim_path).map_err(|e| io::Error::other(e.to_string()))?;
        assert!(stage.prim(p).is_ok(), "missing expected prim {prim_path}");
    }
    Ok(())
}

#[test]
fn openusd_port_generators_emit_valid_usda_stages_with_required_prims() -> TestResult {
    let lids_active = generate_lids54_active_usda("Lids54Active", 0.14, 28.0);
    parse_and_verify_usda(
        "lids54_active.usda",
        &lids_active,
        &[
            "/Lids54Active",
            "/Lids54Active/DockingReference",
            "/Lids54Active/Materials",
            "/Lids54Active/OuterTunnelCollar",
            "/Lids54Active/GoldKaptonCollarSkirt",
            "/Lids54Active/HardDockHookBoxes",
            "/Lids54Active/HexapodTelescopingStruts",
            "/Lids54Active/HexapodClevises",
            "/Lids54Active/SoftCaptureRing",
            "/Lids54Active/SoftCaptureRing/CaptureRing",
            "/Lids54Active/SoftCaptureRing/GuidePetals",
            "/Lids54Active/SoftCaptureRing/MagneticCaptureLatches",
            "/Lids54Active/CoasOpticalTarget",
            "/Lids54Active/Retroreflector_0",
            "/Lids54Active/PerimeterLed_0",
        ],
    )?;

    let lids_passive = generate_lids54_passive_scm_usda("Lids54PassiveScm");
    parse_and_verify_usda(
        "lids54_passive.usda",
        &lids_passive,
        &[
            "/Lids54PassiveScm",
            "/Lids54PassiveScm/DockingReference",
            "/Lids54PassiveScm/PassiveStructuralRing",
            "/Lids54PassiveScm/StrikerPlates",
            "/Lids54PassiveScm/TrunnionBrackets",
            "/Lids54PassiveScm/RadialGussets",
            "/Lids54PassiveScm/AlignmentCrosshairs",
            "/Lids54PassiveScm/CdtBackplate",
            "/Lids54PassiveScm/CdtReticleCrosshairs",
            "/Lids54PassiveScm/CdtStandoffPost",
            "/Lids54PassiveScm/CdtStandoffCross",
            "/Lids54PassiveScm/CdtRetroreflectorCorner_0",
            "/Lids54PassiveScm/CdtRetroreflectorCorner_1",
            "/Lids54PassiveScm/CdtRetroreflectorCorner_2",
            "/Lids54PassiveScm/CdtRetroreflectorCorner_3",
            "/Lids54PassiveScm/CdtRetroreflectorCenter",
        ],
    )?;

    let apas95 = generate_apas95_usda("RaketaApas95", 0.12);
    parse_and_verify_usda(
        "apas95.usda",
        &apas95,
        &[
            "/RaketaApas95",
            "/RaketaApas95/DockingReference",
            "/RaketaApas95/OuterHousingRing",
            "/RaketaApas95/HookBoxes",
            "/RaketaApas95/DualElastomerSealRing",
            "/RaketaApas95/DamperStruts",
            "/RaketaApas95/AlignmentTarget",
            "/RaketaApas95/CaptureRingAssembly/AndrogynousCaptureRing",
            "/RaketaApas95/CaptureRingAssembly/InterlockingGuidePetals",
        ],
    )
}

#[test]
fn lvlh_transport_roundtrip_and_cw_two_impulse_transfer_are_exact() -> TestResult {
    let (target, _, _) = circular_target_state()?;
    let rho0 = DVec3::new(-180.0, 24.0, -35.0);
    let v0 = DVec3::new(0.25, -0.04, 0.08);
    let (_, n) = icrf_to_lvlh_frame(target.pos_rel_icrf_m, target.vel_rel_icrf_m_s)?;
    let lvlh0 = sim_rpo::LvlhState {
        pos_lvlh_m: rho0,
        vel_lvlh_m_s: v0,
        mean_motion_rad_s: n,
    };
    let (rc, vc) = lvlh_to_icrf_relative(target.pos_rel_icrf_m, target.vel_rel_icrf_m_s, &lvlh0)?;
    let lvlh1 = icrf_to_lvlh_relative(target.pos_rel_icrf_m, target.vel_rel_icrf_m_s, rc, vc)?;
    assert!((lvlh1.pos_lvlh_m - rho0).length() < 1.0e-9);
    assert!((lvlh1.vel_lvlh_m_s - v0).length() < 1.0e-12);

    let rho_target = DVec3::new(-30.0, 0.0, 0.0);
    let tof_s = 1_200.0;
    let (dv1, dv2, tot) = cw_two_impulse_transfer(rho0, v0, rho_target, n, tof_s)?;
    let (rho_f, v_f) = cw_state_transition_pos_vel(rho0, v0 + dv1, n, tof_s)?;
    assert!((rho_f - rho_target).length() < 1.0e-9);
    assert!((v_f + dv2).length() < 1.0e-12);
    assert!(tot > 0.0);
    Ok(())
}
