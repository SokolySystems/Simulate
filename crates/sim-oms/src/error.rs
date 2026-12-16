//! Typed error definitions for OMS Standard v2.5 validation, state transitions, and hardware ports.

use thiserror::Error;

use crate::{ServiceState, SubsystemState, TransitionTrigger};

/// Errors produced by OMS state machines, URI validation, aperture arbitration, or hardware ports.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OmsError {
    /// Attempted an illegal OMS Service state transition.
    #[error("invalid service state transition {from:?} -> {to:?} via {trigger:?}")]
    InvalidServiceTransition {
        /// Current service state.
        from: ServiceState,
        /// Requested target service state.
        to: ServiceState,
        /// Transition trigger kind.
        trigger: TransitionTrigger,
    },
    /// Attempted an illegal OMS Subsystem state transition.
    #[error("invalid subsystem state transition {from:?} -> {to:?} via {trigger:?}")]
    InvalidSubsystemTransition {
        /// Current subsystem state.
        from: SubsystemState,
        /// Requested target subsystem state.
        to: SubsystemState,
        /// Transition trigger kind.
        trigger: TransitionTrigger,
    },
    /// Status reporting period outside OMS 1..=600 s range (`STD-000321` / `STD-008670`).
    #[error("status reporting period {period_sec} s is outside OMS range 1..=600 s")]
    InvalidStatusPeriod {
        /// Provided status reporting period in seconds.
        period_sec: u16,
    },
    /// URI violated OMS Table 6.3-7 scheme or formatting rules (`STD-005001` / `STD-006938` / `STD-006942`).
    #[error("invalid OMS URI `{uri}`: {reason}")]
    InvalidUri {
        /// Raw URI string.
        uri: String,
        /// Validation failure explanation.
        reason: String,
    },
    /// Position report rate is outside allowed OMS §6.5.6 discrete frequencies.
    #[error("invalid position report rate {rate_milli_hz} mHz (detailed={detailed})")]
    InvalidPositionRateHz {
        /// Rate expressed in millihertz.
        rate_milli_hz: u32,
        /// Whether this rate is for `PositionReportDetailed` (`true`) or `PositionReport` (`false`).
        detailed: bool,
    },
    /// SAIF shared-aperture arbitration encountered an unresolvable conflict or unknown aperture.
    #[error("aperture conflict on `{aperture_id}`: {reason}")]
    ApertureConflict {
        /// Identifier of the shared RF aperture.
        aperture_id: String,
        /// Conflict description.
        reason: String,
    },
    /// An external or emulated FPGA/RF/link resource reported an execution error.
    #[error("hardware resource `{resource_id}` error: {detail}")]
    HardwareError {
        /// Resource identifier.
        resource_id: String,
        /// Failure detail.
        detail: String,
    },
}
