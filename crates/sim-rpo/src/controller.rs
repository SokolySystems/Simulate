//! Closed-loop 6-DoF autonomous rendezvous and docking (`RPO`) controller.
//!
//! Implements both [`sim_orbital::ContinuousControlLaw`] (for continuous `DOP853` orbital
//! propagation against an analytic Keplerian target reference) and deterministic discrete
//! stepping via [`RpoDockingController::evaluate_rpo_step`].

mod geometry;

use glam::DVec3;
use serde::{Deserialize, Serialize};
use sim_orbital::{
    ContinuousControlLaw, ContinuousPlantState, MassPropertiesModel, PlantStageWrench,
    PropagationAudit, TdbEpoch, clamp_vec_norm, quat_normalize_portable, quat_rotate_vec_portable,
};

use crate::{
    error::RpoError,
    ports::{DockingPortEnvelope, DockingPortMount, PortContactCheck},
    state_machine::{
        PhaseTransitionInput, RpoControlMode, RpoPhase, RpoSafetyConfig, evaluate_phase_transition,
    },
};

use geometry::{
    RelativeGeometry, build_telemetry, compute_relative_geometry, desired_chaser_quat,
    tidal_gravity_gradient_ff,
};
pub use geometry::{RpoActuatorConfig, RpoStepOutput, RpoStepTelemetry, TargetOrbitReference};

/// Closed-loop 6-DoF autonomous rendezvous and docking controller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpoDockingController {
    /// Current state-machine phase.
    pub phase: RpoPhase,
    /// Commanded operating mode.
    pub mode: RpoControlMode,
    /// Corridor, rate schedule, plume deadband, and CAM configuration.
    pub safety: RpoSafetyConfig,
    /// Actuator limits and gravity-gradient feed-forward configuration.
    pub actuators: RpoActuatorConfig,
    /// Chaser docking port mount in chaser body frame.
    pub chaser_mount: DockingPortMount,
    /// Target docking port mount in target body frame.
    pub target_mount: DockingPortMount,
    /// Chaser mass properties (used by `ContinuousControlLaw` and step evaluation).
    pub chaser_mass: MassPropertiesModel,
    /// Optional target reference orbit for `ContinuousControlLaw` evaluation inside `DOP853`.
    pub target_reference: Option<TargetOrbitReference>,
}

impl RpoDockingController {
    /// Creates a new autonomous RPO controller initialized in `initial_phase`.
    #[must_use]
    pub fn new(
        initial_phase: RpoPhase,
        safety: RpoSafetyConfig,
        actuators: RpoActuatorConfig,
        chaser_mount: DockingPortMount,
        target_mount: DockingPortMount,
        chaser_mass: MassPropertiesModel,
    ) -> Self {
        Self {
            phase: initial_phase,
            mode: RpoControlMode::Autonomous,
            safety,
            actuators,
            chaser_mount,
            target_mount,
            chaser_mass,
            target_reference: None,
        }
    }

    /// Evaluates one deterministic discrete RPO step, updating [`Self::phase`] and returning
    /// the commanded body wrench and full telemetry.
    pub fn evaluate_rpo_step(
        &mut self,
        chaser_state: &ContinuousPlantState,
        target_state: &ContinuousPlantState,
        chaser_mass: &MassPropertiesModel,
        port_envelope: &DockingPortEnvelope,
    ) -> Result<RpoStepOutput, RpoError> {
        self.safety.validate()?;
        port_envelope.validate()?;
        self.chaser_mass = *chaser_mass;

        let contact = port_envelope.check_contact_envelope(
            chaser_state,
            &self.chaser_mount,
            target_state,
            &self.target_mount,
        )?;
        let geom = compute_relative_geometry(
            chaser_state,
            &self.chaser_mount,
            target_state,
            &self.target_mount,
            &contact,
        )?;

        let (next_phase, cam_triggered) = evaluate_phase_transition(
            &PhaseTransitionInput {
                current_phase: self.phase,
                mode: self.mode,
                axial_range_m: geom.axial_range_m,
                lateral_offset_m: geom.lateral_offset_m,
                corridor_angle_deg: geom.corridor_angle_deg,
                closing_speed_m_s: geom.closing_speed_m_s,
                attitude_error_deg: contact.xy_rss_misalignment_deg,
                roll_error_deg: contact.z_twist_deg,
                contact_passed: contact.passed,
            },
            &self.safety,
        );
        self.phase = next_phase;

        let (wrench, mut telemetry) = self.synthesize_control(
            chaser_state,
            target_state,
            chaser_mass,
            next_phase,
            cam_triggered,
            &geom,
            &contact,
        );
        if geom.axial_range_m <= 1.0 || contact.passed {
            telemetry.contact_check = Some(contact);
        }
        Ok(RpoStepOutput {
            next_phase,
            wrench,
            telemetry,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn synthesize_control(
        &self,
        chaser_state: &ContinuousPlantState,
        target_state: &ContinuousPlantState,
        chaser_mass: &MassPropertiesModel,
        phase: RpoPhase,
        cam_triggered: bool,
        geom: &RelativeGeometry,
        contact: &PortContactCheck,
    ) -> (PlantStageWrench, RpoStepTelemetry) {
        if phase == RpoPhase::HardDockComplete {
            return (
                PlantStageWrench::default(),
                build_telemetry(
                    phase,
                    self.mode,
                    &self.safety,
                    geom,
                    contact,
                    0.0,
                    DVec3::ZERO,
                    DVec3::ZERO,
                    self.actuators.max_rcs_force_n,
                    false,
                    cam_triggered,
                ),
            );
        }

        let (v_close_des, a_cmd_icrf, plume_deadband) =
            self.compute_translational_accel_icrf(chaser_state, target_state, phase, geom);

        let qc = quat_normalize_portable(chaser_state.q_body_to_icrf);
        let m_c = chaser_mass.total_mass_kg(chaser_state.propellant_mass_kg);
        let f_raw_body = quat_rotate_vec_portable(qc.conjugate(), a_cmd_icrf) * m_c;
        let f_max = self.actuators.max_rcs_force_n.max(0.0);
        let rcs_force_body_n = DVec3::new(
            f_raw_body.x.clamp(-f_max, f_max),
            f_raw_body.y.clamp(-f_max, f_max),
            f_raw_body.z.clamp(-f_max, f_max),
        );

        let rw_torque_cmd_body_nm =
            self.compute_attitude_torque_body(chaser_state, target_state, chaser_mass, geom);

        let wrench = PlantStageWrench {
            main_thrust_body_n: DVec3::ZERO,
            main_exhaust_vel_m_s: 0.0,
            rcs_force_body_n,
            rcs_exhaust_vel_m_s: self.actuators.rcs_exhaust_vel_m_s,
            env_force_body_n: DVec3::ZERO,
            ext_torque_body_nm: DVec3::ZERO,
            rw_torque_cmd_body_nm,
            stage_audit: PropagationAudit::default(),
        };
        let telemetry = build_telemetry(
            phase,
            self.mode,
            &self.safety,
            geom,
            contact,
            v_close_des,
            rcs_force_body_n,
            rw_torque_cmd_body_nm,
            f_max,
            plume_deadband,
            cam_triggered,
        );
        (wrench, telemetry)
    }

    fn compute_translational_accel_icrf(
        &self,
        chaser_state: &ContinuousPlantState,
        target_state: &ContinuousPlantState,
        phase: RpoPhase,
        geom: &RelativeGeometry,
    ) -> (f64, DVec3, bool) {
        let nt = geom.target_outward_icrf;
        let v_close_des = match phase {
            RpoPhase::AbortCam => -self.safety.cam_escape_speed_m_s,
            RpoPhase::CorridorAlignmentCorrection => 0.0,
            RpoPhase::VbarHoldS1 if self.mode == RpoControlMode::HoldAtVbar => {
                (0.15 * (geom.axial_range_m - self.safety.vbar_hold_range_m)).clamp(-0.195, 0.195)
            }
            _ => self
                .safety
                .scheduled_closing_speed_m_s(geom.axial_range_m)
                .min(0.195),
        };

        let dv_ax_raw = -v_close_des - geom.v_rel_ax_m_s;
        let in_plume_zone = phase != RpoPhase::AbortCam
            && geom.axial_range_m < self.safety.plume_impingement_range_m;
        let (dv_ax, plume_deadband) =
            if in_plume_zone && dv_ax_raw.abs() < self.safety.plume_braking_deadband_m_s {
                (0.0, true)
            } else {
                (dv_ax_raw, false)
            };

        let v_lat_limit = match phase {
            RpoPhase::TerminalSoftCapture => 0.08,
            RpoPhase::AbortCam => 0.25,
            _ => 0.40,
        };
        let v_lat_des = if phase == RpoPhase::AbortCam {
            DVec3::ZERO
        } else {
            clamp_vec_norm(-0.30 * geom.d_lat_icrf_m, v_lat_limit)
        };
        let dv_lat = v_lat_des - geom.v_rel_lat_icrf_m_s;

        let ax_gain = if in_plume_zone { 0.85 } else { 0.70 };
        let lat_gain = if phase == RpoPhase::TerminalSoftCapture {
            1.10
        } else {
            0.85
        };
        let mut a_ax = ax_gain * dv_ax;
        if in_plume_zone {
            a_ax = a_ax.clamp(-0.04, 0.05);
        }
        let a_tidal_ff = tidal_gravity_gradient_ff(
            target_state.pos_rel_icrf_m,
            chaser_state.pos_rel_icrf_m,
            self.actuators.mu_m3_s2,
        );
        (
            v_close_des,
            a_ax * nt + lat_gain * dv_lat + a_tidal_ff,
            plume_deadband,
        )
    }

    fn compute_attitude_torque_body(
        &self,
        chaser_state: &ContinuousPlantState,
        target_state: &ContinuousPlantState,
        chaser_mass: &MassPropertiesModel,
        geom: &RelativeGeometry,
    ) -> DVec3 {
        let qc = quat_normalize_portable(chaser_state.q_body_to_icrf);
        let qt = quat_normalize_portable(target_state.q_body_to_icrf);
        let q_des = desired_chaser_quat(
            &self.chaser_mount,
            geom.target_outward_icrf,
            geom.target_clocking_icrf,
        );
        let q_err = quat_normalize_portable(qc.conjugate() * q_des);
        let sign = if q_err.w >= 0.0 { 1.0 } else { -1.0 };
        let e_theta = 2.0 * sign * DVec3::new(q_err.x, q_err.y, q_err.z);

        let omega_t_icrf = quat_rotate_vec_portable(qt, target_state.omega_body_rad_s);
        let omega_t_in_c = quat_rotate_vec_portable(qc.conjugate(), omega_t_icrf);
        let omega_des =
            omega_t_in_c + clamp_vec_norm(0.45 * e_theta, self.actuators.max_slew_rate_rad_s);
        let omega_err = omega_des - chaser_state.omega_body_rad_s;

        let i_mat = chaser_mass.inertia_tensor(chaser_state.propellant_mass_kg);
        let h_tot = i_mat * chaser_state.omega_body_rad_s + chaser_state.h_rw_body_nms;
        let gyro = chaser_state.omega_body_rad_s.cross(h_tot);
        clamp_vec_norm(
            i_mat * (1.50 * omega_err) + gyro,
            self.actuators.max_rw_torque_nm,
        )
    }
}

impl ContinuousControlLaw for RpoDockingController {
    fn evaluate_stage(
        &self,
        _tau_s: f64,
        epoch: TdbEpoch,
        state: &ContinuousPlantState,
    ) -> PlantStageWrench {
        let Some(target_ref) = self.target_reference else {
            return PlantStageWrench::default();
        };
        let target_state = target_ref.state_at(epoch);
        let env = DockingPortEnvelope::lids54_hst_tab_1_1();
        let Ok(contact) = env.check_contact_envelope(
            state,
            &self.chaser_mount,
            &target_state,
            &self.target_mount,
        ) else {
            return PlantStageWrench::default();
        };
        let Ok(geom) = compute_relative_geometry(
            state,
            &self.chaser_mount,
            &target_state,
            &self.target_mount,
            &contact,
        ) else {
            return PlantStageWrench::default();
        };
        let (phase, cam_triggered) = evaluate_phase_transition(
            &PhaseTransitionInput {
                current_phase: self.phase,
                mode: self.mode,
                axial_range_m: geom.axial_range_m,
                lateral_offset_m: geom.lateral_offset_m,
                corridor_angle_deg: geom.corridor_angle_deg,
                closing_speed_m_s: geom.closing_speed_m_s,
                attitude_error_deg: contact.xy_rss_misalignment_deg,
                roll_error_deg: contact.z_twist_deg,
                contact_passed: contact.passed,
            },
            &self.safety,
        );
        self.synthesize_control(
            state,
            &target_state,
            &self.chaser_mass,
            phase,
            cam_triggered,
            &geom,
            &contact,
        )
        .0
    }
}
