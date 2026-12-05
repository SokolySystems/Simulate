//! Couples [`AtmosphereSample`], turbulent gusts, runway contamination, and airframe/propeller/
//! carburetor icing into a running [`JsbsimFdmBlock`].

use glam::DVec3;
use jsbsim::{Fdm, NodeId};
use sim_atmosphere::{AtmosphereSample, WeatherState};

use super::{METRES_PER_FOOT, fdm_error};
use crate::{BlockError, IcingEffects, JsbsimFdmBlock};

const KELVIN_TO_RANKINE: f64 = 1.8;
const PA_TO_PSF: f64 = 0.020_885_434_233_15;
const KG_M3_TO_SLUG_FT3: f64 = 0.001_940_320_331_979_7;
const KG_TO_LBS: f64 = 2.204_622_621_8;

/// Optional JSBSim weather, surface-friction, and icing nodes resolved once on model load.
#[derive(Debug, Clone, Copy)]
pub(super) struct WeatherNodes {
    override_temp_r: Option<NodeId>,
    override_pressure_psf: Option<NodeId>,
    override_density_slug_ft3: Option<NodeId>,
    p_sl_psf: Option<NodeId>,
    rh_pct: Option<NodeId>,
    gust_ned_fps: [Option<NodeId>; 3],
    turb_ned_fps: [Option<NodeId>; 3],
    turb_type: Option<NodeId>,
    static_friction: Option<NodeId>,
    rolling_friction: Option<NodeId>,
    alpha_max_rad: Option<NodeId>,
    pointmass_0_lbs: Option<NodeId>,
    pub(super) base_alpha_max_rad: Option<f64>,
    pub(super) base_pointmass_0_lbs: Option<f64>,
}

impl WeatherNodes {
    pub(super) fn resolve(fdm: &Fdm) -> Result<Self, BlockError> {
        let node = |path: &str| fdm.node(path).map_err(fdm_error);
        Ok(Self {
            override_temp_r: node("atmosphere/override/temperature")?,
            override_pressure_psf: node("atmosphere/override/pressure")?,
            override_density_slug_ft3: node("atmosphere/override/density")?,
            p_sl_psf: node("atmosphere/P-sl-psf")?,
            rh_pct: node("atmosphere/RH")?,
            gust_ned_fps: [
                node("atmosphere/gust-north-fps")?,
                node("atmosphere/gust-east-fps")?,
                node("atmosphere/gust-down-fps")?,
            ],
            turb_ned_fps: [
                node("atmosphere/turb-north-fps")?,
                node("atmosphere/turb-east-fps")?,
                node("atmosphere/turb-down-fps")?,
            ],
            turb_type: node("atmosphere/turb-type")?,
            static_friction: node("ground/static-friction-factor")?,
            rolling_friction: node("ground/rolling_friction-factor")?,
            alpha_max_rad: node("aero/alpha-max-rad")?,
            pointmass_0_lbs: node("inertia/pointmass-weight-lbs[0]")?,
            base_alpha_max_rad: None,
            base_pointmass_0_lbs: None,
        })
    }

    pub(super) fn capture_baselines(&mut self, fdm: &mut Fdm) -> Result<(), BlockError> {
        self.base_alpha_max_rad = match self.alpha_max_rad {
            Some(n) => Some(fdm.read_node(n).map_err(fdm_error)?),
            None => None,
        };
        self.base_pointmass_0_lbs = match self.pointmass_0_lbs {
            Some(n) => Some(fdm.read_node(n).map_err(fdm_error)?),
            None => None,
        };
        Ok(())
    }
}

impl JsbsimFdmBlock {
    /// Applies atmospheric thermodynamics, wind/gust/turbulence vectors, runway surface
    /// contamination friction, and structural/induction icing onto this JSBSim plant.
    ///
    /// When `sample.weather == WeatherState::CLEAR`, `icing.is_none()`, and
    /// `turb_ned_m_s == DVec3::ZERO`, standard atmosphere overrides are left untouched if
    /// not yet activated so calm ISA trim & benchmark runs remain bit-identical.
    pub fn apply_weather(
        &mut self,
        sample: &AtmosphereSample,
        turb_ned_m_s: DVec3,
        icing: &IcingEffects,
    ) -> Result<(), BlockError> {
        self.set_wind_ned_m_s(sample.wind_ned_m_s)?;
        let calm_clear = sample.weather == WeatherState::CLEAR
            && icing.is_none()
            && turb_ned_m_s.length_squared() <= 1.0e-12;
        if calm_clear && !self.latest.weather_override_active {
            self.latest.weather_power_scale = 1.0;
            return Ok(());
        }
        self.latest.weather_override_active = true;
        write_opt_vec(
            &mut self.fdm,
            self.nodes.weather.gust_ned_fps,
            sample.weather.gust_ned_m_s / METRES_PER_FOOT,
        )?;
        write_opt_vec(
            &mut self.fdm,
            self.nodes.weather.turb_ned_fps,
            turb_ned_m_s / METRES_PER_FOOT,
        )?;
        if turb_ned_m_s.length_squared() > 1.0e-12
            || sample.weather.gust_ned_m_s.length_squared() > 1.0e-12
        {
            write_opt(&mut self.fdm, self.nodes.weather.turb_type, 0.0)?;
        }
        write_thermo(&mut self.fdm, &self.nodes.weather, sample)?;
        write_ground_friction(&mut self.fdm, &self.nodes.weather, sample)?;
        write_icing(&mut self.fdm, &self.nodes.weather, icing)?;
        self.latest.weather_power_scale =
            (icing.prop_efficiency_scale * icing.carb_power_scale).clamp(0.15, 1.0);
        Ok(())
    }
}

fn write_thermo(
    fdm: &mut Fdm,
    nodes: &WeatherNodes,
    sample: &AtmosphereSample,
) -> Result<(), BlockError> {
    if sample.temperature_k.is_finite() && sample.temperature_k > 40.0 {
        write_opt(
            fdm,
            nodes.override_temp_r,
            sample.temperature_k * KELVIN_TO_RANKINE,
        )?;
    }
    if sample.pressure_pa.is_finite() && sample.pressure_pa > 1.0 {
        write_opt(
            fdm,
            nodes.override_pressure_psf,
            sample.pressure_pa * PA_TO_PSF,
        )?;
    }
    if sample.density_kg_m3.is_finite() && sample.density_kg_m3 > 1.0e-5 {
        write_opt(
            fdm,
            nodes.override_density_slug_ft3,
            sample.density_kg_m3 * KG_M3_TO_SLUG_FT3,
        )?;
    }
    let p_sl = sample.weather.sea_level_pressure_pa;
    if p_sl.is_finite() && p_sl > 100.0 {
        write_opt(fdm, nodes.p_sl_psf, p_sl * PA_TO_PSF)?;
    }
    let rh = (sample.weather.relative_humidity * 100.0).clamp(0.0, 100.0);
    if rh.is_finite() {
        write_opt(fdm, nodes.rh_pct, rh)?;
    }
    Ok(())
}

fn write_ground_friction(
    fdm: &mut Fdm,
    nodes: &WeatherNodes,
    sample: &AtmosphereSample,
) -> Result<(), BlockError> {
    let cond = sample.weather.runway_condition;
    write_opt(fdm, nodes.static_friction, cond.static_friction_factor())?;
    write_opt(fdm, nodes.rolling_friction, cond.rolling_friction_factor())?;
    Ok(())
}

fn write_icing(
    fdm: &mut Fdm,
    nodes: &WeatherNodes,
    icing: &IcingEffects,
) -> Result<(), BlockError> {
    if let (Some(node), Some(base)) = (nodes.alpha_max_rad, nodes.base_alpha_max_rad) {
        let scaled = (base * icing.stall_alpha_scale.clamp(0.55, 1.0)).max(0.05);
        fdm.write_node(node, scaled).map_err(fdm_error)?;
    }
    if let (Some(node), Some(base)) = (nodes.pointmass_0_lbs, nodes.base_pointmass_0_lbs) {
        let lbs = base + icing.wing_ice_mass_kg.max(0.0) * KG_TO_LBS;
        fdm.write_node(node, lbs).map_err(fdm_error)?;
    }
    Ok(())
}

fn write_opt(fdm: &mut Fdm, node: Option<NodeId>, value: f64) -> Result<(), BlockError> {
    if let Some(n) = node {
        fdm.write_node(n, value).map_err(fdm_error)?;
    }
    Ok(())
}

fn write_opt_vec(fdm: &mut Fdm, nodes: [Option<NodeId>; 3], v: DVec3) -> Result<(), BlockError> {
    for (n, val) in nodes.into_iter().zip(v.to_array()) {
        write_opt(fdm, n, val)?;
    }
    Ok(())
}
