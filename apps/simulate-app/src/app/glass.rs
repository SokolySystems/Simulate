//! The glass panel in the app: its pointer and wheel, the keys that stand for its knobs,
//! and what it exchanges with the tablet, the traffic receiver and the disk.

mod exchange;
#[cfg(not(target_arch = "wasm32"))]
mod navdata;
#[cfg(test)]
mod tests;

use sim_glass::TouchPhase;
use sim3x::command::{Command, Select};
use sim3x::face::Worked;
use sim3x::suite::afcs::{AfcsKey, Lateral};
use tracing::info;

use super::FlightApp;
use super::pointer::PointerDrag;
use crate::keyboard::CockpitAction;
pub(super) use exchange::GlassExchange;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) use navdata::directories as navdata_directories;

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
        let Some(panel) = self
            .cockpit_rig
            .as_mut()
            .and_then(|rig| rig.glass_panel_mut())
        else {
            return false;
        };
        if !panel.takes(id, phase, at) {
            return false;
        }
        let worked = panel.finger(id, phase, at);
        self.work_glass(worked);
        true
    }

    /// Turns the knob under the cursor by the mouse wheel. Returns whether the cursor is
    /// on the panel.
    pub(super) fn glass_wheel(&mut self, rows: f64) -> bool {
        let at = self.cursor_px;
        let Some(panel) = self
            .cockpit_rig
            .as_mut()
            .and_then(|rig| rig.glass_panel_mut())
            .filter(|panel| panel.covers(at))
        else {
            return false;
        };
        let worked = panel.scroll(at, -rows);
        self.work_glass(worked);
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
                self.flight.command_glass(Command::Afcs(AfcsKey::Autopilot));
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
        self.flight.command_glass(Command::Select(select));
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
        if !engaged {
            self.flight.command_glass(Command::Afcs(AfcsKey::Autopilot));
        }
        self.glass.follow_route = true;
    }

    /// Presses NAV for a route the panel was just given, once it has guidance along it.
    fn follow_route_on_glass(&mut self) {
        let Some(suite) = self.flight.glass().filter(|_| self.glass.follow_route) else {
            return;
        };
        if suite.fms.guidance.is_none() && !suite.fms.plan.points.is_empty() {
            return;
        }
        let follows = suite.afcs.lateral == Lateral::Gps;
        self.glass.follow_route = false;
        if !follows {
            self.flight.command_glass(Command::Afcs(AfcsKey::Nav));
        }
    }

    /// Everything that passes between the panel and the rest of the app in one frame.
    pub(super) fn step_glass_panel(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.glass.load_navdata(&mut self.flight);
        if self.flight.glass().is_none() {
            return;
        }
        if self
            .glass
            .share_route(&mut self.flight, &mut self.efb_workspace, &self.catalog)
        {
            self.sync_efb_route_to_rig();
        }
        self.follow_route_on_glass();
        let Some(rig) = self.cockpit_rig.as_mut() else {
            return;
        };
        self.glass.hear_traffic(&mut self.flight, rig.supervisor());
        let held = rig.glass_panel_mut().and_then(|panel| panel.held());
        self.work_glass(held);
    }

    fn work_glass(&mut self, worked: Option<Worked>) {
        let Some(worked) = worked else {
            return;
        };
        match worked {
            Worked::Autopilot(key) => self.flight.command_glass(Command::Afcs(key)),
            Worked::Disconnect(held) => {
                if held {
                    let key = Command::Afcs(AfcsKey::Disconnect);
                    self.flight.command_glass(key);
                }
                self.flight.hold_glass_disconnect(held);
            }
            Worked::Display(input) => {
                let panel = self
                    .cockpit_rig
                    .as_mut()
                    .and_then(|rig| rig.glass_panel_mut());
                let commands = match (panel, self.flight.glass_in_use()) {
                    (Some(panel), Some((suite, database))) => panel.handle(&input, suite, database),
                    _ => Vec::new(),
                };
                for command in commands {
                    self.flight.command_glass(command);
                }
            }
        }
    }
}
