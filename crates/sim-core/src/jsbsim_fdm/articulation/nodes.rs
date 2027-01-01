//! JSBSim property nodes an airframe's articulation is sampled from.

use std::f64::consts::TAU;

use jsbsim::{Fdm, NodeId};

use super::channels::MotionChannelNodes;
use super::cockpit::CockpitCommandNodes;
use super::{
    DEFAULT_MAX_FLAP_DEG, KILOGRAMS_PER_POUND, MAIN_WHEEL_RADIUS_FT, METRES_PER_FOOT,
    NEWTONS_PER_POUND_FORCE, NOSE_WHEEL_RADIUS_FT, piston_mount_vibration,
};
use crate::airframe::articulation::beacon_pulse;
use crate::airframe::{AirframeLights, DEFAULT_BLADE_ANGLE_DEG, PropellerShaft};
use crate::instrument_panel::{
    AVGAS_LB_PER_GAL, EngineGauges, EngineReadout, FUEL_TANKS, MAX_ENGINES,
};
use crate::jsbsim_fdm::fdm_error;
use crate::{AirframeArticulation, BlockError, SystemControls};

#[derive(Debug, Clone, Copy)]
struct PropShaftNodes {
    rpm: Option<NodeId>,
    sense: Option<NodeId>,
    blade_angle_deg: Option<NodeId>,
    thrust_lbs: Option<NodeId>,
}

impl PropShaftNodes {
    fn resolve(fdm: &Fdm, engine: usize) -> Result<Self, BlockError> {
        let opt = |quantity: &str| {
            fdm.node(&format!("propulsion/engine[{engine}]/{quantity}"))
                .map_err(fdm_error)
        };
        Ok(Self {
            rpm: opt("propeller-rpm")?,
            sense: opt("propeller-sense")?,
            blade_angle_deg: opt("blade-angle")?,
            thrust_lbs: opt("thrust-lbs")?,
        })
    }

    fn sample(
        &self,
        rd: &mut impl FnMut(Option<NodeId>, f64) -> Result<f64, BlockError>,
        prev_phase: f64,
        fallback_rpm: f64,
        fallback_sense: f64,
        fallback_blade_deg: f64,
        step_dt: f64,
    ) -> Result<PropellerShaft, BlockError> {
        let rpm = rd(self.rpm, fallback_rpm)?;
        let sense = if rd(self.sense, fallback_sense)? < 0.0 {
            -1.0
        } else {
            1.0
        };
        let blade_angle_deg = rd(self.blade_angle_deg, fallback_blade_deg)?.max(16.0);
        let phase_rad = (prev_phase + sense * (rpm * TAU / 60.0) * step_dt).rem_euclid(TAU);
        Ok(PropellerShaft {
            rpm,
            sense,
            blade_angle_deg,
            phase_rad,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub(in crate::jsbsim_fdm) struct ArticulationNodes {
    engine_running: Option<NodeId>,
    starter_cmd: Option<NodeId>,
    dc_master: Option<NodeId>,
    engine_rpm: Option<NodeId>,
    shafts: [PropShaftNodes; MAX_ENGINES],
    gauges: [EngineGaugeNodes; MAX_ENGINES],
    fuel_tanks_lbs: [Option<NodeId>; FUEL_TANKS],
    fuel_lb_per_gal: Option<NodeId>,
    flap_pos_deg: Option<NodeId>,
    flap_pos_norm: Option<NodeId>,
    left_aileron_rad: Option<NodeId>,
    right_aileron_rad: Option<NodeId>,
    elevator_rad: Option<NodeId>,
    rudder_rad: Option<NodeId>,
    steer_deg: Option<NodeId>,
    weight_lbs: Option<NodeId>,
    gear_pos_norm: Option<NodeId>,
    gear_wow: [Option<NodeId>; 3],
    gear_comp_ft: [Option<NodeId>; 3],
    wheel_speed_fps: [Option<NodeId>; 3],
    cockpit: CockpitCommandNodes,
    channels: MotionChannelNodes,
}

impl ArticulationNodes {
    pub(in crate::jsbsim_fdm) fn resolve(fdm: &Fdm) -> Result<Self, BlockError> {
        let opt = |path: &str| fdm.node(path).map_err(fdm_error);
        let tri = |a: &str, b: &str, c: &str| -> Result<[Option<NodeId>; 3], BlockError> {
            Ok([opt(a)?, opt(b)?, opt(c)?])
        };
        Ok(Self {
            engine_running: opt("propulsion/engine[0]/set-running")?,
            // The piston engine's starter-norm is a torque gain, even at rest.
            starter_cmd: opt("propulsion/starter_cmd")?,
            dc_master: opt("systems/dc-master")?,
            engine_rpm: opt("propulsion/engine[0]/engine-rpm")?,
            shafts: [
                PropShaftNodes::resolve(fdm, 0)?,
                PropShaftNodes::resolve(fdm, 1)?,
                PropShaftNodes::resolve(fdm, 2)?,
                PropShaftNodes::resolve(fdm, 3)?,
            ],
            gauges: [
                EngineGaugeNodes::resolve(fdm, 0)?,
                EngineGaugeNodes::resolve(fdm, 1)?,
                EngineGaugeNodes::resolve(fdm, 2)?,
                EngineGaugeNodes::resolve(fdm, 3)?,
            ],
            fuel_tanks_lbs: [
                opt("propulsion/tank[0]/contents-lbs")?,
                opt("propulsion/tank[1]/contents-lbs")?,
                opt("propulsion/tank[2]/contents-lbs")?,
                opt("propulsion/tank[3]/contents-lbs")?,
                opt("propulsion/tank[4]/contents-lbs")?,
            ],
            fuel_lb_per_gal: opt("propulsion/tank[0]/density-lbs_per_gal")?,
            flap_pos_deg: opt("fcs/flap-pos-deg")?,
            flap_pos_norm: opt("fcs/flap-pos-norm")?,
            left_aileron_rad: opt("fcs/left-aileron-pos-rad")?,
            right_aileron_rad: opt("fcs/right-aileron-pos-rad")?,
            elevator_rad: opt("fcs/elevator-pos-rad")?,
            rudder_rad: opt("fcs/rudder-pos-rad")?,
            steer_deg: opt("fcs/steer-pos-deg")?,
            weight_lbs: opt("inertia/weight-lbs")?,
            gear_pos_norm: opt("gear/gear-pos-norm")?,
            gear_wow: tri("gear/unit[0]/WOW", "gear/unit[1]/WOW", "gear/unit[2]/WOW")?,
            gear_comp_ft: tri(
                "gear/unit[0]/compression-ft",
                "gear/unit[1]/compression-ft",
                "gear/unit[2]/compression-ft",
            )?,
            wheel_speed_fps: tri(
                "gear/unit[0]/wheel-speed-fps",
                "gear/unit[1]/wheel-speed-fps",
                "gear/unit[2]/wheel-speed-fps",
            )?,
            cockpit: CockpitCommandNodes::resolve(fdm)?,
            channels: MotionChannelNodes::resolve(fdm)?,
        })
    }

    pub(in crate::jsbsim_fdm) fn gear_unit_nodes(&self) -> [Option<NodeId>; 3] {
        self.channels.gear_unit_nodes()
    }

    pub(in crate::jsbsim_fdm) fn sample(
        &self,
        fdm: &mut Fdm,
        prev: &AirframeArticulation,
        controls: SystemControls,
        dt_s: f64,
        gear_legs_held: bool,
    ) -> Result<AirframeArticulation, BlockError> {
        let step_dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s
        } else {
            0.0
        };
        let mut out = self.sample_surfaces_and_gear(fdm, prev, step_dt)?;
        out.cockpit = self.cockpit.read(fdm, controls)?;
        let mut rd = |n: Option<NodeId>, fallback: f64| -> Result<f64, BlockError> {
            n.map_or(Ok(fallback), |id| fdm.read_node(id).map_err(fdm_error))
        };
        let (running, starter) = (
            rd(self.engine_running, 0.0)? != 0.0,
            rd(self.starter_cmd, 0.0)? > 0.5,
        );
        let [s0, s1, s2, s3] = self.sample_shafts(&mut rd, prev, step_dt)?;
        let eng_rpm = rd(self.engine_rpm, s0.rpm)?;
        let powered = rd(self.dc_master, f64::from(u8::from(running || starter)))? > 0.5;
        let beacon_phase = (prev.lights.beacon_phase_rad + 1.2 * TAU * step_dt).rem_euclid(TAU);
        out.engine_running = running;
        out.starter_engaged = starter;
        out.engine_rpm = eng_rpm;
        out.propeller_rpm = s0.rpm;
        out.propeller_sense = s0.sense;
        out.propeller_blade_angle_deg = s0.blade_angle_deg;
        out.propeller_phase_rad = s0.phase_rad;
        out.propeller_right = s1;
        out.propeller_extra = [s2, s3];
        let [f0, f1] = controls.prop_feather;
        let [f2, f3] = controls.prop_feather_extra;
        out.propeller_feathered = [
            f0 && s0.blade_angle_deg >= 86.9,
            f1 && s1.blade_angle_deg >= 86.9,
        ];
        out.propeller_feathered_extra = [
            f2 && s2.blade_angle_deg >= 86.9,
            f3 && s3.blade_angle_deg >= 86.9,
        ];
        out.coolant_flap_norm = controls.coolant_flap_norm;
        out.oil_shutter_norm = controls.oil_shutter_norm;
        out.trim_tab_rad = controls.trim_norm.map(|t| t * 0.28);
        self.sample_engine_readouts(&mut rd, &mut out, eng_rpm)?;
        self.channels
            .sample(fdm, prev, &mut out, step_dt, gear_legs_held)?;
        let is_turboprop = self.gauges.first().is_some_and(|g| g.itt_deg_c.is_some());
        out.engine_vibration_rad = if is_turboprop {
            [0.0; 3]
        } else {
            piston_mount_vibration(eng_rpm, s0.phase_rad, running || starter)
        };
        out.lights = AirframeLights {
            beacon_phase_rad: beacon_phase,
            beacon_flash_norm: beacon_pulse(beacon_phase, powered),
            landing_light_norm: if controls.landing_light && powered {
                out.gear_pos_norm.clamp(0.0, 1.0)
            } else {
                0.0
            },
        };
        Ok(out)
    }

    /// Samples up to four propeller shafts (RPM, sense, blade angle, and integrated phase).
    fn sample_shafts(
        &self,
        rd: &mut impl FnMut(Option<NodeId>, f64) -> Result<f64, BlockError>,
        prev: &AirframeArticulation,
        step_dt: f64,
    ) -> Result<[PropellerShaft; 4], BlockError> {
        let [sh0, sh1, sh2, sh3] = &self.shafts;
        let [prev2, prev3] = prev.propeller_extra;
        let s0 = sh0.sample(
            rd,
            prev.propeller_phase_rad,
            0.0,
            1.0,
            DEFAULT_BLADE_ANGLE_DEG,
            step_dt,
        )?;
        let s1 = sh1.sample(
            rd,
            prev.propeller_right.phase_rad,
            s0.rpm,
            -1.0,
            s0.blade_angle_deg,
            step_dt,
        )?;
        let s2 = sh2.sample(
            rd,
            prev2.phase_rad,
            0.0,
            1.0,
            DEFAULT_BLADE_ANGLE_DEG,
            step_dt,
        )?;
        let s3 = sh3.sample(
            rd,
            prev3.phase_rad,
            0.0,
            1.0,
            DEFAULT_BLADE_ANGLE_DEG,
            step_dt,
        )?;
        Ok([s0, s1, s2, s3])
    }

    /// Thrust, fuel flow, temperatures, pressures and up to four engines' gauges.
    fn sample_engine_readouts(
        &self,
        rd: &mut impl FnMut(Option<NodeId>, f64) -> Result<f64, BlockError>,
        out: &mut AirframeArticulation,
        eng_rpm: f64,
    ) -> Result<(), BlockError> {
        let mut total_thrust_lbs = 0.0;
        for shaft in &self.shafts {
            total_thrust_lbs += rd(shaft.thrust_lbs, 0.0)?;
        }
        out.propeller_thrust_n = total_thrust_lbs * NEWTONS_PER_POUND_FORCE;
        let [g0, g1, g2, g3] = &self.gauges;
        let first = g0.read(
            rd,
            EngineReadout {
                rpm: eng_rpm,
                ..EngineReadout::default()
            },
        )?;
        // A single engine's second gauges mirror the first, burning no fuel.
        let second = if g1.running.is_some() {
            g1.read(rd, EngineReadout::default())?
        } else {
            EngineReadout {
                fuel_flow_gph: 0.0,
                sources: Default::default(),
                ..first
            }
        };
        let third = g2.read(rd, EngineReadout::default())?;
        let fourth = g3.read(rd, EngineReadout::default())?;
        let mut fuel_tanks_lbs = [None; FUEL_TANKS];
        for (slot, node) in fuel_tanks_lbs.iter_mut().zip(self.fuel_tanks_lbs) {
            if node.is_some() {
                *slot = Some(rd(node, 0.0)?);
            }
        }
        let engine_count = self
            .gauges
            .iter()
            .filter(|g| g.running.is_some())
            .count()
            .max(1);
        out.gauges = EngineGauges {
            engines: [first, second, third, fourth],
            engine_count,
            fuel_tanks_lbs,
            fuel_lb_per_gal: rd(self.fuel_lb_per_gal, AVGAS_LB_PER_GAL)?,
        };
        out.gross_mass_kg = rd(self.weight_lbs, 0.0)?.max(0.0) * KILOGRAMS_PER_POUND;
        Ok(())
    }

    fn sample_surfaces_and_gear(
        &self,
        fdm: &mut Fdm,
        prev: &AirframeArticulation,
        dt_s: f64,
    ) -> Result<AirframeArticulation, BlockError> {
        let mut rd = |n: Option<NodeId>| -> Result<f64, BlockError> {
            n.map_or(Ok(0.0), |id| fdm.read_node(id).map_err(fdm_error))
        };
        let (flap_deg_raw, flap_norm) = (rd(self.flap_pos_deg)?, rd(self.flap_pos_norm)?);
        let flap_deg = if flap_deg_raw.abs() > 1e-4 {
            flap_deg_raw
        } else {
            flap_norm * DEFAULT_MAX_FLAP_DEG
        };
        let (left_ail, right_raw) = (rd(self.left_aileron_rad)?, rd(self.right_aileron_rad)?);
        let right_ail = if self.right_aileron_rad.is_some() && right_raw.abs() > 1e-6 {
            right_raw
        } else {
            -left_ail
        };
        let (elev, rud) = (rd(self.elevator_rad)?, rd(self.rudder_rad)?);
        let [w0, w1, w2] = self.gear_wow;
        let wow = [rd(w0)? != 0.0, rd(w1)? != 0.0, rd(w2)? != 0.0];
        let gear_pos_norm = match self.gear_pos_norm {
            Some(id) if !wow.into_iter().any(|w| w) => rd(Some(id))?.clamp(0.0, 1.0),
            _ => 1.0,
        };
        let [c0, c1, c2] = self.gear_comp_ft;
        let comp_m =
            [c0, c1, c2].map(|c| (rd(c).unwrap_or(0.0) * METRES_PER_FOOT).clamp(0.0, 0.35));
        let [s0, s1, s2] = self.wheel_speed_fps;
        let [p0, p1, p2] = prev.wheel_phase_rad;
        let wheel_phase = [
            (p0 + (rd(s0)? / NOSE_WHEEL_RADIUS_FT) * dt_s).rem_euclid(TAU),
            (p1 + (rd(s1)? / MAIN_WHEEL_RADIUS_FT) * dt_s).rem_euclid(TAU),
            (p2 + (rd(s2)? / MAIN_WHEEL_RADIUS_FT) * dt_s).rem_euclid(TAU),
        ];
        let steer_rad = match (self.steer_deg, wow[0]) {
            (Some(st), _) => rd(Some(st))?.to_radians(),
            (None, true) => 0.35 * rud,
            (None, false) => 0.0,
        };
        Ok(AirframeArticulation {
            flap_deg,
            left_aileron_rad: left_ail,
            right_aileron_rad: right_ail,
            elevator_rad: elev,
            rudder_rad: rud,
            nosewheel_steer_rad: steer_rad,
            gear_wow: wow,
            gear_pos_norm,
            gear_compression_m: comp_m,
            wheel_phase_rad: wheel_phase,
            ..AirframeArticulation::default()
        })
    }
}

/// The gauge properties of one engine.
#[derive(Debug, Clone, Copy)]
struct EngineGaugeNodes {
    running: Option<NodeId>,
    rpm: Option<NodeId>,
    map_pa: Option<NodeId>,
    fuel_flow_gph: Option<NodeId>,
    egt_deg_f: Option<NodeId>,
    cht_deg_f: Option<NodeId>,
    oil_temp_deg_f: Option<NodeId>,
    oil_pressure_psi: Option<NodeId>,
    power_hp: Option<NodeId>,
    itt_deg_c: Option<NodeId>,
    n1_pct: Option<NodeId>,
    n2_pct: Option<NodeId>,
    torque_ft_lb: Option<NodeId>,
}

impl EngineGaugeNodes {
    fn resolve(fdm: &Fdm, engine: usize) -> Result<Self, BlockError> {
        let opt = |quantity: &str| {
            fdm.node(&format!("propulsion/engine[{engine}]/{quantity}"))
                .map_err(fdm_error)
        };
        // An aircraft whose systems work out a temperature of the engine's own overrides the
        // engine model's.
        let modelled = |quantity: &str| match fdm
            .node(&format!("systems/engine[{engine}]/{quantity}"))
            .map_err(fdm_error)?
        {
            Some(node) => Ok(Some(node)),
            None => opt(quantity),
        };
        let torque_ft_lb = match opt("propeller-torque-ftlb")? {
            Some(node) => Some(node),
            None => opt("torque-lbsft")?,
        };
        Ok(Self {
            running: opt("set-running")?,
            rpm: opt("engine-rpm")?,
            map_pa: opt("map-pa")?,
            fuel_flow_gph: opt("fuel-flow-rate-gph")?,
            egt_deg_f: opt("egt-degF")?,
            cht_deg_f: modelled("cht-degF")?,
            oil_temp_deg_f: modelled("oil-temperature-degF")?,
            oil_pressure_psi: opt("oil-pressure-psi")?,
            power_hp: opt("power-hp")?,
            itt_deg_c: opt("itt-c")?,
            n1_pct: opt("n1")?,
            n2_pct: opt("n2")?,
            torque_ft_lb,
        })
    }

    /// The engine's readings, each falling back to `absent`'s where the
    /// flight model has no such property.
    fn read(
        &self,
        rd: &mut impl FnMut(Option<NodeId>, f64) -> Result<f64, BlockError>,
        absent: EngineReadout,
    ) -> Result<EngineReadout, BlockError> {
        Ok(EngineReadout {
            sources: crate::analog::auxiliary::EngineSources {
                rpm: self.rpm.is_some(),
                egt: self.egt_deg_f.is_some(),
                flow: self.fuel_flow_gph.is_some(),
                pressure: self.oil_pressure_psi.is_some(),
                temperature: self.oil_temp_deg_f.is_some(),
            },
            running: rd(self.running, f64::from(u8::from(absent.running)))? != 0.0,
            rpm: rd(self.rpm, absent.rpm)?,
            manifold_pressure_pa: rd(self.map_pa, absent.manifold_pressure_pa)?,
            fuel_flow_gph: rd(self.fuel_flow_gph, absent.fuel_flow_gph)?,
            egt_deg_f: rd(self.egt_deg_f, absent.egt_deg_f)?,
            cht_deg_f: rd(self.cht_deg_f, absent.cht_deg_f)?,
            oil_temp_deg_f: rd(self.oil_temp_deg_f, absent.oil_temp_deg_f)?,
            oil_pressure_psi: rd(self.oil_pressure_psi, absent.oil_pressure_psi)?,
            power_hp: rd(self.power_hp, absent.power_hp)?,
            itt_deg_c: rd(self.itt_deg_c, absent.itt_deg_c)?,
            n1_pct: rd(self.n1_pct, absent.n1_pct)?,
            n2_pct: rd(self.n2_pct, absent.n2_pct)?,
            torque_ft_lb: rd(self.torque_ft_lb, absent.torque_ft_lb)?,
        })
    }
}
