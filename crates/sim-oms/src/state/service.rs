//! OMS Service state machine (Figure 6.1-2, Figure 6.1-3, Table 6.1-1).

use serde::{Deserialize, Serialize};
use sim_spacetime::{SimInstant, sim_instant_serde};

use crate::{OmsError, StatusPeriodSec, TransitionTrigger};

/// OMS Service operational states (Figure 6.1-2, Table 6.1-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ServiceState {
    /// Service is performing startup initialization.
    Initializing,
    /// Service is operating normally at full capability.
    Normal,
    /// Service is operating with reduced capability.
    Degraded,
    /// Service operation is temporarily suspended.
    Paused,
    /// Terminal failure state requiring external restart.
    Inoperable,
}

/// Deterministic OMS Service lifecycle state machine enforcing Figure 6.1-3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStateMachine {
    current: ServiceState,
    previous_before_pause: Option<ServiceState>,
    status_period: StatusPeriodSec,
    #[serde(with = "sim_instant_serde")]
    last_transition_at: SimInstant,
}

impl ServiceStateMachine {
    /// Initializes a new service state machine in [`ServiceState::Initializing`].
    #[must_use]
    pub const fn new(at: SimInstant, status_period: StatusPeriodSec) -> Self {
        Self {
            current: ServiceState::Initializing,
            previous_before_pause: None,
            status_period,
            last_transition_at: at,
        }
    }

    /// Returns the current [`ServiceState`].
    #[must_use]
    pub const fn state(&self) -> ServiceState {
        self.current
    }

    /// Returns the configured status period (`1..=600` s).
    #[must_use]
    pub const fn status_period(&self) -> StatusPeriodSec {
        self.status_period
    }

    /// Returns the master-clock timestamp of the most recent transition.
    #[must_use]
    pub const fn last_transition_at(&self) -> SimInstant {
        self.last_transition_at
    }

    /// Updates the configured status reporting period.
    pub fn set_status_period(&mut self, period: StatusPeriodSec) {
        self.status_period = period;
    }

    /// Returns `true` if `to` is allowed from `self.state()` under `trigger` per OMS Figure 6.1-3.
    #[must_use]
    pub fn can_transition(&self, to: ServiceState, trigger: TransitionTrigger) -> bool {
        use ServiceState::{Degraded, Initializing, Inoperable, Normal, Paused};
        use TransitionTrigger::{Automatic, Commanded, Fault};

        if self.current == Inoperable || to == self.current {
            return false;
        }
        if to == Inoperable {
            return true;
        }
        match (self.current, to, trigger) {
            (Initializing, Normal | Degraded | Paused, Automatic) => true,
            (Paused, Initializing, Commanded) => self.previous_before_pause == Some(Initializing),
            (Paused, Normal | Degraded, Commanded) => true,
            (Normal, Initializing, Automatic | Commanded) => true,
            (Normal, Paused, Commanded) => true,
            (Normal, Degraded, Automatic | Fault) => true,
            (Degraded, Initializing, Automatic | Commanded) => true,
            (Degraded, Paused, Commanded) => true,
            (Degraded, Normal, Automatic) => true,
            _ => false,
        }
    }

    /// Executes a transition to `to` at `at` under `trigger`, returning [`OmsError`] if forbidden.
    pub fn transition(
        &mut self,
        at: SimInstant,
        to: ServiceState,
        trigger: TransitionTrigger,
    ) -> Result<(), OmsError> {
        if !self.can_transition(to, trigger) {
            return Err(OmsError::InvalidServiceTransition {
                from: self.current,
                to,
                trigger,
            });
        }
        if to == ServiceState::Paused {
            self.previous_before_pause = Some(self.current);
        } else if self.current == ServiceState::Paused && to != ServiceState::Inoperable {
            self.previous_before_pause = None;
        }
        self.current = to;
        self.last_transition_at = at;
        Ok(())
    }
}
