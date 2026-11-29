//! Pure-Rust `libm` orbital geometry, mass/inertia models, momentum residuals,
//! and `EnvironmentLaw` propagation wrappers for the `HST` shortlist simulator.

use core::f64::consts::TAU;

use glam::{DMat3, DQuat, DVec3};
use sim_geo::BodyEllipsoid;
use sim_hst::{
    HST_CD, HST_CR, HST_DRAG_AREA_M2, HST_INERTIA_DIAGONAL_KG_M2, HST_MASS_KG, HST_SRP_AREA_M2,
    hst_orbit_summary,
};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, ContinuousControlLaw, ContinuousPlantState, DockedAssemblyRecord,
    Dop853Tolerances, DragSurface, EnvironmentContext, EnvironmentLaw, EnvironmentLoadSpec,
    EnvironmentLoads, ForceModel, MassPropertiesModel, NaifId, PlantTrajectorySegment,
    PropellantMode, ReactionWheelMode, SrpSurface, TdbEpoch, propagate_plant_until_step,
    quat_normalize_portable, quat_rotate_vec_portable, vessel_momenta_icrf,
};

use crate::{ParametricServicerSpec, ScenarioError};

pub(super) const EARTH_MU_M3_S2: f64 = BodyEllipsoid::WGS84.mu_m3_s2;
pub(super) const EARTH_EQ_RADIUS_M: f64 = BodyEllipsoid::WGS84.semi_major_m;
pub(super) const SECONDS_PER_DAY: f64 = 86_400.0;

pub(super) const HST_RW_MODE: ReactionWheelMode = ReactionWheelMode::ConserveMomentum {
    h_max_nms: 250.0,
    tau_max_nm: 1.5,
};

pub(super) const COMPOSITE_RW_MODE: ReactionWheelMode = ReactionWheelMode::ConserveMomentum {
    h_max_nms: 4_000.0,
    tau_max_nm: 20.0,
};

pub(super) fn mission_err(detail: &str) -> ScenarioError {
    ScenarioError::OrbitalMission {
        detail: detail.to_owned(),
    }
}

pub(super) fn vec_norm(v: DVec3) -> f64 {
    libm::sqrt(v.length_squared())
}

pub(super) fn unit_or(v: DVec3, fallback: DVec3) -> DVec3 {
    let n = vec_norm(v);
    if n > 1.0e-12 { v / n } else { fallback }
}

pub(super) fn quat_from_axis_angle_libm(axis: DVec3, angle_rad: f64) -> DQuat {
    let u = unit_or(axis, DVec3::Z);
    let (s, c) = libm::sincos(0.5 * angle_rad);
    quat_normalize_portable(DQuat::from_xyzw(u.x * s, u.y * s, u.z * s, c))
}

pub(super) fn angle_between_units_rad(a: DVec3, b: DVec3) -> f64 {
    let ua = unit_or(a, DVec3::Y);
    let ub = unit_or(b, DVec3::Y);
    libm::acos(ua.dot(ub).clamp(-1.0, 1.0))
}

pub(super) fn ideal_hohmann_dv_m_s(h0_m: f64, hf_m: f64) -> f64 {
    let r0 = EARTH_EQ_RADIUS_M + h0_m;
    let rf = EARTH_EQ_RADIUS_M + hf_m;
    let a_t = 0.5 * (r0 + rf);
    let v0 = libm::sqrt(EARTH_MU_M3_S2 / r0);
    let vf = libm::sqrt(EARTH_MU_M3_S2 / rf);
    let vt1 = libm::sqrt((EARTH_MU_M3_S2 * (2.0 / r0 - 1.0 / a_t)).max(0.0));
    let vt2 = libm::sqrt((EARTH_MU_M3_S2 * (2.0 / rf - 1.0 / a_t)).max(0.0));
    (vt1 - v0).abs() + (vf - vt2).abs()
}

pub(super) fn servicer_mass_model(spec: &ParametricServicerSpec) -> MassPropertiesModel {
    let dry = spec.total_dry_mass_kg();
    let dry_diag = [0.45 * dry, 0.25 * dry, 0.45 * dry];
    MassPropertiesModel::diagonal(dry, dry_diag, [0.35, 0.20, 0.35])
}

pub(super) fn servicer_env_loads(spec: &ParametricServicerSpec) -> EnvironmentLoads {
    let ref_mass = spec.launch_wet_mass_kg();
    let area = spec.total_drag_area_m2().max(0.5);
    let drag = DragSurface {
        ballistic_coefficient_kg_m2: ref_mass / (spec.cd * area),
    };
    let srp = SrpSurface {
        area_m2: area,
        reflectivity_coefficient: spec.cr,
    };
    [
        EnvironmentLoadSpec::SolarRadiationPressure(srp),
        EnvironmentLoadSpec::Drag(drag),
    ]
    .into_iter()
    .collect()
}

pub(super) fn composite_env_loads(
    spec: &ParametricServicerSpec,
    ref_total_mass_kg: f64,
) -> EnvironmentLoads {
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
    [
        EnvironmentLoadSpec::SolarRadiationPressure(srp),
        EnvironmentLoadSpec::Drag(drag),
    ]
    .into_iter()
    .collect()
}

pub(super) fn build_composite_mass_model_from_spec(
    spec: &ParametricServicerSpec,
    extra_inert_mass_kg: f64,
) -> MassPropertiesModel {
    let dry_serv = spec.total_dry_mass_kg() + extra_inert_mass_kg;
    let dry_total = HST_MASS_KG + dry_serv;
    let sep = 6.5_f64;
    let d_hst = sep * (dry_serv / dry_total);
    let d_serv = sep * (HST_MASS_KG / dry_total);
    let steiner = HST_MASS_KG * d_hst * d_hst + dry_serv * d_serv * d_serv;
    let ixx = HST_INERTIA_DIAGONAL_KG_M2[0] + dry_serv * 1.5 + steiner;
    let iyy = HST_INERTIA_DIAGONAL_KG_M2[1] + dry_serv * 1.0;
    let izz = HST_INERTIA_DIAGONAL_KG_M2[2] + dry_serv * 1.5 + steiner;
    MassPropertiesModel::diagonal(dry_total, [ixx, iyy, izz], [8.0, 4.0, 8.0])
}

/// Reconciles `composite_mass` and `dock_record` after propellant burn so `m_a*off_a + m_b*off_b = 0`
/// holds exactly for momentum-conserving undocking.
pub(super) fn refresh_docked_record_for_propellant(
    record: &DockedAssemblyRecord,
    remaining_servicer_prop_kg: f64,
) -> (DockedAssemblyRecord, MassPropertiesModel) {
    let ma = record.mass_a.total_mass_kg(record.prop_a_kg);
    let mb = record.mass_b.total_mass_kg(remaining_servicer_prop_kg);
    let m_tot = ma + mb;
    let sep_vec = record.offset_b_merged_m - record.offset_a_merged_m;
    let off_a = -(mb / m_tot) * sep_vec;
    let off_b = (ma / m_tot) * sep_vec;

    let r_b2m = DMat3::from_quat(record.q_b_to_merged);
    let i_a = record.mass_a.inertia_tensor(record.prop_a_kg);
    let i_b_in_m =
        r_b2m * record.mass_b.inertia_tensor(remaining_servicer_prop_kg) * r_b2m.transpose();
    let i_merged = i_a + parallel_axis_shift(ma, off_a) + i_b_in_m + parallel_axis_shift(mb, off_b);

    let updated_rec = DockedAssemblyRecord {
        prop_b_kg: remaining_servicer_prop_kg.max(0.0),
        offset_a_merged_m: off_a,
        offset_b_merged_m: off_b,
        ..*record
    };
    let comp_mass = MassPropertiesModel {
        dry_mass_kg: HST_MASS_KG + record.mass_b.dry_mass_kg,
        dry_inertia_cols: i_merged.to_cols_array_2d(),
        propellant_inertia_per_kg_cols: [[0.0; 3]; 3],
        uncompensated_idot_factor: 0.0,
    };
    (updated_rec, comp_mass)
}

fn parallel_axis_shift(mass_kg: f64, r: DVec3) -> DMat3 {
    let r2 = r.length_squared();
    let outer = DMat3::from_cols(r * r.x, r * r.y, r * r.z);
    (DMat3::IDENTITY * r2 - outer) * mass_kg
}

pub(super) fn relative_momentum_residuals(
    pair_before: (&ContinuousPlantState, &MassPropertiesModel),
    pair_before_2: Option<(&ContinuousPlantState, &MassPropertiesModel)>,
    pair_after: (&ContinuousPlantState, &MassPropertiesModel),
    pair_after_2: Option<(&ContinuousPlantState, &MassPropertiesModel)>,
) -> (f64, f64) {
    let (p0a, h0a) = vessel_momenta_icrf(pair_before.0, pair_before.1);
    let (p0b, h0b) = pair_before_2.map_or((DVec3::ZERO, DVec3::ZERO), |(s, m)| {
        vessel_momenta_icrf(s, m)
    });
    let (p1a, h1a) = vessel_momenta_icrf(pair_after.0, pair_after.1);
    let (p1b, h1b) = pair_after_2.map_or((DVec3::ZERO, DVec3::ZERO), |(s, m)| {
        vessel_momenta_icrf(s, m)
    });
    let p_pre = p0a + p0b;
    let h_pre = h0a + h0b;
    let dp_rel = vec_norm((p1a + p1b) - p_pre) / vec_norm(p_pre).max(1.0);
    let dh_rel = vec_norm((h1a + h1b) - h_pre) / vec_norm(h_pre).max(1.0);
    (dp_rel, dh_rel)
}

pub(super) fn coplanar_lower_phasing_state(
    hst: &ContinuousPlantState,
    alt_offset_m: f64,
    phase_lag_deg: f64,
    prop_mass_kg: f64,
) -> ContinuousPlantState {
    let a_hst_m = hst_orbit_summary(hst)
        .semi_major_axis_m
        .max(EARTH_EQ_RADIUS_M + 150_000.0);
    let h_hat = unit_or(hst.pos_rel_icrf_m.cross(hst.vel_rel_icrf_m_s), DVec3::Z);
    let u_r_hst = unit_or(hst.pos_rel_icrf_m, DVec3::X);

    let q_lag = quat_from_axis_angle_libm(h_hat, -phase_lag_deg.to_radians());
    let u_r_serv = unit_or(quat_rotate_vec_portable(q_lag, u_r_hst), u_r_hst);
    let u_t_serv = unit_or(h_hat.cross(u_r_serv), DVec3::Y);

    let r_serv_mag = (a_hst_m - alt_offset_m).max(EARTH_EQ_RADIUS_M + 180_000.0);
    let v_serv_mag = libm::sqrt(EARTH_MU_M3_S2 / r_serv_mag);
    let q_serv = quat_normalize_portable(DQuat::from_mat3(&DMat3::from_cols(
        h_hat,
        u_t_serv,
        h_hat.cross(u_t_serv),
    )));

    ContinuousPlantState {
        primary_body: NaifId::EARTH,
        pos_rel_icrf_m: u_r_serv * r_serv_mag,
        vel_rel_icrf_m_s: u_t_serv * v_serv_mag,
        q_body_to_icrf: q_serv,
        omega_body_rad_s: DVec3::ZERO,
        propellant_mass_kg: prop_mass_kg.max(0.0),
        h_rw_body_nms: DVec3::ZERO,
    }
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

pub(super) fn orbital_burn_tols() -> Dop853Tolerances {
    Dop853Tolerances {
        rtol: 1.0e-8,
        atol_pos_m: 1.0e-3,
        atol_vel_m_s: 1.0e-5,
        atol_att_rad: 1.0e-5,
        atol_omega_rad_s: 1.0e-6,
        atol_mass_kg: 1.0e-5,
        atol_h_rw_nms: 1.0e-2,
        h_min_s: 1.0e-7,
        h_max_s: 5.0,
        h_init_s: 0.25,
        max_steps: 100_000,
    }
}

pub(super) fn orbital_coast_tols() -> Dop853Tolerances {
    Dop853Tolerances {
        rtol: 1.0e-9,
        atol_pos_m: 1.0e-4,
        atol_vel_m_s: 1.0e-7,
        atol_att_rad: 1.0e-6,
        atol_omega_rad_s: 1.0e-7,
        atol_mass_kg: 1.0e-7,
        atol_h_rw_nms: 1.0e-3,
        h_min_s: 1.0e-8,
        h_max_s: 45.0,
        h_init_s: 1.0,
        max_steps: 100_000,
    }
}

pub(super) fn time_to_apogee_s(state: &ContinuousPlantState) -> f64 {
    let sum = hst_orbit_summary(state);
    let e = sum.eccentricity.clamp(0.0, 0.99);
    let half_nu = 0.5 * sum.true_anomaly_deg.to_radians();
    let e_anom = 2.0
        * libm::atan2(
            libm::sqrt(1.0 - e) * libm::sin(half_nu),
            libm::sqrt(1.0 + e) * libm::cos(half_nu),
        );
    let mean_anom = wrap_0_tau(e_anom - e * libm::sin(e_anom));
    let dm_to_apo = wrap_0_tau(core::f64::consts::PI - mean_anom);
    sum.period_s * (dm_to_apo / TAU)
}

pub(super) fn target_orbit_speed_m_s(r_mag_m: f64, target_alt_m: f64) -> f64 {
    let a_target = EARTH_EQ_RADIUS_M + target_alt_m;
    let inv_term = (2.0 / r_mag_m.max(1.0) - 1.0 / a_target).max(0.0);
    libm::sqrt(EARTH_MU_M3_S2 * inv_term)
}

fn wrap_0_tau(ang_rad: f64) -> f64 {
    let r = libm::fmod(ang_rad, TAU);
    if r < 0.0 { r + TAU } else { r }
}

/// Propagates `state` across `duration_s` with `EnvironmentLaw` and `PropellantMode::FiniteVariableMass`.
/// Returns `(new_epoch, new_state, thrust_dv_m_s, peak_proper_accel_m_s2, mass_conservation_exempt)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn propagate_finite_with_env(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    start_epoch: TdbEpoch,
    duration_s: f64,
    state: &ContinuousPlantState,
    mass_model: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    tols: &Dop853Tolerances,
    law: &dyn ContinuousControlLaw,
) -> Result<(TdbEpoch, ContinuousPlantState, f64, f64, bool), ScenarioError> {
    if duration_s <= 0.0 {
        return Ok((start_epoch, *state, 0.0, 0.0, false));
    }
    let end_epoch = start_epoch.advanced_seconds(duration_s);
    let env_law = EnvironmentLaw {
        inner: law,
        loads,
        context: EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            mass_model,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let m0 = mass_model.total_mass_kg(state.propellant_mass_kg);
    let mut prev = sample_thrust_and_proper(&env_law, start_epoch, state, m0)?;
    let mut peak_proper = prev.1;
    let mut dv = 0.0_f64;

    let out = propagate_plant_until_step(
        state,
        start_epoch,
        end_epoch,
        None,
        tols,
        mass_model,
        PropellantMode::FiniteVariableMass,
        rw_mode,
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
        false,
        &mut |seg| {
            let t_seg = seg.start_epoch.advanced_seconds(seg.duration_s);
            let m_seg = mass_model.total_mass_kg(seg.end_state.propellant_mass_kg);
            if let Ok(cur) = sample_thrust_and_proper(&env_law, t_seg, &seg.end_state, m_seg) {
                dv += 0.5 * (prev.0 + cur.0) * seg.duration_s;
                peak_proper = peak_proper.max(cur.1);
                prev = cur;
            }
            false
        },
    )?;
    Ok((
        end_epoch,
        out.final_state,
        dv,
        peak_proper,
        out.audit.mass_conservation_exempt,
    ))
}

fn sample_thrust_and_proper(
    law: &dyn ContinuousControlLaw,
    epoch: TdbEpoch,
    state: &ContinuousPlantState,
    mass_kg: f64,
) -> Result<(f64, f64), ScenarioError> {
    let w = law.evaluate_stage_checked(0.0, epoch, state)?;
    let thrust = w.main_thrust_body_n + w.rcs_force_body_n;
    let proper = thrust + w.env_force_body_n;
    Ok((
        vec_norm(thrust) / mass_kg.max(1.0),
        vec_norm(proper) / mass_kg.max(1.0),
    ))
}

/// Propagates `state` until `stop_fn(seg)` triggers or `max_duration_s` elapses under
/// `FiniteVariableMass` and `EnvironmentLaw`, returning thrust $\Delta v$ (`m/s`).
#[allow(clippy::too_many_arguments)]
pub(super) fn propagate_law_until<P>(
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
    epoch: &mut TdbEpoch,
    state: &mut ContinuousPlantState,
    mass_model: &MassPropertiesModel,
    loads: &EnvironmentLoads,
    rw_mode: ReactionWheelMode,
    max_duration_s: f64,
    tols: &Dop853Tolerances,
    law: &dyn ContinuousControlLaw,
    thrust_active: bool,
    exhaust_vel_m_s: f64,
    peak_accel: &mut f64,
    exempt: &mut bool,
    stop_fn: &P,
) -> Result<f64, ScenarioError>
where
    P: Fn(&PlantTrajectorySegment) -> bool,
{
    if max_duration_s <= 0.0 {
        return Ok(0.0);
    }
    let start_ep = *epoch;
    let env_law = EnvironmentLaw {
        inner: law,
        loads,
        context: EnvironmentContext::of(
            force_model,
            &solar.ephemeris,
            &solar.orientation,
            mass_model,
        ),
        held_dipole_body_a_m2: DVec3::ZERO,
    };
    let m0 = mass_model.total_mass_kg(state.propellant_mass_kg);
    let mut elapsed_s = 0.0_f64;
    let out = propagate_plant_until_step(
        state,
        start_ep,
        start_ep.advanced_seconds(max_duration_s),
        None,
        tols,
        mass_model,
        PropellantMode::FiniteVariableMass,
        rw_mode,
        force_model,
        &solar.ephemeris,
        &solar.orientation,
        &env_law,
        false,
        &mut |seg| {
            let t_seg = seg.start_epoch.advanced_seconds(seg.duration_s);
            let m_seg = mass_model.total_mass_kg(seg.end_state.propellant_mass_kg);
            if let Ok(w) = env_law.evaluate_stage_checked(0.0, t_seg, &seg.end_state) {
                let p_acc = vec_norm(w.main_thrust_body_n + w.env_force_body_n) / m_seg.max(1.0);
                *peak_accel = (*peak_accel).max(p_acc);
            }
            elapsed_s += seg.duration_s;
            stop_fn(seg)
        },
    )?;
    let m1 = mass_model.total_mass_kg(out.final_state.propellant_mass_kg);
    let dv = if thrust_active && m0 > m1 && m1 > 0.0 {
        exhaust_vel_m_s * libm::log(m0 / m1)
    } else {
        0.0
    };
    *epoch = start_ep.advanced_seconds(elapsed_s);
    *state = out.final_state;
    *exempt |= out.audit.mass_conservation_exempt;
    Ok(dv)
}
