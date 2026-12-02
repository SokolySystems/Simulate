//! Verification tests for the strict `< 0.20 m/s` RPO approach speed cap,
//! `KOS` overspeed `AbortCam`, and NASA IDSS Sec. 3.5 `CDT` 3D standoff target orientation.

use std::{borrow::Cow, error::Error, io, time::SystemTime};

use glam::{DMat3, DQuat, DVec3};
use openusd::{
    ar::{Asset, AssetBuffer, ResolvedPath, Resolver},
    sdf,
    usd::Stage,
};
use openusd_schemas::geom::{self, PointBasedSchema};
use sim_orbital::{
    ContinuousPlantState, MassPropertiesModel, NaifId, quat_normalize_portable,
    quat_rotate_vec_portable,
};
use sim_rpo::{
    DockingPortEnvelope, DockingPortMount, RpoActuatorConfig, RpoDockingController, RpoPhase,
    RpoSafetyConfig, generate_cdt_standoff_target_usda, generate_lids54_passive_scm_usda,
    icrf_to_lvlh_frame, icrf_to_lvlh_relative, lvlh_to_icrf_relative,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const EARTH_MU_M3_S2: f64 = 3.986_004_418e14;
const LEO_RADIUS_M: f64 = 6_378_137.0 + 540_000.0;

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
        "sim-rpo-cdt-test-usd".to_owned()
    }
}

fn circular_target() -> TestResult<(ContinuousPlantState, DockingPortMount)> {
    let v_circ = libm::sqrt(EARTH_MU_M3_S2 / LEO_RADIUS_M);
    let pos = DVec3::new(LEO_RADIUS_M, 0.0, 0.0);
    let vel = DVec3::new(0.0, v_circ, 0.0);
    let (r_icrf_to_lvlh, omega_orb) = icrf_to_lvlh_frame(pos, vel)?;
    let r_lvlh_to_icrf = r_icrf_to_lvlh.transpose();
    let q_t = quat_normalize_portable(DQuat::from_mat3(&DMat3::from_cols(
        r_lvlh_to_icrf.z_axis,
        r_lvlh_to_icrf.x_axis,
        r_lvlh_to_icrf.y_axis,
    )));
    let state = ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: pos,
        vel_rel_icrf_m_s: vel,
        q_body_to_icrf: q_t,
        omega_body_rad_s: DVec3::new(0.0, 0.0, omega_orb),
        propellant_mass_kg: 0.0,
        h_rw_body_nms: DVec3::ZERO,
    };
    Ok((
        state,
        DockingPortMount::new(DVec3::new(0.0, -3.2, 0.0), DVec3::NEG_Y, DVec3::Z),
    ))
}

#[test]
fn closing_speed_0_22_inside_kos_triggers_abort_cam_and_config_validates_cap() -> TestResult {
    let bad_rate = RpoSafetyConfig {
        closing_rate_far_m_s: 0.20,
        ..RpoSafetyConfig::default()
    };
    assert!(bad_rate.validate().is_err());

    let bad_cam = RpoSafetyConfig {
        cam_max_closing_speed_far_m_s: 0.21,
        ..RpoSafetyConfig::default()
    };
    assert!(bad_cam.validate().is_err());

    let cfg = RpoSafetyConfig::default();
    assert!(cfg.closing_rate_far_m_s < 0.20);
    assert!(cfg.scheduled_closing_speed_m_s(250.0) < 0.20);
    assert!(cfg.scheduled_closing_speed_m_s(80.0) < 0.20);
    assert!(cfg.scheduled_closing_speed_m_s(25.0) < 0.20);

    let (target, target_mount) = circular_target()?;
    let chaser_mount = DockingPortMount::new(DVec3::new(0.0, 3.0, 0.0), DVec3::Y, DVec3::Z);
    let chaser_mass = MassPropertiesModel::diagonal(2_400.0, [4_500.0, 1_800.0, 4_500.0], [0.0; 3]);
    let envelope = DockingPortEnvelope::lids54_hst_tab_1_1();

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
    let (port_pos_icrf, port_vel_icrf) = lvlh_to_icrf_relative(
        target.pos_rel_icrf_m,
        target.vel_rel_icrf_m_s,
        &sim_rpo::LvlhState {
            pos_lvlh_m: tgt_lvlh.pos_lvlh_m + DVec3::new(-150.0, 0.0, 0.0),
            vel_lvlh_m_s: DVec3::new(0.22, 0.0, 0.0),
            mean_motion_rad_s: omega_orb,
        },
    )?;
    let chaser = ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: port_pos_icrf - quat_rotate_vec_portable(qt, chaser_mount.pos_body_m),
        vel_rel_icrf_m_s: port_vel_icrf,
        q_body_to_icrf: qt,
        omega_body_rad_s: DVec3::new(0.0, 0.0, omega_orb),
        propellant_mass_kg: 120.0,
        h_rw_body_nms: DVec3::ZERO,
    };

    let mut ctrl = RpoDockingController::new(
        RpoPhase::KosEntryClosingS2,
        cfg,
        RpoActuatorConfig::default(),
        chaser_mount,
        target_mount,
        chaser_mass,
    );
    let out = ctrl.evaluate_rpo_step(&chaser, &target, &chaser_mass, &envelope)?;
    assert_eq!(out.next_phase, RpoPhase::AbortCam);
    assert!(out.telemetry.cam_triggered);
    assert!((out.telemetry.closing_speed_m_s - 0.22).abs() < 1.0e-3);
    Ok(())
}

fn open_stage(file_name: &str, usda: &str) -> TestResult<Stage> {
    Stage::builder()
        .schema_registry(openusd_schemas::schema_registry())
        .resolver(MemResolver {
            name: file_name.to_owned(),
            bytes: AssetBuffer::from(usda.as_bytes().to_vec()),
        })
        .open(file_name)
        .map_err(|e| io::Error::other(e.to_string()).into())
}

fn mesh_y_bounds(stage: &Stage, prim_path: &str) -> TestResult<(f64, f64)> {
    let p = sdf::Path::try_from(prim_path).map_err(|e| io::Error::other(e.to_string()))?;
    let mesh = geom::Mesh::get(stage, p)
        .map_err(|e| io::Error::other(e.to_string()))?
        .ok_or_else(|| io::Error::other("missing mesh prim"))?;
    let pts = mesh
        .points()
        .map_err(|e| io::Error::other(e.to_string()))?
        .unwrap_or_default();
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    for pt in pts {
        let y = f64::from(pt.y);
        y_min = y_min.min(y);
        y_max = y_max.max(y);
    }
    Ok((y_min, y_max))
}

#[test]
fn cdt_target_faces_minus_y_standalone_and_plus_y_in_passive_scm() -> TestResult {
    let cdt = generate_cdt_standoff_target_usda("CdtStandoffTarget");
    let cdt_stage = open_stage("cdt.usda", &cdt)?;
    for prim_path in [
        "/CdtStandoffTarget",
        "/CdtStandoffTarget/DockingReference",
        "/CdtStandoffTarget/CdtBackplate",
        "/CdtStandoffTarget/CdtPerimeterFrame",
        "/CdtStandoffTarget/CdtFrameBezel",
        "/CdtStandoffTarget/CdtReticleCrosshairs",
        "/CdtStandoffTarget/CdtStandoffPost",
        "/CdtStandoffTarget/CdtStandoffCross",
        "/CdtStandoffTarget/CdtStandoffCrossStripes",
        "/CdtStandoffTarget/CdtRetroreflectorBezels",
        "/CdtStandoffTarget/CdtRetroreflectorCorner_0",
        "/CdtStandoffTarget/CdtRetroreflectorCorner_1",
        "/CdtStandoffTarget/CdtRetroreflectorCorner_2",
        "/CdtStandoffTarget/CdtRetroreflectorCorner_3",
        "/CdtStandoffTarget/CdtRetroreflectorCenter",
    ] {
        let p = sdf::Path::try_from(prim_path).map_err(|e| io::Error::other(e.to_string()))?;
        assert!(cdt_stage.prim(p).is_ok(), "missing prim {prim_path}");
    }
    let (cross_min, cross_max) = mesh_y_bounds(&cdt_stage, "/CdtStandoffTarget/CdtStandoffCross")?;
    assert!(cross_max < -0.17 && cross_min > -0.19);
    let (tip_min, _) = mesh_y_bounds(&cdt_stage, "/CdtStandoffTarget/CdtRetroreflectorCenter")?;
    assert!(tip_min < -0.19);

    let scm = generate_lids54_passive_scm_usda("Lids54PassiveScm");
    let scm_stage = open_stage("scm.usda", &scm)?;
    let (scm_cross_min, scm_cross_max) =
        mesh_y_bounds(&scm_stage, "/Lids54PassiveScm/CdtStandoffCross")?;
    assert!(scm_cross_min > 0.17 && scm_cross_max < 0.19);
    let (_, scm_tip_max) = mesh_y_bounds(&scm_stage, "/Lids54PassiveScm/CdtRetroreflectorCenter")?;
    assert!(scm_tip_max > 0.19);
    Ok(())
}

fn mesh_points(stage: &Stage, prim_path: &str) -> TestResult<Vec<glam::Vec3>> {
    let p = sdf::Path::try_from(prim_path).map_err(|e| io::Error::other(e.to_string()))?;
    let mesh = geom::Mesh::get(stage, p)
        .map_err(|e| io::Error::other(e.to_string()))?
        .ok_or_else(|| io::Error::other("missing mesh prim"))?;
    let pts = mesh
        .points()
        .map_err(|e| io::Error::other(e.to_string()))?
        .unwrap_or_default();
    Ok(pts
        .into_iter()
        .map(|v| glam::Vec3::new(v.x, v.y, v.z))
        .collect())
}

#[test]
fn lids54_and_apas95_mechanical_specs_and_hook_articulation() -> TestResult {
    use sim_rpo::{generate_apas95_articulated_usda, generate_lids54_active_articulated_usda};

    // 1. LIDS-54 Active latch alignment (`30, 150, 270 deg` matching SCM striker pads) & hook lock.
    let lids_ready = generate_lids54_active_articulated_usda("LidsReady", 0.20, 0.0);
    let lids_locked = generate_lids54_active_articulated_usda("LidsLocked", 0.0, 1.0);
    assert_ne!(lids_ready, lids_locked);
    let st_ready = open_stage("lids_ready.usda", &lids_ready)?;
    let st_locked = open_stage("lids_locked.usda", &lids_locked)?;

    let latches = mesh_points(
        &st_ready,
        "/LidsReady/SoftCaptureRing/MagneticCaptureLatches",
    )?;
    let mut found_30 = false;
    for pt in latches {
        let ang = f64::from(pt.z)
            .atan2(f64::from(pt.x))
            .to_degrees()
            .rem_euclid(360.0);
        if (ang - 30.0).abs() < 6.0 {
            found_30 = true;
        }
    }
    assert!(
        found_30,
        "LIDS active magnetic latch must sit at 30 deg matching SCM striker"
    );

    let (_, claw_ready_ymax) = mesh_y_bounds(&st_ready, "/LidsReady/HardDockHookClaws")?;
    let (_, claw_locked_ymax) = mesh_y_bounds(&st_locked, "/LidsLocked/HardDockHookClaws")?;
    assert!(
        claw_locked_ymax > claw_ready_ymax + 0.025,
        "LIDS hard-dock hook claws must engage forward: ready={claw_ready_ymax} locked={claw_locked_ymax}"
    );

    // 2. APAS-95 inward-canted petals (<= R_APAS_M = 0.775, >= 0.40 m ID) and 12 hooks.
    let apas_ready = generate_apas95_articulated_usda("ApasReady", 0.16, 0.0);
    let apas_locked = generate_apas95_articulated_usda("ApasLocked", 0.0, 1.0);
    let st_apas = open_stage("apas_ready.usda", &apas_ready)?;
    let st_apas_lock = open_stage("apas_locked.usda", &apas_locked)?;
    let apas_petals = mesh_points(
        &st_apas,
        "/ApasReady/CaptureRingAssembly/InterlockingGuidePetals",
    )?;
    for pt in apas_petals {
        let r = f64::from(pt.x).hypot(f64::from(pt.z));
        assert!(
            r <= 0.775,
            "APAS-95 petals must cant inward inside 1.55m OD, got r={r:.3}"
        );
        assert!(
            r >= 0.400,
            "APAS-95 inward petals must clear 800mm passage, got r={r:.3}"
        );
    }
    let hook_boxes = mesh_points(&st_apas, "/ApasReady/HookBoxes")?;
    let mut sector_hits = [false; 12];
    for pt in hook_boxes {
        let ang = f64::from(pt.z)
            .atan2(f64::from(pt.x))
            .to_degrees()
            .rem_euclid(360.0);
        let idx = ((ang + 15.0).rem_euclid(360.0) / 30.0).floor() as usize;
        if let Some(slot) = sector_hits.get_mut(idx) {
            *slot = true;
        }
    }
    assert!(
        sector_hits.iter().all(|&hit| hit),
        "APAS-95 must have 12 structural hook boxes at every 30 deg station: {sector_hits:?}"
    );
    let (_, apas_ready_ymax) = mesh_y_bounds(&st_apas, "/ApasReady/HardDockHookClaws")?;
    let (_, apas_locked_ymax) = mesh_y_bounds(&st_apas_lock, "/ApasLocked/HardDockHookClaws")?;
    assert!(apas_locked_ymax > apas_ready_ymax + 0.020);
    Ok(())
}
