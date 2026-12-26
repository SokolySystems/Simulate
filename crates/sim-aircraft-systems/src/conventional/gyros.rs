//! Rotor inertia and loss of erection on the conventional installation.

use sim_core::{TICKS_PER_SECOND as S, analog::auxiliary::Switches};

// MM 34-20-00 p 201, operation notes and handling precautions. Measure
// speed in coast ticks, so a sequence of small steps lands exactly at rest.
const COAST: u64 = 900 * S;
const VACUUM_RUN: u64 = 180 * S;
// Supplement 7 p 14 calls for run-up before clearing the turn flag.
// Neither it nor Supplement 13 specifies motor acceleration. Assume 30 s
// to rated speed from rest on each electric drive and flag until rated.
const MOTOR_RUN: u64 = 30 * S;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rotor {
    speed: u64,
}

impl Rotor {
    fn step(&mut self, dt: u64, drive: bool, warm: bool, run: u64) -> f32 {
        self.speed = if !drive {
            self.speed.saturating_sub(dt)
        } else if warm {
            COAST
        } else {
            (self.speed + dt.min(run) * (COAST / run)).min(COAST)
        };
        self.speed as f32 / COAST as f32
    }
}

/// Speed and validity of the independent drives. The ball has no electrical feed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gyros {
    /// Turn rotor speed as a fraction of normal, including coast.
    pub turn_speed: f32,
    /// Powered and up to speed.
    pub turn_ready: bool,
    /// Remote electric heading reference up to speed and available.
    pub heading_ready: bool,
    /// Fraction of normal horizon response, zero at the stopped indication.
    pub erection: f32,
}

/// Per-installation rotor state, included in the plant snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Rotors {
    initialized: bool,
    turn: Rotor,
    heading: Rotor,
    horizon: Rotor,
    coasting: bool,
    recovery: u64,
}

impl Rotors {
    /// Only a first sample of an already running flight may start at rated speed.
    pub(super) fn step(
        &mut self,
        dt: u64,
        running: bool,
        powered: bool,
        switches: Switches,
        suction: Option<f64>,
    ) -> Gyros {
        let warm = !self.initialized && dt == 0 && running;
        self.initialized = true;
        let turn = powered && !switches.failed_turn_feed;
        let heading = powered && switches.avionics && !switches.failed_heading;
        let turn_speed = self.turn.step(dt, turn, warm, MOTOR_RUN);
        self.heading.step(dt, heading, warm, MOTOR_RUN);
        let vacuum = suction.is_some_and(|v| (4.5..=5.5).contains(&v));
        let erection = self.horizon_response(dt, vacuum, warm);
        Gyros {
            turn_speed,
            turn_ready: turn && self.turn.speed == COAST,
            heading_ready: heading && self.heading.speed == COAST,
            erection,
        }
    }

    fn horizon_response(&mut self, dt: u64, vacuum: bool, warm: bool) -> f32 {
        // MM 34-20-00 p 201 D: interrupted run-down delays re-erection.
        // Assume the same recovery slope as a cold start, with a delay
        // proportional to residual spin. Never jump the indicated attitude.
        if vacuum && self.coasting && self.horizon.speed > 0 {
            self.recovery = self.horizon.speed / (COAST / VACUUM_RUN);
        }
        self.coasting = !vacuum;
        let elapsed = if vacuum {
            let delay = dt.min(self.recovery);
            self.recovery -= delay;
            dt - delay
        } else {
            self.recovery = 0;
            dt
        };
        self.horizon.step(elapsed, vacuum, warm, VACUUM_RUN)
    }
}

impl Gyros {
    /// Apply the drive response once to a fresh set of kinematic indications.
    /// The inclinometer and magnetic variation are independent of all three rotors.
    pub fn apply(self, panel: &mut sim_core::analog::Panel) {
        panel.turn_flag = !self.turn_ready;
        panel.coordinator_rad_s = panel.coordinator_rad_s.map(|rate| rate * self.turn_speed);
        if !self.heading_ready {
            panel.magnetic_rad = None;
        }
        if self.erection < 1. {
            // The manual specifies a changing then stationary indication, but
            // no direction of fall. Assume nose-down to the existing 20° display
            // stop. Quadratic sag keeps early drift small and accelerates the fall.
            let sag = (1. - self.erection).powi(2);
            panel.attitude_rad = panel.attitude_rad.map(|[roll, pitch]| {
                [
                    roll * (1. - sag),
                    pitch * (1. - sag) - 20_f32.to_radians() * sag,
                ]
            });
        }
    }
}
