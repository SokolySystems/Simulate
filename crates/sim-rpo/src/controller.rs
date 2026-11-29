//! Closed-loop 6-DoF autonomous rendezvous and docking (`RPO`) controller.
//!
//! Implements both [`sim_orbital::ContinuousControlLaw`] (for continuous `DOP853` orbital
//! propagation against an analytic Keplerian target reference) and deterministic discrete
//! stepping via [`RpoDockingController::evaluate_rpo_step`].

mod geometry;

use glam::{DMat3, DVec3};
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
    tumbling::{sweeping_tumble_escape_direction, torque_free_omega_dot},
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
    /// Optional target body-frame inertia tensor ($\text{kg}\cdot\text{m}^2$) for Euler $\dot{\boldsymbol{\omega}}_t$ feed-forward.
    #[serde(with = "geometry::serde_opt_dmat3")]
    pub target_inertia_body_kg_m2: Option<DMat3>,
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
            target_inertia_body_kg_m2: None,
        }
    }

    /// Attaches a target body-frame inertia tensor for torque-free nutation feed-forward.
    #[must_use]
    pub const fn with_target_inertia_body(mut self, inertia: DMat3) -> Self {
        self.target_inertia_body_kg_m2 = Some(inertia);
        self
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
        let target_inertia = self.target_inertia_body_kg_m2.or_else(|| {
            self.target_reference
                .and_then(|r| r.target_inertia_body_kg_m2)
        });
        let target_omega_dot_body = match target_inertia {
            Some(inertia) => torque_free_omega_dot(target_state.omega_body_rad_s, inertia)?,
            None => DVec3::ZERO,
        };
        let geom = compute_relative_geometry(
            chaser_state,
            &self.chaser_mount,
            target_state,
            &self.target_mount,
            target_omega_dot_body,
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
                target_spin_rate_deg_s: geom.target_spin_rate_deg_s,
                rate_sync_error_deg_s: geom.rate_sync_error_deg_s,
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
        if matches!(
            phase,
            RpoPhase::HardDockComplete | RpoPhase::PostCaptureDetumble
        ) {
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
        let a_tidal_ff = tidal_gravity_gradient_ff(
            target_state.pos_rel_icrf_m,
            chaser_state.pos_rel_icrf_m,
            self.actuators.mu_m3_s2,
        );
        if phase == RpoPhase::AbortCam && geom.target_spin_rate_deg_s > 0.25 {
            return self.sweeping_abort_accel_icrf(geom, a_tidal_ff);
        }
        let v_close_des = self.desired_closing_speed_m_s(phase, geom.axial_range_m);
        let use_corot = self.mode == RpoControlMode::UncontrolledSpinSyncDock;
        let (v_ax_meas, v_lat_meas) = if use_corot {
            (geom.v_corot_ax_m_s, geom.v_corot_lat_icrf_m_s)
        } else {
            (geom.v_rel_ax_m_s, geom.v_rel_lat_icrf_m_s)
        };
        let dv_ax_raw = -v_close_des - v_ax_meas;
        let in_plume = phase != RpoPhase::AbortCam
            && geom.axial_range_m < self.safety.plume_impingement_range_m;
        let (dv_ax, plume_deadband) =
            if in_plume && dv_ax_raw.abs() < self.safety.plume_braking_deadband_m_s {
                (0.0, true)
            } else {
                (dv_ax_raw, false)
            };
        let v_lat_limit = match phase {
            RpoPhase::TerminalSoftCapture => 0.08,
            RpoPhase::AbortCam => 0.25,
            _ => 0.40,
        };
        let lat_pos_gain = if use_corot { 0.45 } else { 0.30 };
        let v_lat_des = if matches!(phase, RpoPhase::AbortCam | RpoPhase::SensorBlackoutHold) {
            DVec3::ZERO
        } else {
            clamp_vec_norm(-lat_pos_gain * geom.d_lat_icrf_m, v_lat_limit)
        };
        let mut a_ax = (if in_plume { 0.85 } else { 0.70 }) * dv_ax;
        if in_plume {
            a_ax = a_ax.clamp(-0.04, 0.05);
        }
        let lat_gain = if phase == RpoPhase::TerminalSoftCapture || use_corot {
            1.10
        } else {
            0.85
        };
        let a_rot_ff = if use_corot {
            geom.forced_motion_ff_icrf_m_s2
        } else {
            DVec3::ZERO
        };
        (
            v_close_des,
            a_ax * geom.target_outward_icrf
                + lat_gain * (v_lat_des - v_lat_meas)
                + a_tidal_ff
                + a_rot_ff,
            plume_deadband,
        )
    }

    fn sweeping_abort_accel_icrf(
        &self,
        geom: &RelativeGeometry,
        a_tidal_ff: DVec3,
    ) -> (f64, DVec3, bool) {
        let esc_dir = sweeping_tumble_escape_direction(
            geom.delta_p_icrf_m,
            geom.target_outward_icrf,
            geom.target_omega_icrf_rad_s,
        );
        let dv_esc = self.safety.cam_escape_speed_m_s * esc_dir - geom.v_rel_icrf_m_s;
        (
            -self.safety.cam_escape_speed_m_s,
            0.85 * dv_esc + a_tidal_ff,
            false,
        )
    }

    fn desired_closing_speed_m_s(&self, phase: RpoPhase, axial_range_m: f64) -> f64 {
        match phase {
            RpoPhase::AbortCam => -self.safety.cam_escape_speed_m_s,
            RpoPhase::SensorBlackoutHold | RpoPhase::CorridorAlignmentCorrection => 0.0,
            RpoPhase::SpinRateSync => {
                (0.15 * (axial_range_m - self.safety.spin_sync_standoff_m)).clamp(-0.12, 0.12)
            }
            RpoPhase::VbarHoldS1 if self.mode == RpoControlMode::HoldAtVbar => {
                (0.15 * (axial_range_m - self.safety.vbar_hold_range_m)).clamp(-0.195, 0.195)
            }
            _ => self
                .safety
                .scheduled_closing_speed_m_s(axial_range_m)
                .min(0.195),
        }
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
        let sync_mode = self.mode == RpoControlMode::UncontrolledSpinSyncDock;
        let att_gain = if sync_mode { 0.65 } else { 0.45 };
        let rate_gain = if sync_mode { 2.0 } else { 1.50 };
        let omega_des =
            omega_t_in_c + clamp_vec_norm(att_gain * e_theta, self.actuators.max_slew_rate_rad_s);
        let omega_err = omega_des - chaser_state.omega_body_rad_s;

        let omega_dot_ff = if sync_mode {
            let omega_dot_t_in_c =
                quat_rotate_vec_portable(qc.conjugate(), geom.target_omega_dot_icrf_rad_s2);
            omega_dot_t_in_c - chaser_state.omega_body_rad_s.cross(omega_t_in_c)
        } else {
            DVec3::ZERO
        };

        let i_mat = chaser_mass.inertia_tensor(chaser_state.propellant_mass_kg);
        let h_tot = i_mat * chaser_state.omega_body_rad_s + chaser_state.h_rw_body_nms;
        let gyro = chaser_state.omega_body_rad_s.cross(h_tot);
        clamp_vec_norm(
            i_mat * (rate_gain * omega_err + omega_dot_ff) + gyro,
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
        let Ok((target_state, target_omega_dot_body)) = target_ref.state_and_omega_dot_at(epoch)
        else {
            return PlantStageWrench::default();
        };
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
            target_omega_dot_body,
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
                target_spin_rate_deg_s: geom.target_spin_rate_deg_s,
                rate_sync_error_deg_s: geom.rate_sync_error_deg_s,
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
