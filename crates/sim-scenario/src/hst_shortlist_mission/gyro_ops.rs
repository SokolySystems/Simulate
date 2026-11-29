//! Phase 3 (optional): 7-DoF robotic arm + `HST` Aft Shroud Bay 2 RSU gyroscope
//! replacement simulation on the docked `HST + Servicer` stack under 6-DoF `DOP853`
//! stabilized solely by momentum-conserving reaction wheels (zero RCS plumes).

use core::f64::consts::{PI, TAU};

use glam::{DQuat, DVec3};
use sim_hst::hst_orbit_summary;
use sim_orbital::{
    BuiltinSolarSystem2026_2028, ContinuousControlLaw, ContinuousPlantState, Dop853Tolerances,
    EnvironmentContext, EnvironmentLaw, EnvironmentLoads, ForceModel, MassPropertiesModel,
    PlantPropagationOutput, PlantStageWrench, PropagationAudit, PropellantMode, TdbEpoch,
    clamp_vec_norm, propagate_plant_interval, quat_geodesic_angle_rad, quat_normalize_portable,
    quat_rotate_vec_portable,
};

use super::{
    catalog::{BonusGyroKitSummary, GyroBonusOption, HST_BAY2_REACH_REQUIRED_M},
    physics_math::{COMPOSITE_RW_MODE, mission_err, vec_norm},
};
use crate::{ScenarioError, SolarPowerBudget};

const MAX_ATTITUDE_ERROR_DEG: f64 = 0.5;
const MAX_BODY_RATE_DEG_S: f64 = 0.05;
const MAX_RW_MOMENTUM_NMS: f64 = 4_000.0;
const RW_MAX_TORQUE_NM: f64 = 20.0;
const BATTERY_BUFFER_W: f64 = 220.0;

/// Verification telemetry from the docked robotic RSU gyroscope servicing phase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoboticGyroOpsReport {
    /// `true` iff a robotic gyro servicing kit was flown and executed.
    pub executed: bool,
    /// Selected gyroscope kit option (`None`, `SingleRsuRescue`, or `FullThreeRsuRefresh`).
    pub option: GyroBonusOption,
    /// Simulated servicing duration (`s`, 1 full orbit when active).
    pub duration_s: f64,
    /// Required reach from aft `SCM` collar to Aft Shroud Bay 2 (`m`).
    pub bay2_reach_required_m: f64,
    /// Extended 7-DoF manipulator reach (`m`, `3.20 m` when active).
    pub arm_reach_m: f64,
    /// Geometric reach clearance (`arm_reach_m - bay2_reach_required_m`, `m`).
    pub clearance_margin_m: f64,
    /// Active robotic manipulation power demand (`W`).
    pub active_arm_power_w: f64,
    /// Orbit-averaged PV array electrical output (`W`).
    pub orbit_avg_pv_w: f64,
    /// Peak composite attitude excursion from inertial hold (`deg`, `< 0.5 deg`).
    pub peak_attitude_error_deg: f64,
    /// Peak composite angular rate during Bay-2 manipulation (`deg/s`, `< 0.05 deg/s`).
    pub peak_body_rate_deg_s: f64,
    /// Peak internal reaction-wheel momentum norm (`N*m*s`, `<= 4000 N*m*s`).
    pub peak_rw_momentum_nms: f64,
}

struct GyroServicingLaw {
    mass_model: MassPropertiesModel,
    q_hold: DQuat,
    rsu_count: u32,
    orbit_period_s: f64,
}

impl ContinuousControlLaw for GyroServicingLaw {
    fn evaluate_stage(
        &self,
        tau_s: f64,
        _epoch: TdbEpoch,
        state: &ContinuousPlantState,
    ) -> PlantStageWrench {
        let i_mat = self.mass_model.inertia_tensor(state.propellant_mass_kg);
        let q_unit = quat_normalize_portable(state.q_body_to_icrf);
        let q_err = quat_normalize_portable(self.q_hold * q_unit.conjugate());
        let sin_half = DVec3::new(q_err.x, q_err.y, q_err.z);
        let sign_w = if q_err.w < 0.0 { -1.0 } else { 1.0 };
        let err_icrf = 2.0 * sign_w * sin_half;
        let err_body = quat_rotate_vec_portable(q_unit.conjugate(), err_icrf);
        let gyro = state
            .omega_body_rad_s
            .cross(i_mat * state.omega_body_rad_s + state.h_rw_body_nms);
        let tau_rw = clamp_vec_norm(
            i_mat * (0.60 * err_body - 1.80 * state.omega_body_rad_s) + gyro,
            RW_MAX_TORQUE_NM,
        );
        let ext_torque = rsu_manipulation_torque_nm(tau_s, self.rsu_count, self.orbit_period_s);
        PlantStageWrench {
            main_thrust_body_n: DVec3::ZERO,
            main_exhaust_vel_m_s: 0.0,
            rcs_force_body_n: DVec3::ZERO,
            rcs_exhaust_vel_m_s: 0.0,
            env_force_body_n: DVec3::ZERO,
            ext_torque_body_nm: ext_torque,
            rw_torque_cmd_body_nm: tau_rw,
            stage_audit: PropagationAudit::default(),
        }
    }
}

fn rsu_manipulation_torque_nm(tau_s: f64, rsu_count: u32, orbit_period_s: f64) -> DVec3 {
    if rsu_count == 0 || orbit_period_s <= 0.0 {
        return DVec3::ZERO;
    }
    let cycle_s = orbit_period_s / f64::from(rsu_count);
    let local_t = libm::fmod(tau_s.max(0.0), cycle_s);
    let unlatch = raised_cosine(local_t, 120.0, 8.0) * 15.0;
    let slew = if (240.0..=300.0).contains(&local_t) {
        libm::sin(((local_t - 240.0) / 60.0) * TAU) * 4.5
    } else {
        0.0
    };
    let relatch = raised_cosine(local_t, 420.0, 8.0) * 15.0;
    DVec3::new(unlatch - relatch, slew, 0.5 * (unlatch + relatch))
}

fn raised_cosine(t: f64, start: f64, width: f64) -> f64 {
    if t < start || t > start + width {
        return 0.0;
    }
    let u = (t - start) / width;
    0.5 * (1.0 - libm::cos(2.0 * PI * u))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_gyro_servicing_ops(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: TdbEpoch,
    mated_state: &ContinuousPlantState,
    mated_mass: &MassPropertiesModel,
    composite_loads: &EnvironmentLoads,
    bonus_kit: BonusGyroKitSummary,
    power_budget: &SolarPowerBudget,
) -> Result<(TdbEpoch, ContinuousPlantState, RoboticGyroOpsReport, bool), ScenarioError> {
    if bonus_kit.option == GyroBonusOption::None {
        return Ok((
            epoch,
            *mated_state,
            idle_gyro_report(power_budget.orbit_avg_array_power_w),
            false,
        ));
    }
    let clearance_margin_m = verify_arm_envelopes(bonus_kit, power_budget)?;
    let period_s = hst_orbit_summary(mated_state).period_s;
    let end_epoch = epoch.advanced_seconds(period_s);
    let q_hold = quat_normalize_portable(mated_state.q_body_to_icrf);
    let law = GyroServicingLaw {
        mass_model: *mated_mass,
        q_hold,
        rsu_count: bonus_kit.rsu_count,
        orbit_period_s: period_s,
    };
    let env_law = EnvironmentLaw {
        inner: &law,
        loads: composite_loads,
        context: EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            mated_mass,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let out = propagate_plant_interval(
        mated_state,
        epoch,
        end_epoch,
        None,
        &gyro_tols(),
        mated_mass,
        PropellantMode::FiniteVariableMass,
        COMPOSITE_RW_MODE,
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
    )?;
    let report = summarize_gyro_outcome(
        &out,
        q_hold,
        period_s,
        bonus_kit,
        clearance_margin_m,
        power_budget,
    )?;
    Ok((
        end_epoch,
        out.final_state,
        report,
        out.audit.mass_conservation_exempt,
    ))
}

fn idle_gyro_report(orbit_avg_pv_w: f64) -> RoboticGyroOpsReport {
    RoboticGyroOpsReport {
        executed: false,
        option: GyroBonusOption::None,
        duration_s: 0.0,
        bay2_reach_required_m: HST_BAY2_REACH_REQUIRED_M,
        arm_reach_m: 0.0,
        clearance_margin_m: 0.0,
        active_arm_power_w: 0.0,
        orbit_avg_pv_w,
        peak_attitude_error_deg: 0.0,
        peak_body_rate_deg_s: 0.0,
        peak_rw_momentum_nms: 0.0,
    }
}

fn verify_arm_envelopes(
    bonus_kit: BonusGyroKitSummary,
    power_budget: &SolarPowerBudget,
) -> Result<f64, ScenarioError> {
    let clearance_margin_m = bonus_kit.arm_reach_m - HST_BAY2_REACH_REQUIRED_M;
    if clearance_margin_m < 0.0 {
        return Err(mission_err(&format!(
            "arm reach {:.2} m < required Bay 2 reach {:.2} m",
            bonus_kit.arm_reach_m, HST_BAY2_REACH_REQUIRED_M
        )));
    }
    if power_budget.orbit_avg_array_power_w + BATTERY_BUFFER_W < bonus_kit.arm_power_w {
        return Err(mission_err(&format!(
            "PV+battery {:.1} W < active arm power {:.1} W",
            power_budget.orbit_avg_array_power_w + BATTERY_BUFFER_W,
            bonus_kit.arm_power_w
        )));
    }
    Ok(clearance_margin_m)
}

fn gyro_tols() -> Dop853Tolerances {
    Dop853Tolerances {
        rtol: 1.0e-8,
        atol_pos_m: 1.0e-3,
        atol_vel_m_s: 1.0e-5,
        atol_att_rad: 1.0e-6,
        atol_omega_rad_s: 1.0e-7,
        atol_mass_kg: 1.0e-6,
        atol_h_rw_nms: 1.0e-2,
        h_min_s: 1.0e-7,
        h_max_s: 2.0,
        h_init_s: 0.5,
        max_steps: 200_000,
    }
}

fn summarize_gyro_outcome(
    out: &PlantPropagationOutput,
    q_hold: DQuat,
    period_s: f64,
    bonus_kit: BonusGyroKitSummary,
    clearance_margin_m: f64,
    power_budget: &SolarPowerBudget,
) -> Result<RoboticGyroOpsReport, ScenarioError> {
    let mut peak_att_deg = 0.0_f64;
    let mut peak_rate_deg_s = 0.0_f64;
    let mut peak_rw_nms = 0.0_f64;
    for seg in &out.segments {
        let st = &seg.end_state;
        peak_att_deg =
            peak_att_deg.max(quat_geodesic_angle_rad(st.q_body_to_icrf, q_hold).to_degrees());
        peak_rate_deg_s = peak_rate_deg_s.max(vec_norm(st.omega_body_rad_s).to_degrees());
        peak_rw_nms = peak_rw_nms.max(vec_norm(st.h_rw_body_nms));
    }
    peak_att_deg = peak_att_deg
        .max(quat_geodesic_angle_rad(out.final_state.q_body_to_icrf, q_hold).to_degrees());
    peak_rate_deg_s = peak_rate_deg_s.max(vec_norm(out.final_state.omega_body_rad_s).to_degrees());
    peak_rw_nms = peak_rw_nms.max(vec_norm(out.final_state.h_rw_body_nms));
    if peak_att_deg >= MAX_ATTITUDE_ERROR_DEG
        || peak_rate_deg_s >= MAX_BODY_RATE_DEG_S
        || peak_rw_nms > MAX_RW_MOMENTUM_NMS
    {
        return Err(mission_err(&format!(
            "gyro servicing attitude exceeded limits: att={peak_att_deg:.4}deg rate={peak_rate_deg_s:.5}deg/s rw={peak_rw_nms:.1}Nms"
        )));
    }
    Ok(RoboticGyroOpsReport {
        executed: true,
        option: bonus_kit.option,
        duration_s: period_s,
        bay2_reach_required_m: HST_BAY2_REACH_REQUIRED_M,
        arm_reach_m: bonus_kit.arm_reach_m,
        clearance_margin_m,
        active_arm_power_w: bonus_kit.arm_power_w,
        orbit_avg_pv_w: power_budget.orbit_avg_array_power_w,
        peak_attitude_error_deg: peak_att_deg,
        peak_body_rate_deg_s: peak_rate_deg_s,
        peak_rw_momentum_nms: peak_rw_nms,
    })
}
