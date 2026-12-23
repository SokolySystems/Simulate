//! What the crew does to the aircraft through the panel.

use serde::{Deserialize, Serialize};
use sim3x_avionics::command::Command;
use sim3x_avionics::sensed::Yoke;

/// What a hand on the panel asks of the aircraft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CrewAction {
    /// Something for the avionics.
    Command(Command),
    /// The buttons on the yoke are now held like this.
    Hold(Yoke),
}
