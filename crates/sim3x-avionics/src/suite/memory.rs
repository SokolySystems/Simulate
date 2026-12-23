//! What the unit remembers while it has no power.

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use super::Suite;
use super::engine::EngineLog;
use super::fms::{Fms, PlanMemory};
use super::load::Load;
use super::logs::Logs;
use super::proximity::Proximity;
use super::radios::Radios;
use super::settings::{DisplaySetup, Settings};
use crate::aircraft::Aircraft;
use crate::navdata::NavDb;

/// Nearer to its last waypoint than this a flight plan has been flown, nautical miles.
const ARRIVED_NM: f64 = 2.0;

/// What survives without power: the host keeps it, in whatever form it likes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    /// What the pilot has set up.
    pub settings: Settings,
    /// The flight plans and the waypoints.
    pub plans: PlanMemory,
    /// The radios.
    pub radios: Radios,
    /// The load.
    pub load: Load,
    /// The fuel and the meters.
    pub engine: EngineLog,
    /// The flights and the tracks.
    pub logs: Logs,
    /// The waypoints with circles round them.
    pub proximity: Proximity,
    /// Messages about vertical navigation are given.
    pub vertical_messages: bool,
}

impl Suite {
    /// What is to be kept should the power go now.
    #[must_use]
    pub fn memory(&self) -> Memory {
        Memory {
            settings: self.settings.clone(),
            plans: self.fms.memory(self.has_arrived()),
            radios: self.radios.clone(),
            load: self.load.clone(),
            engine: self.engine.log(),
            logs: self.logs.clone(),
            proximity: self.proximity.clone(),
            vertical_messages: self.vnav.messages,
        }
    }

    /// The avionics of `aircraft` as power is applied again, with what was kept.
    #[must_use]
    pub fn remembering(aircraft: Aircraft, memory: Memory, db: &dyn NavDb) -> Self {
        let mut suite = Self::new(aircraft);
        let (fms, lost) = Fms::remembering(memory.plans, db);
        suite.fms = fms;
        if lost {
            let told = "Procedures not in the database were taken out of flight plans";
            suite.alerts.tell(told, 0.0);
        }
        suite.settings = started(memory.settings);
        suite.radios = Radios {
            transponder: memory
                .radios
                .transponder
                .restarted(suite.radios.transponder.mode),
            ..memory.radios
        };
        if memory.load.stations_lb.len() == suite.load.stations_lb.len() {
            suite.load = memory.load;
        }
        if memory.engine.is_sound() {
            suite.engine.restore(&memory.engine);
        }
        suite.logs = memory.logs.sound();
        suite.proximity = memory.proximity.sound();
        suite.vnav.messages = memory.vertical_messages;
        suite
    }

    /// The aircraft has landed where the active flight plan ends.
    fn has_arrived(&self) -> bool {
        if self.timers.flying {
            return false;
        }
        let Some((fix, leg)) = self.sensed.gps.zip(self.fms.leg.as_ref()) else {
            return false;
        };
        let near = fix.at.distance_nm(leg.to.point.at) < ARRIVED_NM;
        self.fms.landing() == Some(0) && near
    }
}

/// The settings a unit starts with: the light and the traffic alerts are as when it was new,
/// whatever they were.
fn started(kept: Settings) -> Settings {
    let mut settings = kept;
    settings.display.backlight = DisplaySetup::default().backlight;
    settings.hazards.traffic.alerts = true;
    settings
}
