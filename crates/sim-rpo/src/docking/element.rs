//! The docking mechanism as a `ForceElement` of the `mbd` multibody model.

use glam::DVec3;
use mbd_multibody::{ElementContext, ForceElement, Loads, ModelScale, MultibodyError};

use super::frames::{Body, MechanismFrames, Mounts};
use super::interface_forces::{ContactLayout, ForceItem, MechanismInputs, visit_forces};
use super::mechanism_sources::ACTUATOR_COUNT;
use super::mechanism_spec::MechanismSpec;
use super::sequence::DockingPhase;
use super::telemetry::{InterfaceSample, Peaks, measure};

const STATE_LEN: usize = ACTUATOR_COUNT + 5;
const WORK_SLOT: usize = ACTUATOR_COUNT;
const THRUST_WORK_SLOT: usize = ACTUATOR_COUNT + 1;
const IMPULSE_SLOT: usize = ACTUATOR_COUNT + 2;
const HEADER_LEN: usize = 6;
const RELEASE_GAP_FACTOR: f64 = 5.0;
const HELD_LENGTH_SCALE_M: f64 = 0.01;

/// External loads held over a step: thrust applied to the servicer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DockingInputs {
    /// Thrust on the servicer in its body axes, N.
    pub thrust_body_n: DVec3,
    /// Point of application from servicer centre of mass, body axes, m.
    pub thrust_point_body_m: DVec3,
}

/// Times of the sequence milestones; negative while not reached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SequenceStatus {
    /// Current phase.
    pub phase: DockingPhase,
    /// Time the current phase began, s.
    pub phase_start_s: f64,
    /// Time of first sensed contact, s.
    pub first_contact_s: f64,
    /// Time the magnets captured, s.
    pub capture_s: f64,
    /// Time the hooks locked, s.
    pub hard_dock_s: f64,
}

/// The LIDS-lineage active ring working against the passive SCM.
#[derive(Debug, Clone, PartialEq)]
pub struct DockingMechanism {
    /// Mechanism parameters.
    pub spec: MechanismSpec,
    /// Interface locations on the two vehicles.
    pub mounts: Mounts,
    /// Contact geometry derived from `spec`.
    pub layout: ContactLayout,
    /// Phase the sequence starts in.
    pub initial_phase: DockingPhase,
    /// Ring extension the actuators hold at start, m.
    pub initial_extension_m: f64,
}

impl DockingMechanism {
    /// A mechanism starting ready to capture.
    #[must_use]
    pub fn new(spec: MechanismSpec, mounts: Mounts) -> Self {
        Self {
            layout: ContactLayout::new(&spec),
            initial_extension_m: spec.hexapod.ready_extension_m,
            spec,
            mounts,
            initial_phase: DockingPhase::Ready,
        }
    }

    /// Sequence milestones stored in `modes`.
    #[must_use]
    pub fn status(modes: &[f64]) -> SequenceStatus {
        let at = |i: usize| modes.get(i).copied().unwrap_or(-1.0);
        SequenceStatus {
            phase: DockingPhase::from_code(modes.first().copied().unwrap_or(7.0)),
            phase_start_s: at(1),
            first_contact_s: at(3),
            capture_s: at(4),
            hard_dock_s: at(5),
        }
    }

    /// Peak loads stored in `modes`.
    #[must_use]
    pub fn peaks(modes: &[f64]) -> Peaks {
        Peaks::read(modes.get(HEADER_LEN..).unwrap_or(&[]))
    }

    /// Work the mechanism has done on the bodies, J.
    #[must_use]
    pub fn work_j(state: &[f64]) -> f64 {
        state.get(WORK_SLOT).copied().unwrap_or(0.0)
    }

    /// Work done on the servicer by external and post-contact thrust, J.
    #[must_use]
    pub fn thrust_work_j(state: &[f64]) -> f64 {
        state.get(THRUST_WORK_SLOT).copied().unwrap_or(0.0)
    }

    /// Impulse of external and post-contact thrust, world axes, `N s`.
    #[must_use]
    pub fn thrust_impulse_ns(state: &[f64]) -> DVec3 {
        let at = |i: usize| state.get(IMPULSE_SLOT + i).copied().unwrap_or(0.0);
        DVec3::new(at(0), at(1), at(2))
    }

    fn held(state: &[f64]) -> [f64; ACTUATOR_COUNT] {
        core::array::from_fn(|i| state.get(i).copied().unwrap_or(0.0))
    }

    /// Measures the interface at the state of `ctx`.
    pub fn sample<I: ?Sized>(
        &self,
        ctx: &ElementContext<'_, I>,
        state: &[f64],
        modes: &[f64],
    ) -> Result<InterfaceSample, MultibodyError> {
        let frames = MechanismFrames::of(ctx.kinematics, &self.mounts)?;
        Ok(measure(&self.inputs(&frames, ctx.time_s, state, modes)))
    }

    fn inputs<'a>(
        &'a self,
        frames: &'a MechanismFrames,
        time_s: f64,
        state: &[f64],
        modes: &[f64],
    ) -> MechanismInputs<'a> {
        let status = Self::status(modes);
        MechanismInputs {
            spec: &self.spec,
            layout: &self.layout,
            frames,
            held_m: Self::held(state),
            phase: status.phase,
            phase_time_s: time_s - status.phase_start_s,
        }
    }

    fn next_phase(
        &self,
        status: &SequenceStatus,
        time_s: f64,
        settled_for_s: f64,
        s: &InterfaceSample,
    ) -> Option<DockingPhase> {
        let (seq, magnets, hard) = (
            &self.spec.sequence,
            &self.spec.magnets,
            &self.spec.hard_capture,
        );
        let in_phase = time_s - status.phase_start_s;
        let settled = settled_for_s >= seq.settled_dwell_s;
        let largest_gap = s.pad_gap_m.iter().copied().fold(f64::MIN, f64::max);
        let seated = largest_gap < magnets.sensor_gap_m
            && s.pad_lateral_m.iter().all(|d| *d < magnets.plate_radius_m);
        let held_hold = status.phase.magnets_on() && !status.phase.hooks_on();
        let released = held_hold && largest_gap > RELEASE_GAP_FACTOR * magnets.sensor_gap_m;
        let out_of_reach =
            status.phase < DockingPhase::HooksClosing && s.ring_travel_m > seq.ring_travel_m;
        if released || out_of_reach {
            return Some(DockingPhase::Failed);
        }
        match status.phase {
            DockingPhase::Ready if s.ring_contact_n > seq.contact_detect_n => {
                Some(DockingPhase::Lunge)
            }
            DockingPhase::Lunge if seated => Some(DockingPhase::Attenuate),
            DockingPhase::Lunge if in_phase > seq.capture_timeout_s => Some(DockingPhase::Failed),
            DockingPhase::Attenuate if settled => Some(DockingPhase::Align),
            DockingPhase::Align if settled => Some(DockingPhase::Retract),
            DockingPhase::Retract if s.flange_gap_max_m < hard.ready_gap_m => {
                Some(DockingPhase::HooksClosing)
            }
            DockingPhase::HooksClosing if in_phase > hard.close_time_s + seq.settled_dwell_s => {
                Some(DockingPhase::HardDocked)
            }
            _ => None,
        }
    }
}

fn set(modes: &mut [f64], index: usize, value: f64) {
    if let Some(slot) = modes.get_mut(index) {
        *slot = value;
    }
}

impl ForceElement<DockingInputs> for DockingMechanism {
    fn state_len(&self) -> usize {
        STATE_LEN
    }

    fn mode_len(&self) -> usize {
        HEADER_LEN + Peaks::LEN
    }

    fn has_transitions(&self) -> bool {
        true
    }

    fn initial_state(&self, state: &mut [f64], modes: &mut [f64]) {
        state.fill(0.0);
        let held = self.spec.hexapod.length_at(self.initial_extension_m);
        for slot in state.iter_mut().take(ACTUATOR_COUNT) {
            *slot = held;
        }
        modes.fill(-1.0);
        set(modes, 0, self.initial_phase.code());
        set(modes, 1, 0.0);
        if let Some(block) = modes.get_mut(HEADER_LEN..) {
            Peaks::default().write(block);
        }
    }

    fn state_scale(&self, model: &ModelScale, scale: &mut [f64]) {
        scale.fill(HELD_LENGTH_SCALE_M);
        for slot in scale.iter_mut().skip(WORK_SLOT).take(2) {
            *slot = model.energy_j();
        }
        for slot in scale.iter_mut().skip(IMPULSE_SLOT) {
            *slot = model.mass_kg() * model.speed_m_s();
        }
    }

    fn evaluate(
        &self,
        ctx: &ElementContext<'_, DockingInputs>,
        state: &[f64],
        modes: &[f64],
        loads: &mut Loads<'_>,
        state_dot: &mut [f64],
    ) -> Result<(), MultibodyError> {
        let frames = MechanismFrames::of(ctx.kinematics, &self.mounts)?;
        let inputs = self.inputs(&frames, ctx.time_s, state, modes);
        let mut power = 0.0;
        let mut failure = None;
        let mut sink = |item: &ForceItem| {
            for (body, at, force) in [
                (item.on, item.on_point, item.force),
                (item.from, item.from_point, -item.force),
            ] {
                let frame = frames.body(body);
                power += force.dot(frame.velocity_at(at));
                let applied = loads.add_force(
                    body.component(),
                    frame.to_local(at),
                    frame.dir_to_local(force),
                );
                if let Err(e) = applied {
                    failure = Some(e);
                }
            }
        };
        let legs = visit_forces(&inputs, &mut sink);
        if let Some(e) = failure {
            return Err(e);
        }
        let mut thrust = ctx.inputs.thrust_body_n;
        if inputs.phase == DockingPhase::Lunge {
            thrust += frames
                .servicer
                .dir_to_local(frames.port.rot.z_axis * self.spec.sequence.post_contact_thrust_n);
        }
        let at = ctx.inputs.thrust_point_body_m;
        loads.add_force(Body::Servicer.component(), at, thrust)?;
        let thrust_world = frames.servicer.rot * thrust;
        let thrust_power = thrust_world.dot(frames.servicer.velocity_at(frames.servicer.point(at)));
        let rates = legs.held_rate_m_s.into_iter().chain([
            power,
            thrust_power,
            thrust_world.x,
            thrust_world.y,
            thrust_world.z,
        ]);
        for (slot, rate) in state_dot.iter_mut().zip(rates) {
            *slot = rate;
        }
        Ok(())
    }

    fn transition(
        &self,
        ctx: &ElementContext<'_, DockingInputs>,
        state: &mut [f64],
        modes: &mut [f64],
    ) -> Result<bool, MultibodyError> {
        let status = Self::status(modes);
        let s = self.sample(ctx, state, modes)?;
        let mut peaks = Self::peaks(modes);
        peaks.absorb(status.phase, &s);
        if let Some(block) = modes.get_mut(HEADER_LEN..) {
            peaks.write(block);
        }
        let quiet = s
            .legs
            .rate_m_s
            .iter()
            .all(|r| r.abs() < self.spec.sequence.settled_rate_m_s);
        let settle_start = modes.get(2).copied().unwrap_or(-1.0);
        let settled_for_s = match (quiet, settle_start >= 0.0) {
            (true, true) => ctx.time_s - settle_start,
            (true, false) => {
                set(modes, 2, ctx.time_s);
                0.0
            }
            (false, _) => {
                set(modes, 2, -1.0);
                0.0
            }
        };
        let Some(next) = self.next_phase(&status, ctx.time_s, settled_for_s, &s) else {
            return Ok(false);
        };
        set(modes, 0, next.code());
        set(modes, 1, ctx.time_s);
        set(modes, 2, -1.0);
        match next {
            DockingPhase::Lunge => set(modes, 3, ctx.time_s),
            DockingPhase::Attenuate => {
                set(modes, 4, ctx.time_s);
                for (slot, length) in state.iter_mut().zip(s.legs.length_m) {
                    *slot = length;
                }
            }
            DockingPhase::HardDocked => set(modes, 5, ctx.time_s),
            _ => {}
        }
        Ok(true)
    }
}
