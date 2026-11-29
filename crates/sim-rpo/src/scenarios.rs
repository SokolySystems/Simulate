//! Deterministic multi-scenario closed-loop RPO verification suite covering
//! cooperative `V-bar`/`R-bar` docking, single-axis and 3-axis tumbling target
//! spin-rate sync + post-capture detumble, excessive tumble `AbortCam`, and sensor blackout hold.

use glam::{DMat3, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use sim_orbital::{
    ContinuousPlantState, MassPropertiesModel, NaifId, VesselId, dock_vessels_conserving_momentum,
    propagate_kepler_universal, quat_normalize_portable, quat_omega_derivative,
    quat_rotate_vec_portable, vessel_momenta_icrf,
};

use crate::{
    controller::{RpoActuatorConfig, RpoDockingController, RpoStepTelemetry},
    error::RpoError,
    lvlh::{LvlhState, icrf_to_lvlh_frame, icrf_to_lvlh_relative, lvlh_to_icrf_relative},
    ports::{DockingPortEnvelope, DockingPortMount},
    state_machine::{RpoControlMode, RpoPhase, RpoSafetyConfig},
    tumbling::{
        PostCaptureDetumbleConfig, PostCaptureDetumbleReport, PostCaptureDetumbleSample,
        propagate_torque_free_attitude_rk4, simulate_post_capture_detumble,
    },
};

const EARTH_MU: f64 = 3.986_004_418e14;
const LEO_R: f64 = 6_378_137.0 + 540_000.0;
const DT_S: f64 = 0.25;

/// Built-in closed-loop RPO verification scenario selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RpoScenarioKind {
    /// Cooperative `-V-bar` autonomous approach and `LIDS 54"` Tab 1-1 capture.
    NominalVbarApproach,
    /// Cooperative `-R-bar` nadir port-centerline approach and capture.
    RbarPassiveSafeApproach,
    /// Uncontrolled `1.5 deg/s` boresight-spinning target capture and RCS detumble.
    SingleAxisSpinCaptureAndDetumble,
    /// Asymmetric 3-axis nutating target capture and RCS detumble (`< 0.02 deg/s`).
    ThreeAxisTumbleCaptureAndDetumble,
    /// Excessively tumbling (`5.5 deg/s`) target triggering sweeping `AbortCam` escape.
    ExcessiveTumbleSweepAbortCam,
    /// Mid-approach `60 s` `SensorBlackoutHold` followed by autonomous capture recovery.
    SensorBlackoutHoldAndRecovery,
}

/// Time-series state and guidance sample recorded during [`run_rpo_scenario`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpoScenarioSample {
    /// Elapsed scenario time (`s`).
    pub t_s: f64,
    /// Active RPO state-machine phase.
    pub phase: RpoPhase,
    /// Port centerline axial range along target outward normal (`m`).
    pub axial_range_m: f64,
    /// Lateral port-plane offset (`m`).
    pub lateral_offset_m: f64,
    /// Co-rotating port closing speed (`m/s`).
    pub closing_speed_m_s: f64,
    /// Pitch/yaw axis pointing error (`deg`).
    pub attitude_error_deg: f64,
    /// Clocking roll error about docking axis (`deg`).
    pub roll_error_deg: f64,
    /// Target angular rate magnitude (`deg/s`).
    pub target_spin_rate_deg_s: f64,
    /// Chaser-to-target angular rate mismatch magnitude (`deg/s`).
    pub rate_sync_error_deg_s: f64,
    /// Chaser CG `ICRF` position (`m`).
    pub chaser_pos_icrf_m: [f64; 3],
    /// Chaser body-to-`ICRF` quaternion `[x, y, z, w]`.
    pub chaser_quat_xyzw: [f64; 4],
    /// Target CG `ICRF` position (`m`).
    pub target_pos_icrf_m: [f64; 3],
    /// Target body-to-`ICRF` quaternion `[x, y, z, w]`.
    pub target_quat_xyzw: [f64; 4],
    /// Target angular rate in target body axes (`rad/s`).
    pub target_omega_body_rad_s: [f64; 3],
    /// Normalized RCS jet cluster intensities `[+X, -X, +Y, -Y, +Z, -Z]`.
    pub jet_cluster_intensities: [f64; 6],
    /// `true` if `AbortCam` was triggered at or before this sample.
    pub cam_triggered: bool,
}

/// Complete closed-loop verification result returned by [`run_rpo_scenario`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpoScenarioResult {
    /// Executed scenario variant.
    pub kind: RpoScenarioKind,
    /// `true` if `HardDockComplete` and `sim_orbital` rigid mate succeeded.
    pub docked: bool,
    /// `true` if `AbortCam` triggered during the run.
    pub cam_triggered: bool,
    /// Total approach duration (`s`).
    pub duration_s: f64,
    /// Minimum observed axial port range (`m`).
    pub min_axial_range_m: f64,
    /// Maximum observed axial port range (`m`).
    pub max_axial_range_m: f64,
    /// Minimum Euclidean port-to-port separation (`m`).
    pub min_separation_m: f64,
    /// Maximum Euclidean port-to-port separation (`m`).
    pub max_separation_m: f64,
    /// Peak positive port closing speed observed before capture (`m/s`).
    pub peak_closing_speed_m_s: f64,
    /// Axial closing speed at soft capture (`m/s`).
    pub capture_closing_speed_m_s: Option<f64>,
    /// Radial port offset at soft capture (`m`).
    pub capture_lateral_offset_m: Option<f64>,
    /// Pitch/yaw axis misalignment at soft capture (`deg`).
    pub capture_attitude_error_deg: Option<f64>,
    /// Clocking twist error at soft capture (`deg`).
    pub capture_roll_error_deg: Option<f64>,
    /// Relative angular rate at soft capture (`deg/s`).
    pub capture_angular_rate_deg_s: Option<f64>,
    /// Relative linear momentum residual across `dock_vessels_conserving_momentum`.
    pub dock_linear_momentum_residual: Option<f64>,
    /// Relative angular momentum residual across `dock_vessels_conserving_momentum`.
    pub dock_angular_momentum_residual: Option<f64>,
    /// `true` if [`RpoPhase::SpinRateSync`] was entered during approach.
    pub saw_spin_rate_sync: bool,
    /// `true` if [`RpoPhase::SensorBlackoutHold`] was entered during approach.
    pub saw_blackout_hold: bool,
    /// `true` if the scenario executed in [`RpoControlMode::RbarAutonomousDock`].
    pub saw_rbar_approach: bool,
    /// Post-capture detumble summary when detumble was executed.
    pub detumble: Option<PostCaptureDetumbleReport>,
    /// Post-capture detumble samples for 3D closed-loop playback.
    pub detumble_samples: Vec<PostCaptureDetumbleSample>,
    /// Chronological approach/escape telemetry samples.
    pub samples: Vec<RpoScenarioSample>,
}

struct SimPair {
    chaser: ContinuousPlantState,
    c_mass: MassPropertiesModel,
    cm: DockingPortMount,
    target: ContinuousPlantState,
    t_mass: MassPropertiesModel,
    tm: DockingPortMount,
}

/// Runs one deterministic closed-loop RPO verification scenario and returns full telemetry.
pub fn run_rpo_scenario(kind: RpoScenarioKind) -> Result<RpoScenarioResult, RpoError> {
    let (w_deg, off, att, mode, steps) = scenario_cfg(kind);
    let cm = DockingPortMount::new(DVec3::new(0.0, 3.0, 0.0), DVec3::Y, DVec3::Z);
    let c_mass = MassPropertiesModel::diagonal(2_400.0, [4_500.0, 1_800.0, 4_500.0], [0.0; 3]);
    let tm = DockingPortMount::hst_aft_scm_port(3.2);
    let i_diag = if matches!(
        kind,
        RpoScenarioKind::ThreeAxisTumbleCaptureAndDetumble
            | RpoScenarioKind::ExcessiveTumbleSweepAbortCam
    ) {
        [77_000.0, 31_000.0, 79_000.0]
    } else {
        [77_000.0, 15_000.0, 77_000.0]
    };
    let t_mass = MassPropertiesModel::diagonal(11_110.0, i_diag, [0.0; 3]);
    let target = circular_target(mode == RpoControlMode::RbarAutonomousDock, w_deg)?;
    let chaser = spawn_chaser(&target, &tm, &cm, DVec3::from_array(off), att)?;
    let mut p = SimPair {
        chaser,
        c_mass,
        cm,
        target,
        t_mass,
        tm,
    };
    let env = DockingPortEnvelope::lids54_hst_tab_1_1();
    let s_cfg = RpoSafetyConfig::default();
    let mut ctrl = RpoDockingController::new(
        RpoPhase::KosEntryClosingS2,
        s_cfg,
        RpoActuatorConfig::default(),
        cm,
        tm,
        c_mass,
    );
    ctrl.mode = mode;
    let t_inertia = t_mass.inertia_tensor(0.0);
    if w_deg.is_some() {
        ctrl.target_inertia_body_kg_m2 = Some(t_inertia);
    }

    let bo = (kind == RpoScenarioKind::SensorBlackoutHoldAndRecovery).then_some((16.0, 60.0));
    let (mut t_s, mut bo_st) = (0.0, (false, None::<f64>));
    let mut res = empty_result(kind, mode, steps);
    for step in 0..steps {
        let last_r = res.samples.last().map(|s| s.axial_range_m);
        update_bo(bo, mode, &mut ctrl, t_s, &mut bo_st, last_r);
        let out = ctrl.evaluate_rpo_step(&p.chaser, &p.target, &p.c_mass, &env)?;
        record_step(&mut res, t_s, &out.telemetry, &p);
        if out.next_phase == RpoPhase::HardDockComplete {
            res.docked = true;
            break;
        }
        if step + 1 == steps {
            break;
        }
        let (rf, rt) = (
            out.wrench.rcs_force_body_n,
            out.wrench.rw_torque_cmd_body_nm,
        );
        step_pair(&mut p, t_inertia, rf, rt)?;
        t_s += DT_S;
    }
    res.duration_s = t_s;
    let det = matches!(
        kind,
        RpoScenarioKind::SingleAxisSpinCaptureAndDetumble
            | RpoScenarioKind::ThreeAxisTumbleCaptureAndDetumble
    );
    if res.docked {
        attach_dock(&mut res, &p, &env, det)?;
    }
    Ok(res)
}

fn scenario_cfg(kind: RpoScenarioKind) -> (Option<[f64; 3]>, [f64; 3], f64, RpoControlMode, u32) {
    use RpoControlMode as M;
    use RpoScenarioKind as K;
    let ex = DVec3::new(0.45, 0.76, -0.45);
    let w_ex = (ex / libm::sqrt(ex.length_squared()) * 5.5).to_array();
    let spin = M::UncontrolledSpinSyncDock;
    match kind {
        K::NominalVbarApproach => (None, [0., 32., 0.8], 2.0, M::Autonomous, 4_800),
        K::RbarPassiveSafeApproach => (None, [0., 30., 0.5], 2.5, M::RbarAutonomousDock, 4_800),
        K::SingleAxisSpinCaptureAndDetumble => {
            (Some([0., 1.5, 0.]), [0., 12., 1.2], 0., spin, 3_600)
        }
        K::ThreeAxisTumbleCaptureAndDetumble => {
            (Some([0.55, 1.1, -0.45]), [0.4, 12., 0.8], 0., spin, 3_600)
        }
        K::ExcessiveTumbleSweepAbortCam => (Some(w_ex), [0., 18., 0.5], 0., spin, 2_800),
        K::SensorBlackoutHoldAndRecovery => (None, [0., 28., 0.6], 1.5, M::Autonomous, 4_800),
    }
}

fn empty_result(kind: RpoScenarioKind, mode: RpoControlMode, max_steps: u32) -> RpoScenarioResult {
    RpoScenarioResult {
        kind,
        docked: false,
        cam_triggered: false,
        duration_s: 0.0,
        min_axial_range_m: f64::INFINITY,
        max_axial_range_m: f64::NEG_INFINITY,
        min_separation_m: f64::INFINITY,
        max_separation_m: f64::NEG_INFINITY,
        peak_closing_speed_m_s: f64::NEG_INFINITY,
        capture_closing_speed_m_s: None,
        capture_lateral_offset_m: None,
        capture_attitude_error_deg: None,
        capture_roll_error_deg: None,
        capture_angular_rate_deg_s: None,
        dock_linear_momentum_residual: None,
        dock_angular_momentum_residual: None,
        saw_spin_rate_sync: false,
        saw_blackout_hold: false,
        saw_rbar_approach: mode == RpoControlMode::RbarAutonomousDock,
        detumble: None,
        detumble_samples: Vec::new(),
        samples: Vec::with_capacity((max_steps as usize).min(4096)),
    }
}

fn record_step(res: &mut RpoScenarioResult, t_s: f64, tel: &RpoStepTelemetry, p: &SimPair) {
    let qc = quat_normalize_portable(p.chaser.q_body_to_icrf);
    let qt = quat_normalize_portable(p.target.q_body_to_icrf);
    let pc = p.chaser.pos_rel_icrf_m + quat_rotate_vec_portable(qc, p.cm.pos_body_m);
    let pt = p.target.pos_rel_icrf_m + quat_rotate_vec_portable(qt, p.tm.pos_body_m);
    let sep = libm::sqrt((pc - pt).length_squared());
    res.min_axial_range_m = res.min_axial_range_m.min(tel.axial_range_m);
    res.max_axial_range_m = res.max_axial_range_m.max(tel.axial_range_m);
    res.min_separation_m = res.min_separation_m.min(sep);
    res.max_separation_m = res.max_separation_m.max(sep);
    res.peak_closing_speed_m_s = res.peak_closing_speed_m_s.max(tel.closing_speed_m_s);
    res.saw_spin_rate_sync |= tel.phase == RpoPhase::SpinRateSync;
    res.saw_blackout_hold |= tel.phase == RpoPhase::SensorBlackoutHold;
    res.cam_triggered |= tel.cam_triggered;
    res.samples.push(RpoScenarioSample {
        t_s,
        phase: tel.phase,
        axial_range_m: tel.axial_range_m,
        lateral_offset_m: tel.lateral_offset_m,
        closing_speed_m_s: tel.closing_speed_m_s,
        attitude_error_deg: tel.attitude_error_deg,
        roll_error_deg: tel.roll_error_deg,
        target_spin_rate_deg_s: tel.target_spin_rate_deg_s,
        rate_sync_error_deg_s: tel.rate_sync_error_deg_s,
        chaser_pos_icrf_m: p.chaser.pos_rel_icrf_m.to_array(),
        chaser_quat_xyzw: p.chaser.q_body_to_icrf.to_array(),
        target_pos_icrf_m: p.target.pos_rel_icrf_m.to_array(),
        target_quat_xyzw: p.target.q_body_to_icrf.to_array(),
        target_omega_body_rad_s: p.target.omega_body_rad_s.to_array(),
        jet_cluster_intensities: tel.jet_cluster_intensities,
        cam_triggered: tel.cam_triggered,
    });
}

fn attach_dock(
    res: &mut RpoScenarioResult,
    p: &SimPair,
    env: &DockingPortEnvelope,
    detumble: bool,
) -> Result<(), RpoError> {
    let c_chk = env.check_contact_envelope(&p.chaser, &p.cm, &p.target, &p.tm)?;
    res.capture_closing_speed_m_s = Some(c_chk.axial_rate_m_s);
    res.capture_lateral_offset_m = Some(c_chk.radial_offset_m);
    res.capture_attitude_error_deg = Some(c_chk.xy_rss_misalignment_deg);
    res.capture_roll_error_deg = Some(c_chk.z_twist_deg);
    res.capture_angular_rate_deg_s = Some(c_chk.angular_rate_deg_s);
    let tgt_p = env.to_apas95_port_spec(p.tm.pos_body_m, p.tm.outward_axis_body);
    let chs_p = env.to_apas95_port_spec(p.cm.pos_body_m, p.cm.outward_axis_body);
    let (t, m_t, c, m_c) = (&p.target, &p.t_mass, &p.chaser, &p.c_mass);
    let ((p_bt, h_bt), (p_bc, h_bc)) = (vessel_momenta_icrf(t, m_t), vessel_momenta_icrf(c, m_c));
    let (v1, v2) = (VesselId(1), VesselId(2));
    let (merged, m_mass, _) =
        dock_vessels_conserving_momentum(v1, t, m_t, &tgt_p, v2, c, m_c, &chs_p)?;
    let (p_a, h_a) = vessel_momenta_icrf(&merged, &m_mass);
    let (p_ref, h_ref) = (p_bt + p_bc, h_bt + h_bc);
    res.dock_linear_momentum_residual = Some(
        libm::sqrt((p_a - p_ref).length_squared()) / libm::sqrt(p_ref.length_squared()).max(1.0),
    );
    res.dock_angular_momentum_residual = Some(
        libm::sqrt((h_a - h_ref).length_squared()) / libm::sqrt(h_ref.length_squared()).max(1.0),
    );
    if detumble {
        let d_cfg = PostCaptureDetumbleConfig::default();
        let det = simulate_post_capture_detumble(&merged, &m_mass, &d_cfg)?;
        res.detumble_samples = det.samples.clone();
        res.detumble = Some(det);
    }
    Ok(())
}

fn circular_target(
    nadir: bool,
    omega_deg_s: Option<[f64; 3]>,
) -> Result<ContinuousPlantState, RpoError> {
    let pos = DVec3::new(LEO_R, 0.0, 0.0);
    let vel = DVec3::new(0.0, libm::sqrt(EARTH_MU / LEO_R), 0.0);
    let (r_i2l, omega_orb) = icrf_to_lvlh_frame(pos, vel)?;
    let l2i = r_i2l.transpose();
    let r_mat = if nadir {
        DMat3::from_cols(-l2i.x_axis, l2i.z_axis, l2i.y_axis)
    } else {
        DMat3::from_cols(l2i.z_axis, l2i.x_axis, l2i.y_axis)
    };
    let w = omega_deg_s.map_or(DVec3::new(0.0, 0.0, omega_orb), |[x, y, z]| {
        DVec3::new(x.to_radians(), y.to_radians(), z.to_radians())
    });
    Ok(ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: pos,
        vel_rel_icrf_m_s: vel,
        q_body_to_icrf: quat_normalize_portable(DQuat::from_mat3(&r_mat)),
        omega_body_rad_s: w,
        propellant_mass_kg: 0.0,
        h_rw_body_nms: DVec3::ZERO,
    })
}

fn spawn_chaser(
    tgt: &ContinuousPlantState,
    tm: &DockingPortMount,
    cm: &DockingPortMount,
    off: DVec3,
    att_deg: f64,
) -> Result<ContinuousPlantState, RpoError> {
    let qt = quat_normalize_portable(tgt.q_body_to_icrf);
    let nt = quat_rotate_vec_portable(qt, tm.outward_axis_body);
    let ct = quat_rotate_vec_portable(qt, tm.clocking_axis_body);
    let p_port = tgt.pos_rel_icrf_m
        + quat_rotate_vec_portable(qt, tm.pos_body_m)
        + off.y * nt
        + off.z * ct
        + off.x * nt.cross(ct);
    let (rt, vt) = (tgt.pos_rel_icrf_m, tgt.vel_rel_icrf_m_s);
    let (_, n_orb) = icrf_to_lvlh_frame(rt, vt)?;
    let lvlh = icrf_to_lvlh_relative(rt, vt, p_port, vt)?;
    let st_l = LvlhState {
        pos_lvlh_m: lvlh.pos_lvlh_m,
        vel_lvlh_m_s: DVec3::ZERO,
        mean_motion_rad_s: n_orb,
    };
    let (_, v_port) = lvlh_to_icrf_relative(rt, vt, &st_l)?;
    let qc = quat_normalize_portable(
        qt * DQuat::from_euler(glam::EulerRot::YZX, 0.0, att_deg.to_radians(), 0.0),
    );
    Ok(ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: p_port - quat_rotate_vec_portable(qc, cm.pos_body_m),
        vel_rel_icrf_m_s: v_port,
        q_body_to_icrf: qc,
        omega_body_rad_s: DVec3::ZERO,
        propellant_mass_kg: 150.0,
        h_rw_body_nms: DVec3::ZERO,
    })
}

fn update_bo(
    win: Option<(f64, f64)>,
    nom: RpoControlMode,
    ctrl: &mut RpoDockingController,
    t_s: f64,
    st: &mut (bool, Option<f64>),
    last_r: Option<f64>,
) {
    let Some((trig, dur)) = win else {
        return;
    };
    if st.0 {
        return;
    }
    if let Some(te) = st.1 {
        if t_s >= te {
            ctrl.mode = nom;
            st.0 = true;
        }
    } else if let Some(r) = last_r
        && r <= trig
    {
        ctrl.mode = RpoControlMode::SensorBlackoutHold;
        st.1 = Some(t_s + dur);
    }
}

fn step_pair(p: &mut SimPair, t_inertia: DMat3, f: DVec3, tau: DVec3) -> Result<(), RpoError> {
    let h = DT_S / 4.0;
    let m = p.c_mass.total_mass_kg(p.chaser.propellant_mass_kg);
    let i_mat = p.c_mass.inertia_tensor(p.chaser.propellant_mass_kg);
    let inv_i = i_mat.inverse();
    for _ in 0..4_u32 {
        let (rc, vc) = (p.chaser.pos_rel_icrf_m, p.chaser.vel_rel_icrf_m_s);
        let (rk, vk) = propagate_kepler_universal(rc, vc, h, EARTH_MU);
        let q = quat_normalize_portable(p.chaser.q_body_to_icrf);
        let a = quat_rotate_vec_portable(q, f) / m;
        (p.chaser.pos_rel_icrf_m, p.chaser.vel_rel_icrf_m_s) = (rk + 0.5 * a * h * h, vk + a * h);
        let w = p.chaser.omega_body_rad_s;
        p.chaser.q_body_to_icrf = quat_normalize_portable(q + quat_omega_derivative(q, w) * h);
        p.chaser.omega_body_rad_s =
            w + (inv_i * (tau - w.cross(i_mat * w + p.chaser.h_rw_body_nms))) * h;
        p.chaser.h_rw_body_nms -= tau * h;
    }
    let (rt, vt) = (p.target.pos_rel_icrf_m, p.target.vel_rel_icrf_m_s);
    let (qt, wt) = (p.target.q_body_to_icrf, p.target.omega_body_rad_s);
    let (rn, vn) = propagate_kepler_universal(rt, vt, DT_S, EARTH_MU);
    let (qn, wn, _) = propagate_torque_free_attitude_rk4(qt, wt, Some(t_inertia), DT_S, 4)?;
    (p.target.pos_rel_icrf_m, p.target.vel_rel_icrf_m_s) = (rn, vn);
    (p.target.q_body_to_icrf, p.target.omega_body_rad_s) = (qn, wn);
    Ok(())
}
