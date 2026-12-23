//! What the pilot has selected: the bugs, the altimeter setting and the minimums.

use libm::{ceil, floor, round};
use serde::{Deserialize, Serialize};

use crate::earth::{wrap_180, wrap_360};

/// Standard altimeter setting, inches of mercury.
pub const STANDARD_INHG: f64 = 29.92;
/// Largest altitude that can be selected, feet.
const MAX_SELECTED_FT: f64 = 50_000.0;

/// A turn of the bug past this reverses the turn, degrees.
const REVERSAL_DEG: f64 = 330.0;

/// The pilot's selections.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Selections {
    /// Heading, or track in track mode, degrees magnetic.
    pub heading_deg: f64,
    /// Turn that brings the aircraft onto the bug, degrees, right positive. It passes 180
    /// when the bug was turned that far: a turn is flown the way the bug went.
    pub heading_turn_deg: f64,
    /// Altitude, feet.
    pub altitude_ft: f64,
    /// Altimeter setting, inches of mercury.
    pub baro_inhg: f64,
    /// Course for a navigation receiver, degrees magnetic, one per receiver.
    pub course_deg: [f64; 2],
    /// Minimum descent altitude, feet.
    pub minimums_ft: Option<f64>,
}

impl Default for Selections {
    fn default() -> Self {
        Self {
            heading_deg: 360.0,
            heading_turn_deg: 0.0,
            altitude_ft: 0.0,
            baro_inhg: STANDARD_INHG,
            course_deg: [360.0; 2],
            minimums_ft: None,
        }
    }
}

/// A heading as it is written: 1 to 360.
#[must_use]
pub fn compass(deg: f64) -> f64 {
    let whole = wrap_360(round(deg));
    if whole == 0.0 { 360.0 } else { whole }
}

impl Selections {
    /// Points the heading bug at `deg`, turning the shorter way.
    pub fn set_heading(&mut self, deg: f64) {
        self.heading_deg = compass(deg);
        self.heading_turn_deg = 0.0;
    }

    /// Turns the heading bug by `clicks` degrees.
    pub fn turn_heading(&mut self, clicks: i32) {
        let turned = f64::from(clicks);
        self.heading_deg = compass(self.heading_deg + turned);
        self.heading_turn_deg += turned;
    }

    /// Follows the aircraft, now on `now_deg`, toward the bug.
    pub(super) fn follow_heading(&mut self, now_deg: f64) {
        let short = wrap_180(self.heading_deg - now_deg);
        let turn = short + 360.0 * round((self.heading_turn_deg - short) / 360.0);
        self.heading_turn_deg = if turn.abs() > REVERSAL_DEG {
            short
        } else {
            turn
        };
    }

    /// Selects the altitude `ft`.
    pub fn set_altitude(&mut self, ft: f64) {
        self.altitude_ft = ft.clamp(-1_000.0, MAX_SELECTED_FT);
    }

    /// Turns the altitude selector by `clicks` hundreds of feet, landing on hundreds.
    pub fn turn_altitude(&mut self, clicks: i32) {
        let hundreds = self.altitude_ft / 100.0;
        let on_grid = (hundreds - round(hundreds)).abs() < 1e-6;
        let from = match (on_grid, clicks > 0) {
            (true, _) => round(hundreds),
            (false, true) => floor(hundreds),
            (false, false) => ceil(hundreds),
        };
        self.set_altitude((from + f64::from(clicks)) * 100.0);
    }

    /// Sets the altimeter to `inhg` inches of mercury.
    pub fn set_baro(&mut self, inhg: f64) {
        self.baro_inhg = (round(inhg * 100.0) / 100.0).clamp(27.5, 31.5);
    }

    /// Turns the altimeter knob by `clicks` hundredths of an inch.
    pub fn turn_baro(&mut self, clicks: i32) {
        self.set_baro(self.baro_inhg + f64::from(clicks) * 0.01);
    }

    /// Selects the course of receiver `receiver`.
    pub fn set_course(&mut self, receiver: usize, deg: f64) {
        if let Some(course) = self.course_deg.get_mut(receiver) {
            *course = compass(deg);
        }
    }
}
