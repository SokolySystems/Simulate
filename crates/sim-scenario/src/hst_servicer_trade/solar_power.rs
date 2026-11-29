//! Live Earth-eclipse, solar-incidence, $J_2$ $\beta$-angle worst-case seasonal
//! sweep, and photovoltaic + battery power budget solver built on
//! [`BuiltinSolarSystem2026_2028`] and [`SolarFluxModel`].

use core::f64::consts::TAU;

use glam::DVec3;
use sim_geo::BodyEllipsoid;
use sim_hst::{
    HST_GP_INCLINATION_DEG, HST_GP_RAAN_DEG, HST_MASS_KG, hst_gp_epoch, hst_initial_plant_state,
    hst_orbit_summary,
};
use sim_orbital::{
    BuiltinSolarSystem2026_2028, DerivativeOrder, EphemerisCatalog, ForceModel, GravityError,
    NaifId, STANDARD_GRAVITY_G0_M_S2, TdbEpoch,
};
use sim_spacetime::SolarFluxModel;

use crate::ScenarioError;

use super::{
    cots::{CotsEngineSpec, cots_engine_catalog},
    spec::{EclipseThrustPolicy, ParametricServicerSpec},
};

const EARTH_MU_M3_S2: f64 = BodyEllipsoid::WGS84.mu_m3_s2;
const EARTH_EQ_RADIUS_M: f64 = BodyEllipsoid::WGS84.semi_major_m;
const EARTH_J2: f64 = 1.082_626_68e-3;
const SECONDS_PER_DAY: f64 = 86_400.0;
const J2_BETA_WINDOW_DAYS: u32 = 55;
const ORBIT_SAMPLES: u32 = 72;

const CELL_EFFICIENCY: f64 = 0.295;
const PACKING_FACTOR: f64 = 0.88;
const EOL_THERMAL_FACTOR: f64 = 0.85;
const HST_AFT_SHADOW_FACTOR: f64 = 0.92;
const PV_CHAIN_EFFICIENCY: f64 =
    CELL_EFFICIENCY * PACKING_FACTOR * EOL_THERMAL_FACTOR * HST_AFT_SHADOW_FACTOR;

const BUS_HOUSEKEEPING_W: f64 = 180.0;
const PPU_EFFICIENCY: f64 = 0.91;
const BATTERY_ROUNDTRIP_EFF: f64 = 0.85;
const BATTERY_MAX_DOD: f64 = 0.30;

/// End-of-life and post-reboost mission strategy for the `HST` servicer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MissionProfileMode {
    /// Coupled `468.5 -> target` reboost, undock, then `~155 m/s` solo servicer self-deorbit.
    DetachAndSelfDeorbit,
    /// Coupled reboost + stay attached for multi-year coupled drag makeup / attitude support (`+100 m/s @ 5 yr`).
    StayAttachedStationKeep,
    /// Coupled reboost + multi-year support (`+40 m/s @ 5 yr`) + `158 m/s` targeted ocean splashdown of the mated stack (`>= 120 N`).
    StayAttachedWithControlledDeorbit,
}

impl MissionProfileMode {
    /// Short ASCII label for tables and summaries.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DetachAndSelfDeorbit => "Detach+Deorbit",
            Self::StayAttachedStationKeep => "Stay+Keep",
            Self::StayAttachedWithControlledDeorbit => "Stay+CtrlDeorbit",
        }
    }

    /// Coupled post-reboost station-keeping $\Delta v$ (`m/s`) over `post_reboost_years`.
    #[must_use]
    pub fn station_keeping_dv_m_s(self, post_reboost_years: f64) -> f64 {
        let yrs = post_reboost_years.max(0.0);
        match self {
            Self::DetachAndSelfDeorbit => 0.0,
            Self::StayAttachedStationKeep => 100.0 * (yrs / 5.0),
            Self::StayAttachedWithControlledDeorbit => 40.0 * (yrs / 5.0),
        }
    }

    /// Returns `(is_coupled_stack_burn, disposal_dv_m_s)` for end-of-life disposal.
    #[must_use]
    pub fn controlled_deorbit_spec(self, solo_disposal_dv_m_s: f64) -> (bool, f64) {
        match self {
            Self::DetachAndSelfDeorbit => (false, solo_disposal_dv_m_s.max(0.0)),
            Self::StayAttachedStationKeep => (false, 0.0),
            Self::StayAttachedWithControlledDeorbit => (true, 158.0),
        }
    }
}

/// Solar array articulation / sun-pointing architecture on the mated servicer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SolarArrayPointing {
    /// Two-axis sun-tracking gimbal (`cos_eff = 1.0` whenever sunlit).
    TwoAxisSunTracking,
    /// Single-axis roll about the prograde thrust vector (`cos_eff = sqrt(1 - (v_hat . s_hat)^2)`).
    SingleAxisBodyRoll,
    /// Fixed zenith-facing array (`cos_eff = max(0, r_hat . s_hat)`).
    BodyFixed,
}

impl SolarArrayPointing {
    /// Short ASCII label for trade tables.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TwoAxisSunTracking => "2-Axis",
            Self::SingleAxisBodyRoll => "1-AxisRoll",
            Self::BodyFixed => "BodyFixed",
        }
    }
}

/// Coupled orbital photovoltaic, eclipse, and battery sizing budget across nominal
/// and worst-case $J_2$ $\beta$-angle seasons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolarPowerBudget {
    /// Visible sunlit fraction over 1 orbit at nominal `HST` GP epoch.
    pub nominal_sunlit_frac: f64,
    /// Solar $\beta$-angle at nominal `HST` GP epoch (`deg`).
    pub nominal_beta_deg: f64,
    /// Minimum sunlit fraction across the 55-day $J_2$ RAAN-precession cycle.
    pub worst_case_sunlit_frac: f64,
    /// Solar $\beta$-angle at the worst-case eclipse epoch (`deg`, near `0 deg`).
    pub worst_beta_deg: f64,
    /// Orbit-averaged sunlit cosine incidence factor (`cos_eff`) under array pointing.
    pub effective_cosine_factor: f64,
    /// Orbit-averaged PV electrical power output at nominal epoch (`W`).
    pub orbit_avg_array_power_w: f64,
    /// Orbit-averaged PV electrical power output at worst-case $\beta$ (`W`).
    pub worst_orbit_avg_array_power_w: f64,
    /// Minimum PV area required to sustain bus + full nominal EP thruster power (`m^2`).
    pub min_required_pv_area_m2: f64,
    /// Actual fraction (`<= 1.0`) of nominal EP thrust duty sustainable by declared PV area.
    pub pv_throttle_scale: f64,
    /// Achievable EP thrust throttle (`[0.0, 1.0]`) during sunlit arc.
    pub sunlit_thrust_throttle: f64,
    /// Achievable EP thrust duty (`[0.0, 1.0]`) during orbital eclipse.
    pub eclipse_thrust_duty: f64,
    /// Required battery capacity at 30% depth-of-discharge (`Wh`).
    pub required_battery_wh: f64,
}

struct OrbitSolarSample {
    sunlit_frac: f64,
    beta_deg: f64,
    avg_specific_w_m2: f64,
    avg_cos_eff: f64,
}

/// Evaluates nominal and worst-case $J_2$ $\beta$-angle PV power generation, eclipse
/// duty, minimum required PV area, battery capacity, and thrust throttling.
pub fn evaluate_solar_power_budget(
    spec: &ParametricServicerSpec,
    target_altitude_m: f64,
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
) -> Result<SolarPowerBudget, ScenarioError> {
    let t0 = hst_gp_epoch()?;
    let init_orb = hst_orbit_summary(&hst_initial_plant_state());
    let ref_alt_m = init_orb.mean_altitude_m.min(target_altitude_m);
    let a_m = EARTH_EQ_RADIUS_M + ref_alt_m;
    let inc_rad = HST_GP_INCLINATION_DEG.to_radians();
    let raan0_rad = HST_GP_RAAN_DEG.to_radians();
    let sunlight = force_model.body_catalog().solar_flux_model();

    let nom_sample = sample_orbit_solar(
        sunlight,
        &solar.ephemeris,
        t0,
        a_m,
        inc_rad,
        raan0_rad,
        spec.array_pointing,
    )?;
    let (worst_epoch, worst_raan_rad) =
        find_worst_beta_epoch(sunlight, &solar.ephemeris, t0, a_m, inc_rad, raan0_rad)?;
    let worst_sample = sample_orbit_solar(
        sunlight,
        &solar.ephemeris,
        worst_epoch,
        a_m,
        inc_rad,
        worst_raan_rad,
        spec.array_pointing,
    )?;

    Ok(assemble_power_budget(spec, a_m, &nom_sample, &worst_sample))
}

fn assemble_power_budget(
    spec: &ParametricServicerSpec,
    a_m: f64,
    nom: &OrbitSolarSample,
    worst: &OrbitSolarSample,
) -> SolarPowerBudget {
    let f_sun = worst.sunlit_frac.clamp(1.0e-4, 1.0);
    let f_ecl = (1.0 - f_sun).max(0.0);
    let p_bus_pv_avg = BUS_HOUSEKEEPING_W * (f_sun + f_ecl / BATTERY_ROUNDTRIP_EFF);
    let p_ep_bus_w = if spec.propulsion_kind.uses_electric_primary() {
        (spec.electric_power_kw * 1_000.0) / PPU_EFFICIENCY
    } else {
        0.0
    };
    let d_ecl_target = match spec.eclipse_policy {
        EclipseThrustPolicy::SunlitOnly | EclipseThrustPolicy::Continuous => 0.0,
        EclipseThrustPolicy::BatteryBuffered {
            max_eclipse_duty_frac,
        } => max_eclipse_duty_frac.clamp(0.0, 1.0),
    };
    let p_ep_pv_req = p_ep_bus_w * (f_sun + (d_ecl_target * f_ecl) / BATTERY_ROUNDTRIP_EFF);
    let total_pv_req = p_bus_pv_avg + p_ep_pv_req;
    let min_required_pv_area_m2 = total_pv_req / worst.avg_specific_w_m2.max(1.0e-6);

    let orbit_avg_array_power_w = spec.solar_array_area_m2 * nom.avg_specific_w_m2;
    let worst_orbit_avg_array_power_w = spec.solar_array_area_m2 * worst.avg_specific_w_m2;
    let (pv_throttle_scale, sunlit_thrust_throttle, eclipse_thrust_duty) = compute_ep_throttles(
        spec.eclipse_policy,
        p_ep_bus_w,
        d_ecl_target,
        f_sun,
        f_ecl,
        (worst_orbit_avg_array_power_w - p_bus_pv_avg).max(0.0),
    );

    let period_h = (TAU * libm::sqrt((a_m * a_m * a_m) / EARTH_MU_M3_S2)) / 3_600.0;
    let t_ecl_h = f_ecl * period_h;
    let eclipse_load_w = BUS_HOUSEKEEPING_W + eclipse_thrust_duty * p_ep_bus_w;
    let required_battery_wh = (eclipse_load_w * t_ecl_h) / BATTERY_MAX_DOD;

    SolarPowerBudget {
        nominal_sunlit_frac: nom.sunlit_frac,
        nominal_beta_deg: nom.beta_deg,
        worst_case_sunlit_frac: worst.sunlit_frac,
        worst_beta_deg: worst.beta_deg,
        effective_cosine_factor: worst.avg_cos_eff,
        orbit_avg_array_power_w,
        worst_orbit_avg_array_power_w,
        min_required_pv_area_m2,
        pv_throttle_scale,
        sunlit_thrust_throttle,
        eclipse_thrust_duty,
        required_battery_wh,
    }
}

fn compute_ep_throttles(
    policy: EclipseThrustPolicy,
    p_ep_bus_w: f64,
    d_ecl_target: f64,
    f_sun: f64,
    f_ecl: f64,
    avail_for_ep_avg: f64,
) -> (f64, f64, f64) {
    if p_ep_bus_w <= 0.0 || matches!(policy, EclipseThrustPolicy::Continuous) {
        let ecl = if matches!(policy, EclipseThrustPolicy::Continuous) {
            1.0
        } else {
            0.0
        };
        return (1.0, 1.0, ecl);
    }
    let sunlit_req_avg = p_ep_bus_w * f_sun;
    let sunlit_throttle = (avail_for_ep_avg / sunlit_req_avg.max(1.0e-6)).clamp(0.0, 1.0);
    let rem_pv = (avail_for_ep_avg - sunlit_req_avg * sunlit_throttle).max(0.0);
    let eclipse_duty = if f_ecl > 1.0e-6 && d_ecl_target > 0.0 {
        ((rem_pv * BATTERY_ROUNDTRIP_EFF) / (p_ep_bus_w * f_ecl)).clamp(0.0, d_ecl_target)
    } else {
        0.0
    };
    let target_duty = f_sun + d_ecl_target * f_ecl;
    let achieved_duty = f_sun * sunlit_throttle + eclipse_duty * f_ecl;
    let scale = (achieved_duty / target_duty.max(1.0e-6)).clamp(0.0, 1.0);
    (scale, sunlit_throttle, eclipse_duty)
}

fn find_worst_beta_epoch(
    sunlight: &SolarFluxModel,
    ephemeris: &dyn EphemerisCatalog,
    t0: TdbEpoch,
    a_m: f64,
    inc_rad: f64,
    raan0_rad: f64,
) -> Result<(TdbEpoch, f64), GravityError> {
    let n_rad_s = libm::sqrt(EARTH_MU_M3_S2 / (a_m * a_m * a_m));
    let raan_dot =
        -1.5 * EARTH_J2 * (EARTH_EQ_RADIUS_M / a_m).powi(2) * n_rad_s * libm::cos(inc_rad);

    let mut best_day_step = 0_u32;
    let mut min_abs_beta = f64::INFINITY;
    for step in 0..=(J2_BETA_WINDOW_DAYS * 4) {
        let dt_s = (f64::from(step) * 0.25) * SECONDS_PER_DAY;
        let epoch = t0.advanced_seconds(dt_s);
        let raan = raan0_rad + raan_dot * dt_s;
        let beta = orbit_beta_deg(sunlight, ephemeris, epoch, inc_rad, raan)?;
        if beta.abs() < min_abs_beta {
            min_abs_beta = beta.abs();
            best_day_step = step;
        }
    }
    let best_dt_s = (f64::from(best_day_step) * 0.25) * SECONDS_PER_DAY;
    Ok((
        t0.advanced_seconds(best_dt_s),
        raan0_rad + raan_dot * best_dt_s,
    ))
}

fn orbit_beta_deg(
    sunlight: &SolarFluxModel,
    ephemeris: &dyn EphemerisCatalog,
    epoch: TdbEpoch,
    inc_rad: f64,
    raan_rad: f64,
) -> Result<f64, GravityError> {
    let earth_ssb = ephemeris
        .geometric_state_icrf(NaifId::EARTH, NaifId::SSB, epoch, DerivativeOrder::Position)?
        .pos_m;
    let flux = sunlight.sample(earth_ssb, epoch, ephemeris)?;
    let (so, co) = libm::sincos(raan_rad);
    let (si, ci) = libm::sincos(inc_rad);
    let h_hat = DVec3::new(so * si, -co * si, ci);
    let sin_beta = h_hat.dot(flux.to_sun_icrf).clamp(-1.0, 1.0);
    Ok(libm::asin(sin_beta).to_degrees())
}

fn sample_orbit_solar(
    sunlight: &SolarFluxModel,
    ephemeris: &dyn EphemerisCatalog,
    epoch: TdbEpoch,
    a_m: f64,
    inc_rad: f64,
    raan_rad: f64,
    pointing: SolarArrayPointing,
) -> Result<OrbitSolarSample, GravityError> {
    let earth_ssb = ephemeris
        .geometric_state_icrf(NaifId::EARTH, NaifId::SSB, epoch, DerivativeOrder::Position)?
        .pos_m;
    let (so, co) = libm::sincos(raan_rad);
    let (si, ci) = libm::sincos(inc_rad);
    let n_hat = DVec3::new(co, so, 0.0);
    let q_hat = DVec3::new(-so * ci, co * ci, si);
    let h_hat = DVec3::new(so * si, -co * si, ci);
    let center_flux = sunlight.sample(earth_ssb, epoch, ephemeris)?;
    let beta_deg = libm::asin(h_hat.dot(center_flux.to_sun_icrf).clamp(-1.0, 1.0)).to_degrees();

    let mut lit_sum = 0.0_f64;
    let mut spec_w_sum = 0.0_f64;
    let mut cos_lit_sum = 0.0_f64;
    let denom = f64::from(ORBIT_SAMPLES);
    for k in 0..ORBIT_SAMPLES {
        let u = (f64::from(k) * TAU) / denom;
        let (su, cu) = libm::sincos(u);
        let r_hat = cu * n_hat + su * q_hat;
        let v_hat = -su * n_hat + cu * q_hat;
        let sample = sunlight.sample(earth_ssb + a_m * r_hat, epoch, ephemeris)?;
        let cos_eff = match pointing {
            SolarArrayPointing::TwoAxisSunTracking => 1.0,
            SolarArrayPointing::SingleAxisBodyRoll => {
                let dv = v_hat.dot(sample.to_sun_icrf);
                libm::sqrt((1.0 - dv * dv).max(0.0))
            }
            SolarArrayPointing::BodyFixed => r_hat.dot(sample.to_sun_icrf).max(0.0),
        };
        lit_sum += sample.lit_fraction;
        spec_w_sum += sample.irradiance_w_m2() * cos_eff * PV_CHAIN_EFFICIENCY;
        cos_lit_sum += sample.lit_fraction * cos_eff;
    }

    Ok(OrbitSolarSample {
        sunlit_frac: lit_sum / denom,
        beta_deg,
        avg_specific_w_m2: spec_w_sum / denom,
        avg_cos_eff: cos_lit_sum / lit_sum.max(1.0e-6),
    })
}

/// Builds a sized fleet of all 17 COTS engines tailored to `mode` with 8% propellant
/// margin and worst-case PV array sizing.
#[must_use]
pub fn cots_rideshare_candidates(mode: MissionProfileMode) -> Vec<ParametricServicerSpec> {
    cots_engine_catalog()
        .iter()
        .map(|eng| size_cots_candidate(eng, mode))
        .collect()
}

pub(super) fn size_cots_candidate(
    engine: &CotsEngineSpec,
    mode: MissionProfileMode,
) -> ParametricServicerSpec {
    let pv_area = if engine.propulsion_kind.uses_electric_primary() {
        let p_bus_ep = (engine.ep_input_power_kw * 1_000.0) / 0.91;
        (((180.0 * 1.15 + p_bus_ep * 0.63) / 172.0) * 1.12).max(4.2)
    } else {
        2.0
    };
    let policy = if engine.propulsion_kind.uses_electric_primary() {
        EclipseThrustPolicy::SunlitOnly
    } else {
        EclipseThrustPolicy::Continuous
    };
    let (mut pri_kg, mut kick_kg) = (40.0_f64, 0.0_f64);
    for _ in 0..4_u32 {
        let trial = ParametricServicerSpec::from_cots(
            engine,
            pri_kg,
            kick_kg,
            pv_area,
            SolarArrayPointing::TwoAxisSunTracking,
            policy,
            0.25,
        );
        let (p_req, k_req) = estimate_cots_prop_needs(&trial, engine, mode);
        pri_kg = (p_req * 1.08).max(10.0);
        kick_kg = if engine.secondary_kick.is_some() {
            (k_req * 1.08).max(10.0)
        } else {
            0.0
        };
    }
    ParametricServicerSpec::from_cots(
        engine,
        pri_kg,
        kick_kg,
        pv_area,
        SolarArrayPointing::TwoAxisSunTracking,
        policy,
        0.25,
    )
}

fn estimate_cots_prop_needs(
    spec: &ParametricServicerSpec,
    engine: &CotsEngineSpec,
    mode: MissionProfileMode,
) -> (f64, f64) {
    let dry = spec.total_dry_mass_kg();
    let v_e_pri = engine.isp_s * STANDARD_GRAVITY_G0_M_S2;
    let coupled_dv = 76.0 + mode.station_keeping_dv_m_s(5.0);
    let (coupled_deorbit, disp_dv) = mode.controlled_deorbit_spec(155.0);
    let v_e_kick = engine
        .secondary_kick
        .map_or(v_e_pri, |k| k.isp_s * STANDARD_GRAVITY_G0_M_S2);
    let m_serv_pre_disp = if disp_dv <= 0.0 {
        dry
    } else if coupled_deorbit {
        (HST_MASS_KG + dry) * libm::exp(disp_dv / v_e_kick) - HST_MASS_KG
    } else {
        dry * libm::exp(disp_dv / v_e_kick)
    };
    let disp_prop = m_serv_pre_disp - dry;
    let m_stack_mate = (HST_MASS_KG + m_serv_pre_disp) * libm::exp(coupled_dv / v_e_pri);
    let coupled_prop = m_stack_mate - (HST_MASS_KG + m_serv_pre_disp);
    let m_serv_mate = m_stack_mate - HST_MASS_KG;
    let rdv_prop = m_serv_mate * (libm::exp(95.0 / v_e_kick) - 1.0);
    if engine.secondary_kick.is_some() {
        (coupled_prop, rdv_prop + disp_prop)
    } else {
        (rdv_prop + coupled_prop + disp_prop, 0.0)
    }
}
