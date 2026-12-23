//! What the crew does to the aircraft through the panel.

use serde::{Deserialize, Serialize};
use sim3x_avionics::command::Command;

/// What a hand on the panel asks of the aircraft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CrewAction {
    /// Something for the avionics.
    Command(Command),
    /// The autopilot disconnect button was pressed, or let go: pressing it takes the
    /// autopilot off, and holding it keeps the servos free.
    HoldDisconnect(bool),
}
