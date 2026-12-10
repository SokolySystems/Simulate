//! Contact dynamics of a LIDS-lineage active docking ring capturing a passive
//! Soft Capture Mechanism (SCM): a three-body multibody model (servicer bus,
//! capture ring on six actuators, passive client spacecraft) built on `mbd`,
//! with guide-petal contact, magnetic soft capture, attenuation, retraction
//! and hook closure, and the interface loads they produce.

pub mod contact_conditions;
pub mod element;
pub mod frames;
pub mod guide_petal;
pub mod hard_capture;
pub mod hexapod;
pub mod interface_forces;
pub mod load_limits;
pub mod mechanism_sources;
pub mod mechanism_spec;
pub mod sequence;
pub mod simulation;
pub mod telemetry;
pub mod vehicle;

pub use contact_conditions::{
    CaseDirections, ContactCase, ContactEnvelope, states_at_first_contact, states_hard_mated,
};
pub use element::{DockingInputs, DockingMechanism, SequenceStatus};
pub use load_limits::{CaptureLoadCheck, FixityLoadCheck, InterfaceWrench, mated_interface_wrench};
pub use mechanism_spec::MechanismSpec;
pub use sequence::DockingPhase;
pub use simulation::{DockingOutcome, DockingSample, EnergyAudit, MomentumAudit, RunConfig};
pub use telemetry::{InterfaceSample, LoadPeaks, Peaks};
pub use vehicle::{BodyState, DockingBody, DockingModel};
