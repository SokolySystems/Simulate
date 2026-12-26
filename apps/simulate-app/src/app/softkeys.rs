//! Shift with F1 to F12: the softkeys of the display that the crew points at, or of its
//! first display. Without Shift the same keys belong to the simulator.

use std::collections::BTreeMap;

use sim_aircraft_systems::ControlId;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use super::FlightApp;
use crate::flight::Flight;

/// The softkeys that keys of the keyboard hold in.
#[derive(Debug, Default)]
pub(super) struct Softkeys {
    held: BTreeMap<u8, ControlId>,
}

/// What a function key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stroke {
    /// Which function key, counted from one.
    number: u8,
    pressed: bool,
    /// The keyboard repeats a key that is held.
    repeat: bool,
    shift: bool,
}

const fn function_key(code: KeyCode) -> Option<u8> {
    Some(match code {
        KeyCode::F1 => 1,
        KeyCode::F2 => 2,
        KeyCode::F3 => 3,
        KeyCode::F4 => 4,
        KeyCode::F5 => 5,
        KeyCode::F6 => 6,
        KeyCode::F7 => 7,
        KeyCode::F8 => 8,
        KeyCode::F9 => 9,
        KeyCode::F10 => 10,
        KeyCode::F11 => 11,
        KeyCode::F12 => 12,
        _ => return None,
    })
}

impl Softkeys {
    /// Does what `stroke` means for the avionics of `flight`, whose unit `pointed` the crew
    /// points at. Returns whether nothing else is to be done for it. A softkey stays in until
    /// its key comes up, whatever becomes of Shift meanwhile.
    fn stroke(&mut self, flight: &mut Flight, stroke: Stroke, pointed: Option<&str>) -> bool {
        let Stroke {
            number,
            pressed,
            repeat,
            shift,
        } = stroke;
        if pressed && repeat && self.held.contains_key(&number) {
            return true;
        }
        if let Some(held) = self.held.remove(&number) {
            flight.hold_key(held, false);
            if !pressed {
                return true;
            }
        }
        if !pressed || !shift {
            return false;
        }
        let Some(softkey) = flight.softkey(number, pointed) else {
            return false;
        };
        if !repeat {
            flight.hold_key(softkey, true);
            self.held.insert(number, softkey);
        }
        true
    }
}

impl FlightApp {
    /// Takes a function key that works a softkey. The hub has these keys while it is open.
    pub(super) fn softkey_input(&mut self, event: &KeyEvent) -> bool {
        let PhysicalKey::Code(code) = event.physical_key else {
            return false;
        };
        let Some(number) = function_key(code) else {
            return false;
        };
        let stroke = Stroke {
            number,
            pressed: event.state == ElementState::Pressed,
            repeat: event.repeat,
            shift: self.hub.shift && !self.esc_menu.is_open(),
        };
        let pointed = self.pointed_unit();
        let softkeys = &mut self.cockpit_3d.softkeys;
        softkeys.stroke(&mut self.flight, stroke, pointed.as_deref())
    }

    /// The unit the crew points at: the one whose control, or whose screen, is the nearest
    /// thing under the cursor.
    fn pointed_unit(&self) -> Option<String> {
        if !self.cockpit_in_reach() {
            return None;
        }
        let ray = self.cockpit_3d_ray(self.cursor_px)?;
        let screen = self
            .cockpit_rig
            .as_ref()
            .and_then(|rig| rig.screen_at(&self.flight, ray));
        match (self.cockpit_3d_unit(ray), screen) {
            (Some((unit, at_m)), Some((_, screen_m))) if at_m <= screen_m => Some(unit),
            (unit, screen) => Some(screen.or(unit)?.0),
        }
    }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests;
