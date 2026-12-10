//! Time integration of compliant docking runs with load/stroke histories,
//! peaks, and momentum and energy audits.

use mbd_multibody::{ModelState, Rosenbrock23, Tolerances, Workspace};
use serde::Serialize;

use super::element::{DockingInputs, DockingMechanism, SequenceStatus};
use super::mechanism_sources::{ACTUATOR_COUNT, FREE_DRIFT_LIMIT_S, PETAL_COUNT};
use super::sequence::DockingPhase;
use super::telemetry::{Peaks, measure};
use super::vehicle::{BodyState, DockingModel};
use crate::RpoError;

/// Default relative and absolute integration tolerance.
pub const DEFAULT_TOLERANCE: f64 = 1.0e-5;

/// Integration configuration and termination criteria for a docking run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunConfig {
    /// Interval between recorded samples, s.
    pub output_dt_s: f64,
    /// Relative and absolute error tolerance of every state group.
    pub tolerance: f64,
    /// Phase at which the run ends.
    pub stop_phase: DockingPhase,
    /// Settle duration integrated after `stop_phase` is entered, s.
    pub settle_s: f64,
    /// Longest simulated time, s.
    pub max_time_s: f64,
    /// Whether the sample history is kept.
    pub record_history: bool,
    /// Constant thrust applied to the servicer throughout.
    pub inputs: DockingInputs,
}

impl RunConfig {
    /// A run continuing through hard-capture hook lock-up.
    #[must_use]
    pub fn to_hard_dock() -> Self {
        Self {
            output_dt_s: 0.05,
            tolerance: DEFAULT_TOLERANCE,
            stop_phase: DockingPhase::HardDocked,
            settle_s: 5.0,
            max_time_s: FREE_DRIFT_LIMIT_S,
            record_history: true,
            inputs: DockingInputs::default(),
        }
    }

    /// A run ending once the ring captures, attenuates, aligns, and begins retraction.
    #[must_use]
    pub fn to_retraction() -> Self {
        Self {
            stop_phase: DockingPhase::Retract,
            settle_s: 0.0,
            record_history: false,
            ..Self::to_hard_dock()
        }
    }
}

/// One recorded instant of the compliant docking run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DockingSample {
    /// Time since the start of the run, s.
    pub time_s: f64,
    /// Sequence phase.
    pub phase: DockingPhase,
    /// Axial interface load on the passive client, N.
    pub axial_n: f64,
    /// In-plane interface load, N.
    pub shear_n: f64,
    /// Interface moment about the docking axis, `N m`.
    pub torsion_nm: f64,
    /// Interface moment about the in-plane axes, `N m`.
    pub bending_nm: f64,
    /// Net pull on each striker, N.
    pub striker_tension_n: [f64; PETAL_COUNT],
    /// Actuator lengths, m.
    pub leg_length_m: [f64; ACTUATOR_COUNT],
    /// Actuator forces, N.
    pub leg_force_n: [f64; ACTUATOR_COUNT],
    /// Ring face centre in the servicer port frame, m.
    pub ring_in_port_m: [f64; 3],
    /// Ring axis tilt from the servicer port axis, rad.
    pub ring_tilt_rad: f64,
    /// Port-from-ring rotation quaternion `[x, y, z, w]`.
    pub ring_rot_in_port: [f64; 4],
    /// Largest guide-petal contact force, N.
    pub petal_contact_n: f64,
    /// Gap of each magnet pole face above its striker, m.
    pub pad_gap_m: [f64; PETAL_COUNT],
    /// Pull of each magnet on its striker, N.
    pub magnet_n: [f64; PETAL_COUNT],
    /// Largest hook tension, N.
    pub hook_tension_n: f64,
    /// Ring face centre in the SCM frame (`z` into client), m.
    pub ring_in_scm_m: [f64; 3],
    /// SCM plane centre in the servicer port frame, m.
    pub scm_in_port_m: [f64; 3],
    /// Velocity of the SCM plane centre relative to the servicer port, `m/s`.
    pub scm_rate_in_port_m_s: [f64; 3],
    /// Fraction of hook travel completed.
    pub hook_travel: f64,
    /// Whether the magnets are energised.
    pub magnets_on: bool,
}

/// Conservation of the pair's momentum over a run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MomentumAudit {
    /// Change of linear momentum net of thrust impulse, `kg m/s`.
    pub linear_drift_kg_m_s: f64,
    /// Change of angular momentum about system CG, `N m s`.
    pub angular_drift_nms: f64,
    /// Reference approach momentum, `kg m/s`.
    pub reference_kg_m_s: f64,
    /// Impulse magnitude delivered by thrust, `N s`.
    pub thrust_impulse_ns: f64,
}

/// Energy bookkeeping over a docking run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EnergyAudit {
    /// Kinetic energy at start, J.
    pub kinetic_start_j: f64,
    /// Kinetic energy at end, J.
    pub kinetic_end_j: f64,
    /// Work done on the bodies by the mechanism, J.
    pub mechanism_work_j: f64,
    /// Work done on the servicer by thrust, J.
    pub thrust_work_j: f64,
}

impl EnergyAudit {
    /// Work-energy residual, J.
    #[must_use]
    pub fn residual_j(&self) -> f64 {
        self.kinetic_end_j - self.kinetic_start_j - self.mechanism_work_j - self.thrust_work_j
    }
}

/// Result of one compliant docking run.
#[derive(Debug, Clone, PartialEq)]
pub struct DockingOutcome {
    /// Phase at the end of the run.
    pub phase: DockingPhase,
    /// Milestone times.
    pub status: SequenceStatus,
    /// Peak loads and strokes.
    pub peaks: Peaks,
    /// Recorded samples, empty unless requested.
    pub history: Vec<DockingSample>,
    /// Momentum conservation audit.
    pub momentum: MomentumAudit,
    /// Energy bookkeeping audit.
    pub energy: EnergyAudit,
    /// Servicer state at end.
    pub servicer: BodyState,
    /// Passive client state at end.
    pub client: BodyState,
    /// Simulated time, s.
    pub elapsed_s: f64,
    /// Accepted integrator steps.
    pub steps: u32,
}

impl DockingOutcome {
    /// Whether the run reached `phase` without failing.
    #[must_use]
    pub fn reached(&self, phase: DockingPhase) -> bool {
        self.phase != DockingPhase::Failed && self.phase >= phase
    }
}

fn sample(
    docking: &DockingModel,
    state: &ModelState,
    time_s: f64,
    work: &mut Workspace,
) -> Result<DockingSample, RpoError> {
    let frames = docking.frames(state, work)?;
    let mech = &docking.mechanism;
    let status = DockingMechanism::status(state.modes());
    let phase_time_s = time_s - status.phase_start_s;
    let s = measure(&super::interface_forces::MechanismInputs {
        spec: &mech.spec,
        layout: &mech.layout,
        frames: &frames,
        held_m: core::array::from_fn(|i| state.auxiliary().get(i).copied().unwrap_or(0.0)),
        phase: status.phase,
        phase_time_s,
    });
    let hook_travel = match status.phase {
        DockingPhase::HooksClosing => {
            (phase_time_s / mech.spec.hard_capture.close_time_s).clamp(0.0, 1.0)
        }
        DockingPhase::HardDocked => 1.0,
        _ => 0.0,
    };
    let scm_rate = frames.scm.vel - frames.port.velocity_at(frames.scm.origin);
    Ok(DockingSample {
        time_s,
        phase: status.phase,
        axial_n: s.axial_n(),
        shear_n: s.shear_n(),
        torsion_nm: s.torsion_nm(),
        bending_nm: s.bending_nm(),
        striker_tension_n: core::array::from_fn(|i| s.striker_tension_n(i)),
        leg_length_m: s.legs.length_m,
        leg_force_n: s.legs.force_n,
        ring_in_port_m: frames.port.to_local(frames.ring.origin).to_array(),
        ring_rot_in_port: glam::DQuat::from_mat3(&(frames.port.rot.transpose() * frames.ring.rot))
            .normalize()
            .to_array(),
        petal_contact_n: s.petal_max_n,
        pad_gap_m: s.pad_gap_m,
        magnet_n: s.magnet_n,
        hook_tension_n: s.hook_max_n,
        ring_tilt_rad: libm::acos(
            frames
                .port
                .rot
                .z_axis
                .dot(frames.ring.rot.z_axis)
                .clamp(-1.0, 1.0),
        ),
        ring_in_scm_m: frames.scm.to_local(frames.ring.origin).to_array(),
        scm_in_port_m: frames.port.to_local(frames.scm.origin).to_array(),
        scm_rate_in_port_m_s: frames.port.dir_to_local(scm_rate).to_array(),
        hook_travel,
        magnets_on: status.phase.magnets_on(),
    })
}

impl DockingModel {
    /// Integrates the docking of `servicer` and `client`.
    pub fn run(
        &self,
        servicer: &BodyState,
        client: &BodyState,
        config: &RunConfig,
    ) -> Result<DockingOutcome, RpoError> {
        let closing = (client.velocity_m_s - servicer.velocity_m_s).length();
        self.run_state(self.state(servicer, client)?, closing, config)
    }

    /// Integrates from a prepared model state.
    pub fn run_state(
        &self,
        mut state: ModelState,
        closing_m_s: f64,
        config: &RunConfig,
    ) -> Result<DockingOutcome, RpoError> {
        let mut work = Workspace::new();
        let mut integrator =
            Rosenbrock23::new(Tolerances::uniform(config.tolerance, config.tolerance));
        let start = self.model.system_momentum(&state, &mut work)?;
        let kinetic_start_j = self.kinetic_energy_j(&self.frames(&state, &mut work)?);
        let mut history = Vec::new();
        let (mut time_s, mut steps, mut stop_at) = (0.0_f64, 0_u32, None::<f64>);
        while time_s < config.max_time_s {
            if config.record_history {
                history.push(sample(self, &state, time_s, &mut work)?);
            }
            let phase = DockingMechanism::status(state.modes()).phase;
            if phase == DockingPhase::Failed {
                break;
            }
            if phase >= config.stop_phase {
                let since = *stop_at.get_or_insert(time_s);
                if time_s - since >= config.settle_s {
                    break;
                }
            }
            let report = self.model.advance(
                &mut integrator,
                &self.mechanism,
                &config.inputs,
                &mut state,
                time_s,
                config.output_dt_s,
                &mut work,
            )?;
            integrator.first_step_s = Some(report.last_step_s);
            steps = steps.wrapping_add(report.accepted_steps);
            time_s = report.end_time_s;
        }
        let end = self.model.system_momentum(&state, &mut work)?;
        let frames = self.frames(&state, &mut work)?;
        let impulse = DockingMechanism::thrust_impulse_ns(state.auxiliary());
        Ok(DockingOutcome {
            phase: DockingMechanism::status(state.modes()).phase,
            status: DockingMechanism::status(state.modes()),
            peaks: DockingMechanism::peaks(state.modes()),
            history,
            momentum: MomentumAudit {
                linear_drift_kg_m_s: (end.linear_world_kg_m_s
                    - start.linear_world_kg_m_s
                    - impulse)
                    .length(),
                angular_drift_nms: (end.angular_about_com_world_nms
                    - start.angular_about_com_world_nms)
                    .length(),
                reference_kg_m_s: self.reduced_mass_kg() * closing_m_s.max(1.0e-3),
                thrust_impulse_ns: impulse.length(),
            },
            energy: EnergyAudit {
                kinetic_start_j,
                kinetic_end_j: self.kinetic_energy_j(&frames),
                mechanism_work_j: DockingMechanism::work_j(state.auxiliary()),
                thrust_work_j: DockingMechanism::thrust_work_j(state.auxiliary()),
            },
            servicer: self.servicer_state(&frames),
            client: Self::client_state(&frames),
            elapsed_s: time_s,
            steps,
        })
    }
}
