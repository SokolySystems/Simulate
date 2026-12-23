//! What the mode annunciator says about the autopilot itself.

use super::{Afcs, Disconnect};

/// The state of the autopilot, the gravest first where several hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutopilotStatus {
    /// The servos test themselves before the flight.
    Testing,
    /// It disconnected itself, and the crew has not acknowledged it.
    Failed,
    /// Neither the director nor the autopilot can work.
    NoDirector,
    /// The crew disconnected it a moment ago.
    Disengaged,
    /// The autopilot cannot engage; the director works.
    NoAutopilot,
    /// It flies the aircraft.
    Engaged,
    /// It is off, and ready.
    Off,
}

/// The state of the yaw damper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YawDamperStatus {
    /// It disconnected itself, and the crew has not acknowledged it.
    Failed,
    /// The crew turned it off a moment ago.
    Disengaged,
    /// It works.
    Engaged,
    /// It is off, or there is none.
    Off,
}

impl Afcs {
    /// The state of the autopilot.
    #[must_use]
    pub const fn status(&self) -> AutopilotStatus {
        match self.disconnect {
            _ if self.testing => AutopilotStatus::Testing,
            Some(Disconnect::Automatic) => AutopilotStatus::Failed,
            _ if !self.attitude_valid => AutopilotStatus::NoDirector,
            Some(Disconnect::Manual(_)) => AutopilotStatus::Disengaged,
            None if !self.servos_ready => AutopilotStatus::NoAutopilot,
            None if self.engaged => AutopilotStatus::Engaged,
            None => AutopilotStatus::Off,
        }
    }

    /// The state of the yaw damper.
    #[must_use]
    pub const fn yaw_status(&self) -> YawDamperStatus {
        match self.yaw_disconnect {
            Some(Disconnect::Automatic) => YawDamperStatus::Failed,
            Some(Disconnect::Manual(_)) => YawDamperStatus::Disengaged,
            None if self.yaw_damper => YawDamperStatus::Engaged,
            None => YawDamperStatus::Off,
        }
    }
}
