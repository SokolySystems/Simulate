//! JSBSim property nodes driven by [`SystemControls`] and read into [`EngineStatus`].

use jsbsim::{Fdm, NodeId};

use crate::instrument_panel::MAX_ENGINES;
use crate::jsbsim_fdm::fdm_error;
use crate::{BlockError, EngineStatus, MagnetoSwitch, SystemControls};

/// The properties [`SystemControls`] drive. Each may be absent from a given
/// aircraft; resolved once so a step does no path lookups.
#[derive(Debug, Clone, Copy)]
pub(in crate::jsbsim_fdm) struct SystemNodes {
    four_throttles: bool,
    throttle_0: Option<NodeId>,
    throttle_aux: [Option<NodeId>; 3],
    magnetos: Option<NodeId>,
    starter: Option<NodeId>,
    mixture: Option<NodeId>,
    mixture_aux: [Option<NodeId>; 3],
    prop_pitch: Option<NodeId>,
    prop_pitch_aux: [Option<NodeId>; 3],
    feather: [Option<NodeId>; 2],
    feather_extra: [Option<NodeId>; 2],
    coolant_flap: [Option<NodeId>; 2],
    oil_shutter: [Option<NodeId>; 2],
    trim: [Option<NodeId>; 3],
    yaw_damper: Option<NodeId>,
    cutoff: Option<NodeId>,
    active_engine: Option<NodeId>,
    flaps: Option<NodeId>,
    dc_master: Option<NodeId>,
    flap_motor: Option<NodeId>,
    gear: Option<NodeId>,
    gear_pos: Option<NodeId>,
    brake_left: Option<NodeId>,
    brake_right: Option<NodeId>,
    set_running: Option<NodeId>,
    engine_running: [Option<NodeId>; MAX_ENGINES],
    propeller_rpm: [Option<NodeId>; MAX_ENGINES],
}

fn flag(on: bool) -> f64 {
    if on { 1.0 } else { 0.0 }
}

impl SystemNodes {
    pub(in crate::jsbsim_fdm) fn resolve(fdm: &Fdm) -> Result<Self, BlockError> {
        let node = |path: &str| fdm.node(path).map_err(fdm_error);
        let engines = |quantity: &str| -> Result<[Option<NodeId>; MAX_ENGINES], BlockError> {
            Ok([
                node(&format!("propulsion/engine[0]/{quantity}"))?,
                node(&format!("propulsion/engine[1]/{quantity}"))?,
                node(&format!("propulsion/engine[2]/{quantity}"))?,
                node(&format!("propulsion/engine[3]/{quantity}"))?,
            ])
        };
        let fourth = node("fcs/throttle-cmd-norm[3]")?;
        Ok(Self {
            four_throttles: fourth.is_some(),
            throttle_0: node("fcs/throttle-cmd-norm")?,
            throttle_aux: [
                node("fcs/throttle-cmd-norm[1]")?,
                node("fcs/throttle-cmd-norm[2]")?,
                fourth,
            ],
            magnetos: node("propulsion/magneto_cmd")?,
            starter: node("propulsion/starter_cmd")?,
            mixture: node("fcs/mixture-cmd-norm")?,
            mixture_aux: [
                node("fcs/mixture-cmd-norm[1]")?,
                node("fcs/mixture-cmd-norm[2]")?,
                node("fcs/mixture-cmd-norm[3]")?,
            ],
            prop_pitch: node("fcs/advance-cmd-norm")?,
            prop_pitch_aux: [
                node("fcs/advance-cmd-norm[1]")?,
                node("fcs/advance-cmd-norm[2]")?,
                node("fcs/advance-cmd-norm[3]")?,
            ],
            feather: [
                node("fcs/feather-left-norm")?,
                node("fcs/feather-right-norm")?,
            ],
            feather_extra: [
                node("fcs/feather-engine-2-norm")?,
                node("fcs/feather-engine-3-norm")?,
            ],
            coolant_flap: [
                node("fcs/coolant-flap-left-norm")?,
                node("fcs/coolant-flap-right-norm")?,
            ],
            oil_shutter: [
                node("fcs/oil-shutter-left-norm")?,
                node("fcs/oil-shutter-right-norm")?,
            ],
            trim: [
                node("fcs/roll-trim-cmd-norm")?,
                node("fcs/pitch-trim-cmd-norm")?,
                node("fcs/yaw-trim-cmd-norm")?,
            ],
            yaw_damper: node("fcs/yaw-damper-cmd-norm")?,
            cutoff: node("propulsion/cutoff_cmd")?,
            active_engine: node("propulsion/active_engine")?,
            flaps: node("fcs/flap-cmd-norm")?,
            dc_master: node("systems/dc-master")?,
            flap_motor: node("systems/flap-motor-powered")?,
            gear: node("gear/gear-cmd-norm")?,
            gear_pos: node("gear/gear-pos-norm")?,
            brake_left: node("fcs/left-brake-cmd-norm")?,
            brake_right: node("fcs/right-brake-cmd-norm")?,
            set_running: node("propulsion/set-running")?,
            engine_running: engines("set-running")?,
            propeller_rpm: engines("propeller-rpm")?,
        })
    }

    /// Number of engines present (up to [`MAX_ENGINES`]), counted via
    /// `propulsion/engine[n]/set-running`, which JSBSim binds for every engine type.
    pub(in crate::jsbsim_fdm) fn engine_count(&self) -> usize {
        self.engine_running.iter().filter(|n| n.is_some()).count()
    }

    /// Synchronizes `gear/gear-pos-norm` immediately with `controls.gear_down`
    /// during initial-condition setup or steady-state trim.
    pub(in crate::jsbsim_fdm) fn sync_gear_pos(
        &self,
        fdm: &mut Fdm,
        controls: SystemControls,
    ) -> Result<(), BlockError> {
        let pos = flag(controls.gear_down);
        if let Some(node) = self.gear_pos {
            fdm.write_node(node, pos).map_err(fdm_error)?;
        }
        Ok(())
    }

    /// Slews `gear/gear-pos-norm` toward `controls.gear_down` over a 5-second
    /// hydraulic retraction/extension cycle.
    pub(in crate::jsbsim_fdm) fn step_gear_pos(
        &self,
        fdm: &mut Fdm,
        controls: SystemControls,
        dt_s: f64,
    ) -> Result<(), BlockError> {
        let Some(node) = self.gear_pos else {
            return Ok(());
        };
        let target = flag(controls.gear_down);
        let current = fdm.read_node(node).map_err(fdm_error)?.clamp(0.0, 1.0);
        let max_delta = (dt_s.max(0.0) / 5.0).clamp(0.0, 1.0);
        let next = current + (target - current).clamp(-max_delta, max_delta);
        fdm.write_node(node, next).map(|_| ()).map_err(fdm_error)
    }

    /// The property that names the engine which starter and cutoff commands reach.
    pub(in crate::jsbsim_fdm) const fn engine_selector(&self) -> Option<NodeId> {
        self.active_engine
    }

    /// Filter this tick's command destinations, never the saved node map. Releasing
    /// a hold restores the ordinary control on the very next step.
    pub(in crate::jsbsim_fdm) fn unclaimed(mut self, held: impl Fn(NodeId) -> bool) -> Self {
        for destination in [
            &mut self.throttle_0,
            &mut self.mixture,
            &mut self.starter,
            &mut self.magnetos,
            &mut self.flaps,
            &mut self.dc_master,
            &mut self.flap_motor,
            &mut self.brake_left,
            &mut self.brake_right,
        ]
        .into_iter()
        .chain(&mut self.trim)
        .chain(&mut self.throttle_aux)
        .chain(&mut self.mixture_aux)
        {
            if destination.is_some_and(&held) {
                *destination = None;
            }
        }
        self
    }

    /// Writes auxiliary throttles, latched system controls, and slews `gear/gear-pos-norm`.
    ///
    /// `selector_held` tells that the aircraft's wiring holds the engine selector.
    pub(in crate::jsbsim_fdm) fn write_step(
        &self,
        fdm: &mut Fdm,
        throttle: f64,
        controls: SystemControls,
        selector_held: bool,
        dt_s: f64,
    ) -> Result<(), BlockError> {
        self.write_throttle_with_controls(fdm, throttle, controls)?;
        self.write(fdm, controls, selector_held)?;
        self.step_gear_pos(fdm, controls, dt_s)
    }

    /// Writes `controls` and immediately synchronizes `gear/gear-pos-norm`.
    pub(in crate::jsbsim_fdm) fn write_and_sync_gear(
        &self,
        fdm: &mut Fdm,
        controls: SystemControls,
    ) -> Result<(), BlockError> {
        self.write(fdm, controls, false)?;
        self.sync_gear_pos(fdm, controls)
    }

    fn write_throttle_with_controls(
        &self,
        fdm: &mut Fdm,
        throttle: f64,
        controls: SystemControls,
    ) -> Result<(), BlockError> {
        let [t_left, t_right] = controls.throttle_split.unwrap_or([throttle, throttle]);
        let [f_left, f_right] = controls.prop_feather;
        let [f_2, f_3] = controls.prop_feather_extra;
        let [t1, t2, t3] = self.throttle_aux;
        let second = self.second_engine_side([t_left, t_right]);
        let pairs = [
            (self.throttle_0, if f_left { 0.0 } else { t_left }),
            (t1, if f_right { 0.0 } else { second }),
            (t2, if f_2 { 0.0 } else { t_right }),
            (t3, if f_3 { 0.0 } else { t_right }),
        ];
        for (node, value) in pairs {
            if let Some(node) = node {
                fdm.write_node(node, value).map_err(fdm_error)?;
            }
        }
        Ok(())
    }

    fn write_engine_command(
        &self,
        fdm: &mut Fdm,
        command: Option<NodeId>,
        per_engine: Option<[bool; MAX_ENGINES]>,
        broadcast: bool,
    ) -> Result<(), BlockError> {
        let Some(cmd) = command else {
            return Ok(());
        };
        match (per_engine, self.active_engine) {
            (Some(flags), Some(active)) => {
                for (index, (present, on)) in self.engine_running.iter().zip(flags).enumerate() {
                    if present.is_some() {
                        fdm.write_node(active, index as f64).map_err(fdm_error)?;
                        fdm.write_node(cmd, flag(on)).map_err(fdm_error)?;
                    }
                }
                // Always leave active_engine targeting all engines for later writers.
                fdm.write_node(active, -1.0).map_err(fdm_error)?;
            }
            _ => {
                fdm.write_node(cmd, flag(broadcast)).map_err(fdm_error)?;
            }
        }
        Ok(())
    }

    /// Writes `controls` to every property the aircraft has.
    ///
    /// The selector is left alone while the aircraft's wiring holds it (`selector_held`). The
    /// engine that it named in the last step is then the one that starter and cutoff reach,
    /// both from here and from the values held, which are written after these.
    fn write(
        &self,
        fdm: &mut Fdm,
        controls: SystemControls,
        selector_held: bool,
    ) -> Result<(), BlockError> {
        // Reset active_engine before broadcast writes so a previous wired hold cannot pin it.
        if let Some(active) = self.active_engine.filter(|_| !selector_held) {
            fdm.write_node(active, -1.0).map_err(fdm_error)?;
        }
        let powered = self.dc_master.is_none() || controls.auxiliary.battery;
        let cranking = powered && (controls.starter || controls.magnetos == MagnetoSwitch::Start);
        let base_mix = if controls.fuel_cutoff && self.cutoff.is_none() {
            0.0
        } else {
            controls.mixture_norm
        };
        let mixtures = controls.mixture_split.unwrap_or([base_mix, base_mix]);
        let pitches = controls
            .prop_pitch_split
            .unwrap_or([controls.prop_pitch_norm, controls.prop_pitch_norm]);
        let [m_left, _] = mixtures;
        let [p_left, _] = pitches;
        let cut_mix = if self.cutoff.is_none() {
            controls.fuel_cutoff_engines.unwrap_or([false; MAX_ENGINES])
        } else {
            [false; MAX_ENGINES]
        };
        let [c0, _, _, _] = cut_mix;
        let [f_left, f_right] = controls.prop_feather;
        let [c_left, c_right] = controls.coolant_flap_norm;
        let [o_left, o_right] = controls.oil_shutter_norm;
        let [tr_roll, tr_pitch, tr_yaw] = controls.trim_norm;
        let [trim_r, trim_p, trim_y] = self.trim;
        let [feath_l, feath_r] = self.feather;
        let [cool_l, cool_r] = self.coolant_flap;
        let [oil_l, oil_r] = self.oil_shutter;
        let commands = [
            (self.dc_master, flag(controls.auxiliary.battery)),
            // A wired command already accounts for the actuator's own supply.
            (
                self.flap_motor,
                flag(self.flaps.is_none() || controls.auxiliary.battery),
            ),
            (self.magnetos, controls.magnetos.magneto_cmd()),
            (self.mixture, if f_left || c0 { 0.0 } else { m_left }),
            (self.prop_pitch, if f_left { 0.0 } else { p_left }),
            (
                self.flaps.filter(|_| !controls.flap_valve_closed),
                controls.flaps_norm,
            ),
            (self.gear, flag(controls.gear_down)),
            (self.yaw_damper, flag(controls.yaw_damper)),
            (self.brake_left, controls.wheel_brake_norm),
            (self.brake_right, controls.wheel_brake_norm),
            (trim_r.filter(|_| tr_roll.abs() > 1e-9), tr_roll),
            (trim_p.filter(|_| tr_pitch.abs() > 1e-9), tr_pitch),
            (trim_y.filter(|_| tr_yaw.abs() > 1e-9), tr_yaw),
            (feath_l, flag(f_left)),
            (feath_r, flag(f_right)),
            (cool_l, c_left),
            (cool_r, c_right),
            (oil_l, o_left),
            (oil_r, o_right),
        ];
        for (node, value) in commands {
            if let Some(node) = node {
                fdm.write_node(node, value).map_err(fdm_error)?;
            }
        }
        let starters = controls
            .starter_engines
            .filter(|_| !selector_held && powered);
        let cutoffs = controls.fuel_cutoff_engines.filter(|_| !selector_held);
        self.write_engine_command(fdm, self.starter, starters, cranking)?;
        self.write_engine_command(fdm, self.cutoff, cutoffs, controls.fuel_cutoff)?;
        self.write_aux_engine_controls(fdm, mixtures, pitches, cut_mix, controls)
    }

    /// The side's setting that engine 1 follows: the port side's inboard engine of four, or the
    /// starboard engine of two.
    fn second_engine_side(&self, [left, right]: [f64; 2]) -> f64 {
        // A temporary hold on throttle four cannot change engine two's side.
        if self.four_throttles { left } else { right }
    }

    fn write_aux_engine_controls(
        &self,
        fdm: &mut Fdm,
        mixtures: [f64; 2],
        pitches: [f64; 2],
        cut_mix: [bool; MAX_ENGINES],
        controls: SystemControls,
    ) -> Result<(), BlockError> {
        let ([_, m_right], [_, p_right]) = (mixtures, pitches);
        let [_, c1, c2, c3] = cut_mix;
        let m_second = self.second_engine_side(mixtures);
        let p_second = self.second_engine_side(pitches);
        let [_, f1] = controls.prop_feather;
        let [m1, m2, m3] = self.mixture_aux;
        let [p1, p2, p3] = self.prop_pitch_aux;
        let [fe2, fe3] = self.feather_extra;
        let [f2, f3] = controls.prop_feather_extra;
        let cmds = [
            (m1, if f1 || c1 { 0.0 } else { m_second }),
            (m2, if f2 || c2 { 0.0 } else { m_right }),
            (m3, if f3 || c3 { 0.0 } else { m_right }),
            (p1, if f1 { 0.0 } else { p_second }),
            (p2, if f2 { 0.0 } else { p_right }),
            (p3, if f3 { 0.0 } else { p_right }),
            (fe2, flag(f2)),
            (fe3, flag(f3)),
        ];
        for (node, value) in cmds {
            if let Some(node) = node {
                fdm.write_node(node, value).map_err(fdm_error)?;
            }
        }
        Ok(())
    }

    /// Asks JSBSim to start every engine, on an aircraft that has any.
    pub(in crate::jsbsim_fdm) fn set_running(&self, fdm: &mut Fdm) -> Result<(), BlockError> {
        if let Some(node) = self.set_running {
            fdm.write_node(node, -1.0).map_err(fdm_error)?;
        }
        Ok(())
    }

    /// Stops every engine at once, whatever its controls say.
    pub(in crate::jsbsim_fdm) fn stop_engines(&self, fdm: &mut Fdm) -> Result<(), BlockError> {
        for node in self.engine_running.into_iter().flatten() {
            fdm.write_node(node, flag(false)).map_err(fdm_error)?;
        }
        Ok(())
    }

    /// Reads [`EngineStatus`] for up to [`MAX_ENGINES`] engines.
    pub(in crate::jsbsim_fdm) fn engine_statuses(
        &self,
        fdm: &mut Fdm,
    ) -> Result<[EngineStatus; MAX_ENGINES], BlockError> {
        let mut read = |node: Option<NodeId>| match node {
            Some(node) => fdm.read_node(node).map_err(fdm_error),
            None => Ok(0.0),
        };
        let [r0, r1, r2, r3] = self.engine_running;
        let [p0, p1, p2, p3] = self.propeller_rpm;
        Ok([
            EngineStatus {
                running: read(r0)? != 0.0,
                propeller_rpm: read(p0)?,
            },
            EngineStatus {
                running: read(r1)? != 0.0,
                propeller_rpm: read(p1)?,
            },
            EngineStatus {
                running: read(r2)? != 0.0,
                propeller_rpm: read(p2)?,
            },
            EngineStatus {
                running: read(r3)? != 0.0,
                propeller_rpm: read(p3)?,
            },
        ])
    }
}
