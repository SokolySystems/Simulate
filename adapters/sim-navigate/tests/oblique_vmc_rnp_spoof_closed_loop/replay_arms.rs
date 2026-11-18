//! Multi-sensor C-172 closed-loop replay arms across Baseline Local-Only,
//! Calibrated Multi-Nav RNP Breakout, Barometer-Absent Fisher-Consider, and DME/DME IMC.

#![cfg(test)]

use std::sync::Arc;

use navigate_contract::{Ellipsoid, SymmetricCov3};
use navigate_data::{DayNumber, GeoidModel};
use navigate_fusion::{CameraCalibrationConfig, ImuPhysicalCalibration};
use navigate_geodesy::GeoidUndulation;
use navigate_onboard::{
    AcceptanceRecord, Alignment, AssumedAccuracy, GnssIntegrityConfig, GnssIntegrityState,
    HostGeoid, Navigator, Outcome, ReferenceNavigator, SensorData, SensorInput, TerrainMapRequest,
    VisualNavigationRole,
};
use sim_core::SimInstant;
use sim_navigate::trial::{
    Autopilot, PilotInput, RecordedTrial, TrialRequest, parse_utc, step_span, trial_director,
};
use sim_navigate::{MASTER_CLOCK_DOMAIN, MasterClockBridge, solution_position_ecef};

use super::corridor::{
    ALTITUDE_M, CAM_ID, CorridorWorld, GNSS_ID, START_LAT_DEG, START_LON_DEG, onboard_suite,
};
use super::sensor_feeds::{
    ingest_baro_step, ingest_dme_pair, ingest_imu_step, ingest_vo_coast_step, overcast_frame,
    spoof_gnss_data, thermal_cal,
};

#[derive(Clone, Copy)]
pub struct ArmConfig {
    pub name: &'static str,
    pub calibrated: bool,
    pub opportunistic_rnp: bool,
    pub use_acquirer: bool,
    pub enable_gnss_monitor: bool,
    pub with_baro: bool,
    pub with_cam: bool,
    pub with_dme: bool,
    pub with_vo_coast: bool,
    pub continuous_imc: bool,
    pub vmc_return_s: f64,
    pub inject_thermal: bool,
    pub unaided_v_sigma_m: Option<f64>,
}

pub struct ArmReport {
    pub name: &'static str,
    pub imc_false_fixes: usize,
    pub post_vmc_accepted: usize,
    pub breakout_keyframes: Option<usize>,
    pub excluded_at_s: Option<f64>,
    pub final_gnss_state: Option<GnssIntegrityState>,
    pub post_rms_nse_m: f64,
    pub post_max_nse_m: f64,
    pub post_rnp03_pct: f64,
    pub post_rnp10_pct: f64,
    pub max_hpl_post_m: f64,
    pub hpl_violations: usize,
    pub df_over_f_est: f64,
    pub vertical_err_end_m: f64,
    pub autopilot_max_xt_post_m: f64,
    pub cam_sample_outcomes: String,
}

struct WorldGeoid;

impl GeoidUndulation for WorldGeoid {
    fn ellipsoid(&self) -> Ellipsoid {
        Ellipsoid::WGS84
    }

    fn undulation_m(&self, latitude_rad: f64, longitude_rad: f64) -> Option<f64> {
        let n = sim_geo::egm96_undulation_m(latitude_rad, longitude_rad);
        (latitude_rad.is_finite() && longitude_rad.is_finite()).then_some(n)
    }
}

fn init_navigator(
    world: &CorridorWorld,
    req: &TrialRequest,
    cfg: &ArmConfig,
) -> ReferenceNavigator {
    let suite = onboard_suite(
        req,
        cfg.with_baro,
        cfg.with_cam,
        cfg.with_dme,
        cfg.with_vo_coast,
        cfg.unaided_v_sigma_m,
    );
    let mut nav = if cfg.calibrated {
        let imu_cal = if cfg.inject_thermal {
            thermal_cal()
        } else {
            ImuPhysicalCalibration::identity()
        };
        let cal_cfg = CameraCalibrationConfig {
            fisher_gate_threshold: 1.2,
            ..CameraCalibrationConfig::default()
        };
        ReferenceNavigator::new_calibrated(suite, MASTER_CLOCK_DOMAIN, None, Some(imu_cal), cal_cfg)
            .unwrap()
    } else {
        ReferenceNavigator::new(suite, MASTER_CLOCK_DOMAIN, None).unwrap()
    };
    if cfg.opportunistic_rnp {
        nav.set_visual_role(VisualNavigationRole::OpportunisticVmcRnp);
    }
    if cfg.with_cam {
        load_map(&mut nav, world, req, cfg);
    }
    if cfg.enable_gnss_monitor {
        nav.set_gnss_integrity(Some(GnssIntegrityConfig {
            confirming_fixes: 3,
            readmission_s: 120.0,
            ..GnssIntegrityConfig::default()
        }))
        .unwrap();
    }
    nav
}

fn load_map(
    nav: &mut ReferenceNavigator,
    world: &CorridorWorld,
    req: &TrialRequest,
    cfg: &ArmConfig,
) {
    let id = world.package.package.parse().unwrap();
    let start = parse_utc(&req.epoch_utc).unwrap();
    let mut mreq = TerrainMapRequest::new(
        id,
        DayNumber((start.unix_seconds() / 86_400.0).floor() as i32),
    );
    mreq.assumed_accuracy = Some(AssumedAccuracy {
        horizontal_sigma_m: 3.0,
        vertical_sigma_m: 8.0,
    });
    mreq.config.max_search_radius_m = 250.0;
    mreq.config.far_m = 3_600.0;
    mreq.config.steps = 24;
    mreq.config.stride = 4;
    mreq.config.luma_edge = u8::MAX;
    let geoid: HostGeoid = (GeoidModel::Egm96, Arc::new(WorldGeoid));
    nav.load_terrain_map(Arc::clone(&world.store), &mreq, Some(geoid))
        .unwrap();
    if cfg.use_acquirer {
        let mut centers = Vec::new();
        for i in 0..=60_usize {
            let frac = i as f64 / 60.0;
            centers.push([START_LAT_DEG, START_LON_DEG + frac * 0.145, ALTITUDE_M]);
        }
        nav.install_corridor_acquirer(&centers, &[90.0], 300.0)
            .unwrap();
    }
}

fn align_navigator(nav: &mut ReferenceNavigator, rec: &RecordedTrial, cfg: &ArmConfig) {
    let clock = MasterClockBridge::default();
    let fix = &rec.log.alignment;
    let mut cov = fix.position_cov;
    if let Some(vsig) = cfg.unaided_v_sigma_m {
        let [n, ne, nd, e, ed, _] = cov.upper_triangle();
        cov = SymmetricCov3::from_upper_triangle([n, ne, nd, e, ed, vsig * vsig]);
    }
    nav.align(&Alignment {
        position: fix.position,
        velocity: fix.velocity,
        attitude: fix.attitude,
        position_cov: cov,
        velocity_cov: fix.velocity_cov,
        attitude_cov: fix.attitude_cov,
        at: clock.to_monotonic(SimInstant::START).unwrap(),
        imu_bias_prior: fix.imu_bias_prior,
    })
    .unwrap();
}

#[derive(Default)]
struct Counters {
    imc_false: usize,
    post_acc: usize,
    post_kfs: usize,
    breakout_kf: Option<usize>,
    excluded_at_s: Option<f64>,
    nse2_sum: f64,
    nse_cnt: usize,
    max_nse: f64,
    rnp03_ok: usize,
    rnp10_ok: usize,
    max_hpl: f64,
    hpl_viol: usize,
    max_xt: f64,
    cam_notes: Vec<String>,
}

fn score_solution(
    sol: &navigate_contract::NavigationSolution,
    truth_state: &sim_core::VehicleState,
    t_s: f64,
    eval_start_s: f64,
    c: &mut Counters,
) {
    if t_s < eval_start_s {
        return;
    }
    let e = solution_position_ecef(sol) - truth_state.position_ecef;
    let g = sim_geo::ecef_to_geodetic(truth_state.position_ecef);
    let up = sim_geo::LocalFrame::at(&g).up();
    let herr = (e - up * e.dot(up)).length();
    c.nse2_sum += herr * herr;
    c.nse_cnt += 1;
    c.max_nse = c.max_nse.max(herr);
    if herr <= 555.6 {
        c.rnp03_ok += 1;
    }
    if herr <= 1_852.0 {
        c.rnp10_ok += 1;
    }
    if let Some(pl) = sol.integrity.protection_levels {
        c.max_hpl = c.max_hpl.max(pl.horizontal_m);
        if herr > pl.horizontal_m {
            c.hpl_viol += 1;
        }
    }
}

struct CameraStepCtx<'a> {
    ti: &'a mut usize,
    step: usize,
    t_s: f64,
    c: &'a mut Counters,
}

fn step_camera_frame(
    nav: &mut ReferenceNavigator,
    clock: &MasterClockBridge,
    rec: &RecordedTrial,
    cfg: &ArmConfig,
    sink: &mut Vec<AcceptanceRecord>,
    ctx: CameraStepCtx<'_>,
) {
    let Some(tf) = rec
        .log
        .terrain
        .get(*ctx.ti)
        .filter(|f| f.end_step == ctx.step)
    else {
        return;
    };
    *ctx.ti += 1;
    let in_imc = cfg.continuous_imc || (15.0..cfg.vmc_return_s).contains(&ctx.t_s);
    let px = if in_imc {
        overcast_frame(tf)
    } else {
        tf.pixels.clone()
    };
    let inst = *rec.log.instants.get(ctx.step).unwrap();
    let now = clock.to_monotonic(inst).unwrap();
    let acq_t = clock
        .to_monotonic(*rec.log.instants.get(tf.mid_step).unwrap())
        .unwrap();
    let before = sink.len();
    nav.ingest(
        &SensorInput {
            sensor: CAM_ID,
            acquired_at: acq_t,
            delivered_at: now,
            data: SensorData::TerrainFrame {
                width: tf.size.0,
                height: tf.size.1,
                luma: px,
            },
        },
        sink,
    )
    .unwrap();
    let acc = sink[before..]
        .iter()
        .any(|r| r.outcome == Outcome::Accepted);
    if in_imc && acc {
        ctx.c.imc_false += 1;
    } else if !in_imc && ctx.t_s >= cfg.vmc_return_s {
        ctx.c.post_kfs += 1;
        if ctx.c.cam_notes.len() < 4 {
            let tag = sink[before..]
                .last()
                .map_or_else(|| "none".into(), |r| format!("{:?}", r.outcome));
            ctx.c.cam_notes.push(format!("k{}={}", ctx.c.post_kfs, tag));
        }
        if acc {
            ctx.c.post_acc += 1;
            if ctx.c.breakout_kf.is_none() {
                ctx.c.breakout_kf = Some(ctx.c.post_kfs);
            }
        }
    }
}

fn finish_report(
    nav: &mut ReferenceNavigator,
    clock: &MasterClockBridge,
    rec: &RecordedTrial,
    c: &Counters,
    cfg: &ArmConfig,
) -> ArmReport {
    let last = rec.log.instants.len() - 1;
    let end_t = clock
        .to_monotonic(*rec.log.instants.get(last).unwrap())
        .unwrap();
    let sol_end = nav.solution(end_t).unwrap();
    let truth_end = sim_geo::ecef_to_geodetic(rec.flight.truth[last].get().1.position_ecef);
    ArmReport {
        name: cfg.name,
        imc_false_fixes: c.imc_false,
        post_vmc_accepted: c.post_acc,
        breakout_keyframes: c.breakout_kf,
        excluded_at_s: c.excluded_at_s,
        final_gnss_state: nav.gnss_integrity().map(|s| s.state),
        post_rms_nse_m: (c.nse2_sum / c.nse_cnt.max(1) as f64).sqrt(),
        post_max_nse_m: c.max_nse,
        post_rnp03_pct: 100.0 * c.rnp03_ok as f64 / c.nse_cnt.max(1) as f64,
        post_rnp10_pct: 100.0 * c.rnp10_ok as f64 / c.nse_cnt.max(1) as f64,
        max_hpl_post_m: c.max_hpl,
        hpl_violations: c.hpl_viol,
        df_over_f_est: nav.filter().nominal_calibration().map_or(0.0, |v| v.0),
        vertical_err_end_m: (sol_end.position.altitude_m - truth_end.height_m).abs(),
        autopilot_max_xt_post_m: c.max_xt,
        cam_sample_outcomes: c.cam_notes.join(","),
    }
}

fn step_baro_and_gnss(
    nav: &mut ReferenceNavigator,
    now: navigate_contract::MonotonicNanos,
    rec: &RecordedTrial,
    step: usize,
    cfg: &ArmConfig,
    (bi, gi, sink, c): (
        &mut usize,
        &mut usize,
        &mut Vec<AcceptanceRecord>,
        &mut Counters,
    ),
) {
    let t_s = step as f64 / 120.0;
    if let Some(item) = rec.log.baro.get(*bi).filter(|x| x.step == step) {
        *bi += 1;
        if cfg.with_baro {
            let st = &rec.flight.truth[step].get().1;
            ingest_baro_step(nav, now, st, item.reading.static_pressure_pa, sink);
        }
    }
    if let Some(item) = rec.log.gnss.get(*gi).filter(|x| x.step == step) {
        *gi += 1;
        let data = spoof_gnss_data(&item.reading, t_s);
        nav.ingest(
            &SensorInput {
                sensor: GNSS_ID,
                acquired_at: now,
                delivered_at: now,
                data,
            },
            sink,
        )
        .unwrap();
        if c.excluded_at_s.is_none()
            && nav
                .gnss_integrity()
                .is_some_and(|s| s.state == GnssIntegrityState::Excluded)
        {
            c.excluded_at_s = Some(t_s);
        }
    }
}

fn step_pilot_score(
    nav: &mut ReferenceNavigator,
    pilot: &mut Autopilot,
    now: navigate_contract::MonotonicNanos,
    t_s: f64,
    cfg: &ArmConfig,
    (truth, inc): (&sim_core::VehicleState, &sim_devices::InertialIncrement),
    c: &mut Counters,
) {
    let Some(sol) = nav.solution(now) else {
        return;
    };
    let eval_from = if cfg.continuous_imc {
        70.0
    } else {
        cfg.vmc_return_s + 7.0
    };
    score_solution(&sol, truth, t_s, eval_from, c);
    let pi = PilotInput {
        estimate: Some(sim_navigate::Estimate::new(sol)),
        sensed_rate_body: inc.delta_theta_rad / inc.dt_s,
        sensed_air_data: None,
        now,
    };
    let _ = pilot.step(&pi, step_span().as_seconds());
    if t_s >= eval_from {
        let lat_err_m =
            (sol.position.latitude_rad.to_degrees() - START_LAT_DEG).to_radians() * 6_378_137.0;
        c.max_xt = c.max_xt.max(lat_err_m.abs());
    }
}

pub fn run_arm(
    world: &CorridorWorld,
    req: &TrialRequest,
    rec: &RecordedTrial,
    cfg: &ArmConfig,
) -> ArmReport {
    let mut nav = init_navigator(world, req, cfg);
    align_navigator(&mut nav, rec, cfg);
    let clock = MasterClockBridge::default();
    let wp = sim_navigate::trial::plan_waypoints(&req.waypoints).unwrap();
    let mut pilot = Autopilot::new(trial_director(&wp, &req.vehicle).unwrap(), &req.vehicle);
    let (mut gi, mut bi, mut ti, mut seq) = (0_usize, 0_usize, 0_usize, 1_u32);
    let (mut sink, mut dme_s) = (Vec::new(), 0.0_f64);
    let mut c = Counters::default();
    for step in 1..rec.log.instants.len() {
        let now = clock
            .to_monotonic(*rec.log.instants.get(step).unwrap())
            .unwrap();
        let t_s = step as f64 / 120.0;
        let inc = rec.log.imu.get(step - 1).unwrap();
        ingest_imu_step(
            &mut nav,
            inc,
            now,
            cfg.inject_thermal,
            cfg.calibrated,
            &mut sink,
        );
        step_baro_and_gnss(
            &mut nav,
            now,
            rec,
            step,
            cfg,
            (&mut bi, &mut gi, &mut sink, &mut c),
        );
        if cfg.with_dme && t_s >= dme_s + 1.0 - 1e-6 {
            dme_s = t_s;
            ingest_dme_pair(
                &mut nav,
                &rec.flight.truth[step].get().1,
                now,
                &mut seq,
                &mut sink,
            );
        }
        if cfg.with_vo_coast {
            ingest_vo_coast_step(&mut nav, &clock, rec, step, &mut sink);
        }
        if cfg.with_cam {
            let ctx = CameraStepCtx {
                ti: &mut ti,
                step,
                t_s,
                c: &mut c,
            };
            step_camera_frame(&mut nav, &clock, rec, cfg, &mut sink, ctx);
        }
        if step.is_multiple_of(12) {
            step_pilot_score(
                &mut nav,
                &mut pilot,
                now,
                t_s,
                cfg,
                (&rec.flight.truth[step].get().1, inc),
                &mut c,
            );
        }
    }
    finish_report(&mut nav, &clock, rec, &c, cfg)
}
