//! OMS Subsystem state machine (Figure 6.2-2, Figure 6.2-3, §6.2.3.1 Erase/Zeroize).

use serde::{Deserialize, Serialize};
use sim_spacetime::{SimInstant, sim_instant_serde};

use crate::{OmsError, StatusPeriodSec, TransitionTrigger};

/// OMS Subsystem operational states (Figure 6.2-2, Table 6.2-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SubsystemState {
    /// No primary power applied.
    Unpowered,
    /// Power connected but subsystem logically off.
    Off,
    /// Pre-initialization hardware warm-up / boot checks.
    PreInitialization,
    /// Software/firmware initialization and BIT.
    Initialization,
    /// Ready in low-power non-radiating standby.
    Standby,
    /// Actively operating (full Rx/Tx or nominal mode).
    Operate,
    /// Operating in receive-only / passive mode.
    OperateRxOnly,
    /// Operating in transmit-only mode.
    OperateTxOnly,
    /// Executing calibration routine.
    Calibration,
    /// Executing Initiated Built-In Test (IBIT).
    InitiatedBit,
    /// Maintenance / diagnostic mode.
    Maintenance,
    /// Degraded operational state due to partial fault or thermal derating.
    Degraded,
    /// Terminal shutdown state requiring power cycle to exit.
    Shutdown,
    /// Hardware not installed on this configuration.
    NotInstalled,
}

/// OMS Subsystem security erase / zeroize modes (§6.2.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SubsystemEraseMode {
    /// Classified Data Erase (CDE).
    ClassifiedDataErase,
    /// Cryptographic key zeroization.
    Zeroize,
    /// Both Classified Data Erase and key zeroization.
    CdeAndZeroize,
    /// Permanent physical/logical disablement.
    Disable,
}

/// Execution progress of an OMS Erase/Zeroize command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EraseStatus {
    /// No erase requested.
    Idle,
    /// Erase operation currently executing.
    Processing,
    /// Erase completed successfully.
    Completed,
    /// Erase failed or hardware tamper fault occurred.
    Failed,
}

/// Deterministic OMS Subsystem lifecycle state machine enforcing Figure 6.2-3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubsystemStateMachine {
    current: SubsystemState,
    status_period: StatusPeriodSec,
    erase_status: EraseStatus,
    last_erase_mode: Option<SubsystemEraseMode>,
    #[serde(with = "sim_instant_serde")]
    last_transition_at: SimInstant,
}

impl SubsystemStateMachine {
    /// Creates a new subsystem state machine at `initial` (typically `Unpowered` or `Off`).
    #[must_use]
    pub const fn new(
        initial: SubsystemState,
        at: SimInstant,
        status_period: StatusPeriodSec,
    ) -> Self {
        Self {
            current: initial,
            status_period,
            erase_status: EraseStatus::Idle,
            last_erase_mode: None,
            last_transition_at: at,
        }
    }

    /// Returns the current [`SubsystemState`].
    #[must_use]
    pub const fn state(&self) -> SubsystemState {
        self.current
    }

    /// Returns the configured status period (`1..=600` s).
    #[must_use]
    pub const fn status_period(&self) -> StatusPeriodSec {
        self.status_period
    }

    /// Returns current security erase execution status.
    #[must_use]
    pub const fn erase_status(&self) -> EraseStatus {
        self.erase_status
    }

    /// Returns the most recently requested erase mode, if any.
    #[must_use]
    pub const fn last_erase_mode(&self) -> Option<SubsystemEraseMode> {
        self.last_erase_mode
    }

    /// Returns `true` if `to` is allowed from `self.current` under `trigger`.
    #[must_use]
    pub fn can_transition(&self, to: SubsystemState, trigger: TransitionTrigger) -> bool {
        use SubsystemState::{
            Calibration, Degraded, Initialization, InitiatedBit, Maintenance, NotInstalled, Off,
            Operate, OperateRxOnly, OperateTxOnly, PreInitialization, Shutdown, Standby, Unpowered,
        };
        use TransitionTrigger::{Automatic, Commanded, Fault};

        if to == self.current || matches!(self.current, NotInstalled | Shutdown) {
            return false;
        }
        if trigger == Fault {
            return matches!(to, Degraded | Shutdown)
                && !matches!(self.current, Unpowered | Off | PreInitialization);
        }
        matches!(
            (self.current, to, trigger),
            (Unpowered, Off | PreInitialization, Automatic)
                | (Off, PreInitialization, Automatic | Commanded)
                | (PreInitialization, Initialization, Automatic)
                | (PreInitialization, Shutdown, Automatic | Commanded)
                | (Initialization, Standby, Automatic | Commanded)
                | (Initialization, Degraded, Automatic)
                | (Initialization, Shutdown, Automatic | Commanded)
                | (
                    Standby
                        | Operate
                        | OperateRxOnly
                        | OperateTxOnly
                        | Calibration
                        | InitiatedBit
                        | Maintenance,
                    Degraded,
                    Automatic,
                )
                | (
                    Standby
                        | Operate
                        | OperateRxOnly
                        | OperateTxOnly
                        | Calibration
                        | InitiatedBit
                        | Maintenance,
                    PreInitialization
                        | Standby
                        | Operate
                        | OperateRxOnly
                        | OperateTxOnly
                        | Shutdown,
                    Automatic | Commanded,
                )
                | (
                    Standby
                        | Operate
                        | OperateRxOnly
                        | OperateTxOnly
                        | Calibration
                        | InitiatedBit
                        | Maintenance,
                    Initialization | Calibration | InitiatedBit | Maintenance,
                    Commanded,
                )
                | (
                    Degraded,
                    PreInitialization
                        | Initialization
                        | Standby
                        | Operate
                        | OperateRxOnly
                        | OperateTxOnly
                        | Calibration
                        | InitiatedBit
                        | Maintenance,
                    Commanded,
                )
                | (Degraded, Shutdown, Automatic | Commanded)
        )
    }

    /// Transitions to `to` at `at` under `trigger`, returning [`OmsError`] if forbidden.
    pub fn transition(
        &mut self,
        at: SimInstant,
        to: SubsystemState,
        trigger: TransitionTrigger,
    ) -> Result<(), OmsError> {
        if !self.can_transition(to, trigger) {
            return Err(OmsError::InvalidSubsystemTransition {
                from: self.current,
                to,
                trigger,
            });
        }
        self.current = to;
        self.last_transition_at = at;
        Ok(())
    }

    /// Models an external physical power cycle from [`SubsystemState::Shutdown`] or [`SubsystemState::Off`] back to [`SubsystemState::Unpowered`].
    pub fn power_cycle(&mut self, at: SimInstant) -> Result<(), OmsError> {
        if self.current == SubsystemState::NotInstalled {
            return Err(OmsError::InvalidSubsystemTransition {
                from: self.current,
                to: SubsystemState::Unpowered,
                trigger: TransitionTrigger::Commanded,
            });
        }
        self.current = SubsystemState::Unpowered;
        self.last_transition_at = at;
        Ok(())
    }

    /// Starts an OMS Classified Data Erase / Zeroize operation (§6.2.3.1).
    pub fn request_erase(&mut self, mode: SubsystemEraseMode) -> Result<(), OmsError> {
        if matches!(
            self.current,
            SubsystemState::Unpowered | SubsystemState::NotInstalled
        ) {
            return Err(OmsError::HardwareError {
                resource_id: String::from("subsystem"),
                detail: format!("cannot execute erase {mode:?} in state {:?}", self.current),
            });
        }
        self.last_erase_mode = Some(mode);
        self.erase_status = EraseStatus::Processing;
        Ok(())
    }

    /// Completes an in-progress security erase / zeroize operation.
    pub fn complete_erase(&mut self, success: bool) {
        self.erase_status = if success {
            EraseStatus::Completed
        } else {
            EraseStatus::Failed
        };
    }
}
