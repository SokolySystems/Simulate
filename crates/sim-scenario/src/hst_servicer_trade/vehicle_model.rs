//! Composite `HST + Servicer` mass/inertia, drag/SRP loads, eclipse duty, and
//! prograde continuous control law shared by high-thrust and low-thrust branches.

use glam::{DMat3, DQuat, DVec3};
use sim_hst::{
    HST_CD, HST_CR, HST_DRAG_AREA_M2, HST_INERTIA_DIAGONAL_KG_M2, HST_MASS_KG, HST_SRP_AREA_M2,
};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, ContinuousControlLaw, ContinuousPlantState, Dop853Tolerances,
    DragSurface, EnvironmentContext, EnvironmentLoad, EnvironmentLoadSpec, EnvironmentLoads,
    EnvironmentStage, EphemerisCatalog, ForceModel, GravityError, MassPropertiesModel, NaifId,
    PlantStageWrench, PropagationAudit, ReactionWheelMode, SrpSurface, TdbEpoch, clamp_vec_norm,
    quat_normalize_portable, quat_rotate_vec_portable,
};
use sim_spacetime::SolarFluxModel;

use crate::ScenarioError;

use super::spec::{EclipseThrustPolicy, ParametricServicerSpec};

pub(super) fn build_composite_mass_model(spec: &ParametricServicerSpec) -> MassPropertiesModel {
    let dry_serv = spec.total_dry_mass_kg();
    let dry_total = HST_MASS_KG + dry_serv;
    // Composite rigid-body inertia with servicer CG ~6.5 m aft of HST CG along -Y.
    let sep = 6.5_f64;
    let d_hst = sep * (dry_serv / dry_total);
    let d_serv = sep * (HST_MASS_KG / dry_total);
    let steiner = HST_MASS_KG * d_hst * d_hst + dry_serv * d_serv * d_serv;
    let ixx = HST_INERTIA_DIAGONAL_KG_M2[0] + dry_serv * 1.5 + steiner;
    let iyy = HST_INERTIA_DIAGONAL_KG_M2[1] + dry_serv * 1.0;
    let izz = HST_INERTIA_DIAGONAL_KG_M2[2] + dry_serv * 1.5 + steiner;
    MassPropertiesModel::diagonal(dry_total, [ixx, iyy, izz], [8.0, 4.0, 8.0])
}

pub(super) fn build_composite_loads(
    spec: &ParametricServicerSpec,
    ref_total_mass_kg: f64,
) -> (EnvironmentLoads, DragSurface) {
    let serv_area = spec.total_drag_area_m2();
    let eff_cda = HST_CD * HST_DRAG_AREA_M2 + spec.cd * serv_area;
    let drag = DragSurface {
        ballistic_coefficient_kg_m2: ref_total_mass_kg / eff_cda.max(1.0e-3),
    };
    let srp_area = HST_SRP_AREA_M2 + serv_area;
    let eff_cr = (HST_CR * HST_SRP_AREA_M2 + spec.cr * serv_area) / srp_area.max(1.0e-3);
    let srp = SrpSurface {
        area_m2: srp_area,
        reflectivity_coefficient: eff_cr,
    };
    let loads = [
        EnvironmentLoadSpec::SolarRadiationPressure(srp),
        EnvironmentLoadSpec::Drag(drag),
    ]
    .into_iter()
    .collect();
    (loads, drag)
}

pub(super) fn align_state_prograde(
    state: &ContinuousPlantState,
    prop_mass_kg: f64,
) -> ContinuousPlantState {
    let h_hat = unit_or(state.pos_rel_icrf_m.cross(state.vel_rel_icrf_m_s), DVec3::Z);
    let y_hat = unit_or(state.vel_rel_icrf_m_s, DVec3::Y);
    let z_hat = unit_or(h_hat.cross(y_hat), DVec3::X);
    let q_prograde =
        quat_normalize_portable(DQuat::from_mat3(&DMat3::from_cols(h_hat, y_hat, z_hat)));
    ContinuousPlantState {
        primary_body: state.primary_body,
        pos_rel_icrf_m: state.pos_rel_icrf_m,
        vel_rel_icrf_m_s: state.vel_rel_icrf_m_s,
        q_body_to_icrf: q_prograde,
        omega_body_rad_s: DVec3::ZERO,
        propellant_mass_kg: prop_mass_kg.max(0.0),
        h_rw_body_nms: DVec3::ZERO,
    }
}

pub(super) fn composite_rw_mode() -> ReactionWheelMode {
    ReactionWheelMode::ConserveMomentum {
        h_max_nms: 4_000.0,
        tau_max_nm: 20.0,
    }
}

pub(super) fn vec_norm(v: DVec3) -> f64 {
    libm::sqrt(v.length_squared())
}

pub(super) fn unit_or(v: DVec3, fallback: DVec3) -> DVec3 {
    let n = vec_norm(v);
    if n > 1.0e-12 { v / n } else { fallback }
}

pub(super) fn sample_drag_force_n(
    drag: &DragSurface,
    force_model: &ForceModel,
    solar: &BuiltinSolarSystem2026_2028,
    mass_model: &MassPropertiesModel,
    epoch: TdbEpoch,
    state: &ContinuousPlantState,
) -> Result<f64, ScenarioError> {
    let context = EnvironmentContext::of(
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        mass_model,
    );
    let Some(body) = context.bodies.get(state.primary_body) else {
        return Ok(0.0);
    };
    let rotation = context
        .orientation
        .body_rotation(state.primary_body, epoch)
        .map_err(GravityError::Orientation)?;
    let position_fixed_m = rotation.r_icrf_to_fixed * state.pos_rel_icrf_m;
    let vessel_from_icrf =
        DMat3::from_quat(quat_normalize_portable(state.q_body_to_icrf).conjugate());
    let about = sim_orbital::BodyFixedState {
        body,
        rotation,
        position_fixed_m,
        velocity_fixed_m_s: rotation.r_icrf_to_fixed * state.vel_rel_icrf_m_s
            - rotation.omega_body_rad_s.cross(position_fixed_m),
        fixed_to_vessel: vessel_from_icrf * rotation.r_icrf_to_fixed.transpose(),
    };
    let stage = EnvironmentStage {
        epoch,
        state,
        mass_kg: mass_model.total_mass_kg(state.propellant_mass_kg),
        inertia_body: mass_model.inertia_tensor(state.propellant_mass_kg),
        about: Some(about),
        context: &context,
    };
    let w = drag.wrench(&stage)?;
    Ok(vec_norm(w.force_body_n))
}

pub(super) fn sample_lit_fraction(
    sunlight: &SolarFluxModel,
    ephemeris: &dyn EphemerisCatalog,
    epoch: TdbEpoch,
    state: &ContinuousPlantState,
) -> Result<f64, GravityError> {
    let origin_ssb_m = if state.primary_body == NaifId::SSB {
        DVec3::ZERO
    } else {
        ephemeris
            .geometric_state_icrf(
                state.primary_body,
                NaifId::SSB,
                epoch,
                sim_orbital::DerivativeOrder::Position,
            )?
            .pos_m
    };
    let sample = sunlight.sample(origin_ssb_m + state.pos_rel_icrf_m, epoch, ephemeris)?;
    Ok(sample.lit_fraction)
}

pub(super) fn eclipse_duty_from_lit(policy: EclipseThrustPolicy, lit_fraction: f64) -> f64 {
    match policy {
        EclipseThrustPolicy::Continuous => 1.0,
        EclipseThrustPolicy::SunlitOnly => lit_fraction.clamp(0.0, 1.0),
        EclipseThrustPolicy::BatteryBuffered {
            max_eclipse_duty_frac,
        } => lit_fraction
            .clamp(0.0, 1.0)
            .max(max_eclipse_duty_frac.clamp(0.0, 1.0)),
    }
}

pub(super) fn orbit_tols_fast() -> Dop853Tolerances {
    Dop853Tolerances {
        rtol: 1.0e-7,
        atol_pos_m: 1.0e-2,
        atol_vel_m_s: 1.0e-4,
        atol_att_rad: 1.0e-5,
        atol_omega_rad_s: 1.0e-6,
        atol_mass_kg: 1.0e-4,
        atol_h_rw_nms: 1.0e-2,
        h_min_s: 1.0e-6,
        h_max_s: 60.0,
        h_init_s: 5.0,
        max_steps: 100_000,
    }
}

pub(super) fn orbit_tols_burn() -> Dop853Tolerances {
    Dop853Tolerances {
        rtol: 1.0e-8,
        atol_pos_m: 1.0e-3,
        atol_vel_m_s: 1.0e-5,
        atol_att_rad: 1.0e-5,
        atol_omega_rad_s: 1.0e-6,
        atol_mass_kg: 1.0e-5,
        atol_h_rw_nms: 1.0e-2,
        h_min_s: 1.0e-6,
        h_max_s: 5.0,
        h_init_s: 1.0,
        max_steps: 100_000,
    }
}

/// Prograde-tracking composite servicer + `HST` continuous control law supporting
/// nominal thrust capping, structural acceleration limiting, and live eclipse gating.
pub(super) struct ServicerProgradeLaw<'a> {
    pub(super) mass_model: MassPropertiesModel,
    pub(super) nominal_thrust_n: f64,
    pub(super) exhaust_vel_m_s: f64,
    pub(super) max_docked_accel_m_s2: f64,
    pub(super) thrust_active: bool,
    pub(super) apogee_gate_only: bool,
    pub(super) eclipse_policy: EclipseThrustPolicy,
    pub(super) sunlight: &'a SolarFluxModel,
    pub(super) ephemeris: &'a dyn EphemerisCatalog,
}

impl ContinuousControlLaw for ServicerProgradeLaw<'_> {
    fn evaluate_stage(
        &self,
        _tau_s: f64,
        epoch: TdbEpoch,
        state: &ContinuousPlantState,
    ) -> PlantStageWrench {
        self.evaluate_stage_checked(0.0, epoch, state)
            .unwrap_or_default()
    }

    fn evaluate_stage_checked(
        &self,
        _tau_s: f64,
        epoch: TdbEpoch,
        state: &ContinuousPlantState,
    ) -> Result<PlantStageWrench, GravityError> {
        let m_tot = self.mass_model.total_mass_kg(state.propellant_mass_kg);
        let i_mat = self.mass_model.inertia_tensor(state.propellant_mass_kg);
        let q_unit = quat_normalize_portable(state.q_body_to_icrf);
        let q_inv = q_unit.conjugate();
        let cur_y = quat_rotate_vec_portable(q_unit, DVec3::Y);
        let des_y = unit_or(state.vel_rel_icrf_m_s, cur_y);
        let cos_err = cur_y.dot(des_y).clamp(-1.0, 1.0);
        let err_angle = libm::acos(cos_err);
        let err_body = quat_rotate_vec_portable(q_inv, cur_y.cross(des_y));
        let gyro = state
            .omega_body_rad_s
            .cross(i_mat * state.omega_body_rad_s + state.h_rw_body_nms);
        let tau_rw = clamp_vec_norm(
            i_mat * (0.09 * err_body - 0.54 * state.omega_body_rad_s) + gyro,
            20.0,
        );

        let apogee_duty = if self.apogee_gate_only {
            apogee_burn_duty(state)
        } else {
            1.0
        };
        let thrust_n = if self.thrust_active && err_angle <= 0.10 && apogee_duty > 0.0 {
            let duty = apogee_duty
                * match self.eclipse_policy {
                    EclipseThrustPolicy::Continuous => 1.0,
                    _ => {
                        let lit = sample_lit_fraction(self.sunlight, self.ephemeris, epoch, state)?;
                        eclipse_duty_from_lit(self.eclipse_policy, lit)
                    }
                };
            let accel_cap_n = ((self.max_docked_accel_m_s2 - 1.0e-4).max(0.0)) * m_tot;
            (self.nominal_thrust_n * duty).min(accel_cap_n)
        } else {
            0.0
        };

        Ok(PlantStageWrench {
            main_thrust_body_n: DVec3::new(0.0, thrust_n, 0.0),
            main_exhaust_vel_m_s: self.exhaust_vel_m_s,
            rcs_force_body_n: DVec3::ZERO,
            rcs_exhaust_vel_m_s: 0.0,
            env_force_body_n: DVec3::ZERO,
            ext_torque_body_nm: DVec3::ZERO,
            rw_torque_cmd_body_nm: tau_rw,
            stage_audit: PropagationAudit::default(),
        })
    }
}

fn apogee_burn_duty(state: &ContinuousPlantState) -> f64 {
    let mu = sim_geo::BodyEllipsoid::WGS84.mu_m3_s2;
    let r = state.pos_rel_icrf_m;
    let v = state.vel_rel_icrf_m_s;
    let r_mag = vec_norm(r).max(1.0);
    let v_sq = v.length_squared();
    let energy = 0.5 * v_sq - mu / r_mag;
    let a = -mu / (2.0 * energy);
    let e_vec = ((v_sq - mu / r_mag) * r - r.dot(v) * v) / mu;
    let e = vec_norm(e_vec);
    if e <= 0.0004 {
        return 1.0;
    }
    let phase = (r_mag / a.max(1.0) - 1.0) / e;
    let u = ((phase - 0.35) / 0.30).clamp(0.0, 1.0);
    u * u * u * (10.0 + u * (-15.0 + 6.0 * u))
}
