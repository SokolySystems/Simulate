//! What of the systems of the aircraft flown is kept with a snapshot of the plant.

use std::fmt;

use sim_aircraft_systems::{InstalledSystems, Positions};
use sim_core::{AntiIceControls, CrewAction, CrewStationPort, SimInstant};

use super::{asked::Asking, crew::Unseen};

/// A fault to break or mend, from the instant it is switched at.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct FaultSwitch {
    pub(super) at: SimInstant,
    pub(super) id: String,
    pub(super) active: bool,
}

/// What of an aircraft's systems goes back with the plant when a flight is taken back.
pub(in crate::flight::plant_block) struct SavedSystems {
    pub(super) systems: Box<dyn InstalledSystems>,
    pub(super) positions: Positions,
    pub(super) port: CrewStationPort,
    /// Faults that wait for their instant.
    pub(super) faults: Vec<FaultSwitch>,
    /// The controls a hand has put at another detent since the systems last stepped.
    pub(super) unseen: Unseen,
    /// What the crew did with such a control since: it waits until the systems have seen
    /// where the control stands, so that a press shorter than their period is not lost.
    pub(super) waiting: Vec<CrewAction>,
    /// Mirror of actions queued in `port`, used to project upcoming positions before the
    /// next physics tick without mutating `port`.
    pub(super) queued_preview: Vec<(SimInstant, CrewAction)>,
    /// The instant the flight model's next step begins at.
    pub(super) at: SimInstant,
    /// Steps of the flight model before the systems' next step.
    pub(super) until_step: u64,
    /// The instant the systems last stepped at, on the aircraft as it was then.
    pub(super) stepped_at: SimInstant,
    /// What the systems' last step keeps free of ice.
    pub(super) protection: AntiIceControls,
    /// What installed avionics asked at their last step.
    pub(super) asked: Asking,
}

impl Clone for SavedSystems {
    fn clone(&self) -> Self {
        Self {
            systems: self.systems.copy(),
            positions: self.positions.clone(),
            port: self.port.clone(),
            faults: self.faults.clone(),
            unseen: self.unseen.clone(),
            waiting: self.waiting.clone(),
            queued_preview: self.queued_preview.clone(),
            at: self.at,
            until_step: self.until_step,
            stepped_at: self.stepped_at,
            protection: self.protection,
            asked: self.asked.clone(),
        }
    }
}

impl fmt::Debug for SavedSystems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SavedSystems")
            .field("positions", &self.positions)
            .field("port", &self.port)
            .field("faults", &self.faults)
            .field("waiting", &self.waiting)
            .field("at", &self.at)
            .field("until_step", &self.until_step)
            .field("stepped_at", &self.stepped_at)
            .field("protection", &self.protection)
            .field("asked", &self.asked)
            .finish_non_exhaustive()
    }
}
