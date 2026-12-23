//! The glass panel in the app: its pointer and wheel, the keys that stand for its knobs,
//! and what it exchanges with the tablet, the traffic receiver and the disk.

mod exchange;
#[cfg(not(target_arch = "wasm32"))]
mod link;
#[cfg(not(target_arch = "wasm32"))]
mod navdata;
mod sound;
#[cfg(test)]
mod tests;

use sim_glass::TouchPhase;
use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, NavCommand, Select};
use sim3x_avionics::suite::afcs::{AfcsKey, Lateral};
use sim3x_avionics::suite::nav::NavSource;
use sim3x_panel::{CrewAction, Panel, Shown};
use tracing::{debug, info};

use super::FlightApp;
use super::pointer::PointerDrag;
use crate::keyboard::CockpitAction;
pub(super) use exchange::GlassExchange;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use navdata::directories as panel_data;

/// The mouse, among the fingers on the panel.
const MOUSE: u32 = u32::MAX;
/// A turn of the heading bug or the altimeter setting by one key press.
const KEY_HEADING_DEG: i32 = 5;

impl FlightApp {
    /// Takes a press of the mouse if it is on the panel.
    pub(super) fn glass_pressed(&mut self) -> bool {
        let taken = self.glass_finger(MOUSE, TouchPhase::Down, self.cursor_px);
        if taken {
            self.hub.drag = Some(PointerDrag::Glass);
        }
        taken
    }

    pub(super) fn glass_dragged(&mut self, to: [f64; 2]) {
        self.glass_finger(MOUSE, TouchPhase::Move, to);
    }

    pub(super) fn glass_released(&mut self) {
        self.glass_finger(MOUSE, TouchPhase::Up, self.cursor_px);
    }

    /// Takes a finger if it is on the panel, or was put down there.
    pub(super) fn glass_touch(&mut self, id: u64, phase: TouchPhase, at: [f64; 2]) -> bool {
        // A panel has room for few fingers at a time, whose low bits differ.
        let id = (id & u64::from(u32::MAX >> 1)) as u32;
        let under_the_tablet = phase == TouchPhase::Down
            && (self.esc_menu.is_open()
                || self
                    .efb_chrome()
                    .is_some_and(|chrome| chrome.hit(at, self.surface_size()).is_some()));
        !under_the_tablet && self.glass_finger(id, phase, at)
    }

    fn glass_finger(&mut self, id: u32, phase: TouchPhase, at: [f64; 2]) -> bool {
        self.work_glass(|panel, shown| {
            panel
                .takes(id, phase, at)
                .then(|| panel.finger(id, phase, at, shown))
        })
    }

    /// Turns the knob under the cursor by the mouse wheel. Returns whether the cursor is
    /// on the panel.
    pub(super) fn glass_wheel(&mut self, rows: f64) -> bool {
        let at = self.cursor_px;
        self.work_glass(|panel, shown| panel.covers(at).then(|| panel.scroll(at, -rows, shown)))
    }

    /// Lets `hand` work the panel, and has the aircraft do what it asks for. Returns
    /// whether there is a panel and the hand was on it.
    fn work_glass(
        &mut self,
        hand: impl FnOnce(&mut Panel, Shown<'_>) -> Option<Vec<CrewAction>>,
    ) -> bool {
        let panel = self
            .cockpit_rig
            .as_mut()
            .and_then(|rig| rig.glass_panel_mut());
        let (Some(panel), Some((suite, database))) = (panel, self.flight.glass_in_use()) else {
            return false;
        };
        let Some(actions) = hand(panel, (suite, database)) else {
            return false;
        };
        for action in actions {
            self.flight.work_glass(action);
        }
        true
    }

    /// Does what a key of the keyboard stands for on the panel. Returns whether nothing
    /// else is to be done for it.
    pub(super) fn glass_key(&mut self, action: CockpitAction) -> bool {
        if self.flight.glass().is_none() {
            return false;
        }
        let select = match action {
            CockpitAction::ToggleAutopilot => {
                self.ask_glass(Command::Afcs(AfcsKey::Autopilot));
                return true;
            }
            CockpitAction::TogglePfd => {
                let rig = self.cockpit_rig.as_mut();
                if let Some(panel) = rig.and_then(|rig| rig.glass_panel_mut()) {
                    let size = panel.next_size();
                    info!(?size, "resized the glass panel");
                }
                return true;
            }
            CockpitAction::HeadingBugLeft => Select::TurnHeading(-KEY_HEADING_DEG),
            CockpitAction::HeadingBugRight => Select::TurnHeading(KEY_HEADING_DEG),
            CockpitAction::SyncHeadingBug => Select::HeadingToCurrent,
            CockpitAction::BaroDown => Select::TurnBaro(-1),
            CockpitAction::BaroUp => Select::TurnBaro(1),
            CockpitAction::SyncBaroQnh => Select::BaroForField,
            _ => return false,
        };
        self.ask_glass(Command::Select(select));
        false
    }

    /// Hands the tablet's autopilot over to the panel's, which flies the same route; a
    /// surface has one autopilot at a time.
    pub(super) fn hand_autopilot_to_glass(&mut self) {
        let Some(suite) = self.flight.glass() else {
            return;
        };
        if !self.efb_workspace.autopilot.is_engaged() {
            return;
        }
        let engaged = suite.afcs.engaged;
        self.efb_workspace.autopilot.disengage();
        self.efb_workspace.status_banner = "AUTOPILOT ON THE PANEL FLIES THE ROUTE".to_owned();
        self.share_route_with_glass();
        if !engaged {
            self.ask_glass(Command::Afcs(AfcsKey::Autopilot));
        }
        self.ask_glass(Command::Nav(NavCommand::Source(NavSource::Gps)));
        let follows = |suite: &Suite| suite.afcs.lateral == Lateral::Gps;
        if !self.flight.glass().is_some_and(follows) {
            self.ask_glass(Command::Afcs(AfcsKey::Nav));
        }
    }

    /// Has the panel's avionics do `command`; they tell the crew when they cannot.
    fn ask_glass(&mut self, command: Command) {
        if let Err(refusal) = self.flight.command_glass(command) {
            debug!(?refusal, "the panel refused a command");
        }
    }

    /// Gives the tablet's route to the panel or the panel's to the tablet, whichever was
    /// changed.
    fn share_route_with_glass(&mut self) {
        let shared =
            self.glass
                .share_route(&mut self.flight, &mut self.efb_workspace, &self.catalog);
        if shared {
            self.sync_efb_route_to_rig();
        }
    }

    /// Everything that passes between the panel and the rest of the app in one frame.
    pub(super) fn step_glass_panel(&mut self) {
        self.glass.sound.step(&self.flight);
        #[cfg(not(target_arch = "wasm32"))]
        self.glass.load_navdata(&mut self.flight);
        if self.flight.glass().is_none() {
            #[cfg(not(target_arch = "wasm32"))]
            self.glass.link.step(&mut self.flight);
            return;
        }
        self.share_route_with_glass();
        if let Some(rig) = &self.cockpit_rig {
            self.glass.hear_traffic(&mut self.flight, rig.supervisor());
        }
        self.work_glass(|panel, shown| Some(panel.held(shown)));
        #[cfg(not(target_arch = "wasm32"))]
        self.glass.link.step(&mut self.flight);
    }
}
