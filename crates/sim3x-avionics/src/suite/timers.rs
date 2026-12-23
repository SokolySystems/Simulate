//! The user timer, the flight timer and the tank timer.

use serde::{Deserialize, Serialize};

/// Ground speed or airspeed a flight begins at, knots.
const FLYING_KT: f64 = 35.0;
/// Seconds on the ground at low speed that end a flight.
const LANDED_S: f64 = 20.0;

/// The stopwatch.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Stopwatch {
    /// Time counted, seconds.
    pub elapsed_s: f64,
    /// It is running.
    pub running: bool,
}

/// Something the pilot does with a timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimerCommand {
    /// Starts the stopwatch.
    Start,
    /// Stops it.
    Stop,
    /// Zeroes and stops it.
    Reset,
    /// Zeroes the flight timer.
    ResetFlight,
}

/// The timers.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Timers {
    /// The stopwatch.
    pub user: Stopwatch,
    /// Time in flight, seconds.
    pub flight_s: f64,
    /// The aircraft is flying.
    pub flying: bool,
    /// Greatest ground speed, knots.
    pub top_speed_kt: f64,
    slow_s: f64,
}

/// What the timers follow.
#[derive(Debug, Clone, Copy)]
pub(super) struct Motion {
    pub(super) speed_kt: f64,
    pub(super) on_ground: bool,
}

impl Timers {
    pub(super) fn step(&mut self, motion: Motion, dt_s: f64) {
        if self.user.running {
            self.user.elapsed_s += dt_s;
        }
        self.top_speed_kt = self.top_speed_kt.max(motion.speed_kt);
        let moving = motion.speed_kt >= FLYING_KT;
        if !self.flying && moving && !motion.on_ground {
            self.flying = true;
            self.slow_s = 0.0;
        }
        if self.flying {
            self.flight_s += dt_s;
            self.slow_s = if motion.on_ground && !moving {
                self.slow_s + dt_s
            } else {
                0.0
            };
            self.flying = self.slow_s < LANDED_S;
        }
    }

    pub(super) fn command(&mut self, command: TimerCommand) {
        match command {
            TimerCommand::Start => self.user.running = true,
            TimerCommand::Stop => self.user.running = false,
            TimerCommand::Reset => self.user = Stopwatch::default(),
            TimerCommand::ResetFlight => self.flight_s = 0.0,
        }
    }
}
