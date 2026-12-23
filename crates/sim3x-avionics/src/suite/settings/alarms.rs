//! The alarms the pilot sets.

use serde::{Deserialize, Serialize};

/// Longest interval of the reminder to change tanks, minutes.
const LONGEST_TANK_MIN: u16 = 300;
/// What one touch changes that interval by, minutes.
const TANK_STEP_MIN: u16 = 5;
/// Longest time before a waypoint it is announced at, seconds.
const LONGEST_NOTICE_S: u16 = 600;
/// What one touch changes that time by, seconds.
const NOTICE_STEP_S: u16 = 5;

/// When the next waypoint is announced.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum NextWaypointAlarm {
    /// Never.
    Off,
    /// This far before it, nautical miles.
    Distance(f64),
    /// This long before it, seconds.
    Time(u16),
}

impl NextWaypointAlarm {
    /// `seconds` before the waypoint, after `steps` touches that make it longer, or shorter
    /// when negative.
    #[must_use]
    pub fn stepped(seconds: u16, steps: i16) -> u16 {
        stepped(seconds, steps, NOTICE_STEP_S, LONGEST_NOTICE_S)
    }
}

/// The alarms.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AlarmSetup {
    /// The destination is announced this far out, nautical miles.
    pub arrival_nm: Option<f64>,
    /// The next waypoint.
    pub next_waypoint: NextWaypointAlarm,
    /// Stored waypoints with a radius are announced.
    pub proximity: bool,
    /// Changing tanks is called for this often, minutes.
    pub fuel_tank_min: Option<u16>,
    /// Changing tanks is called for each time this much is used, gallons.
    pub fuel_tank_gal: Option<f64>,
    /// Airspaces are announced, one switch per class.
    pub airspace: [bool; 7],
}

impl Default for AlarmSetup {
    fn default() -> Self {
        Self {
            arrival_nm: Some(1.0),
            next_waypoint: NextWaypointAlarm::Time(15),
            proximity: true,
            fuel_tank_min: None,
            fuel_tank_gal: None,
            airspace: [true, true, true, true, true, false, false],
        }
    }
}

impl AlarmSetup {
    /// The interval between two reminders to change tanks, `steps` touches longer or
    /// shorter.
    #[must_use]
    pub fn tank_interval_stepped(minutes: u16, steps: i16) -> u16 {
        stepped(minutes, steps, TANK_STEP_MIN, LONGEST_TANK_MIN)
    }
}

/// The multiple of `step` that lies `steps` on from `now`, from one step to `most`.
fn stepped(now: u16, steps: i16, step: u16, most: u16) -> u16 {
    let whole = i32::from(now / step) + i32::from(steps);
    let last = i32::from(most / step);
    whole.clamp(1, last) as u16 * step
}
