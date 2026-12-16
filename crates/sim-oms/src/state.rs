//! OMS Standard v2.5 Service and Subsystem state machines and status periodicity.

mod service;
mod subsystem;

use serde::{Deserialize, Serialize};

pub use service::{ServiceState, ServiceStateMachine};
pub use subsystem::{EraseStatus, SubsystemEraseMode, SubsystemState, SubsystemStateMachine};

use crate::OmsError;

/// How a state machine transition was initiated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TransitionTrigger {
    /// Automatic internal or power-on completion transition (OMS matrix A / A¹).
    Automatic,
    /// Explicit UCI commanded transition (OMS matrix A / A²).
    Commanded,
    /// Asynchronous fault / failure transition outside nominal commanded flow.
    Fault,
}

/// Validated status message reporting period in integer seconds (`1..=600`).
///
/// Enforces `RQMT STD-000321`, `STD-008666`, and `STD-008670`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StatusPeriodSec(u16);

impl StatusPeriodSec {
    /// Validates and constructs a status period in `[1, 600]` seconds.
    pub fn new(period_sec: u16) -> Result<Self, OmsError> {
        if !(1..=600).contains(&period_sec) {
            return Err(OmsError::InvalidStatusPeriod { period_sec });
        }
        Ok(Self(period_sec))
    }

    /// Returns the configured period in whole seconds.
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self.0
    }
}

impl Default for StatusPeriodSec {
    fn default() -> Self {
        Self(1)
    }
}
