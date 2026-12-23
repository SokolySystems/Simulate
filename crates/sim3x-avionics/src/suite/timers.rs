//! The user timer, the flight timer and the log of flights.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// Ground speed or airspeed a flight begins at, knots.
const FLYING_KT: f64 = 35.0;
/// Seconds on the ground at low speed that end a flight.
const LANDED_S: f64 = 20.0;
/// Flights the log holds.
const FLIGHTS_KEPT: usize = 100;
/// Points of the flown track kept.
const TRACK_KEPT: usize = 2_000;
/// Distance between two points of the track, nautical miles.
const TRACK_STEP_NM: f64 = 0.1;

use crate::earth::LatLon;

/// The stopwatch.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Stopwatch {
    /// Time counted, seconds.
    pub elapsed_s: f64,
    /// It is running.
    pub running: bool,
}

/// Something the pilot does with a timer or a log.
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
    /// Records the flown track, or stops recording it.
    RecordTrack(bool),
    /// Forgets the flown track.
    ClearTrack,
    /// Takes a flight out of the log.
    DeleteFlight(usize),
}

/// A flight in the log.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Flight {
    /// When it began, seconds since 1970, once the time is known.
    pub began_utc_s: Option<f64>,
    /// How long it lasted, seconds.
    pub lasted_s: f64,
    /// Nearest airport where it began.
    pub from: String,
    /// Nearest airport where it ended.
    pub to: String,
    /// Distance flown, nautical miles.
    pub distance_nm: f64,
}

/// Timers and logs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timers {
    /// The stopwatch.
    pub user: Stopwatch,
    /// Time in flight, seconds.
    pub flight_s: f64,
    /// The aircraft is flying.
    pub flying: bool,
    /// The flown track, oldest first.
    pub track: Vec<LatLon>,
    /// The track is being recorded.
    pub recording: bool,
    /// The flights, latest first.
    pub flights: Vec<Flight>,
    /// The flight under way.
    pub current: Flight,
    /// Seconds since the tanks were last to be changed.
    pub tank_s: f64,
    /// Greatest ground speed, knots.
    pub top_speed_kt: f64,
    slow_s: f64,
    last_at: Option<LatLon>,
}

impl Default for Timers {
    fn default() -> Self {
        Self {
            user: Stopwatch::default(),
            flight_s: 0.0,
            flying: false,
            track: Vec::new(),
            recording: true,
            flights: Vec::new(),
            current: Flight::default(),
            tank_s: 0.0,
            top_speed_kt: 0.0,
            slow_s: 0.0,
            last_at: None,
        }
    }
}

/// What the timers follow.
#[derive(Debug, Clone, Copy)]
pub(super) struct Motion<'a> {
    pub(super) at: Option<LatLon>,
    pub(super) speed_kt: f64,
    pub(super) on_ground: bool,
    pub(super) utc_s: Option<f64>,
    pub(super) airport: Option<&'a str>,
}

impl Timers {
    pub(super) fn step(&mut self, motion: Motion<'_>, dt_s: f64) {
        if self.user.running {
            self.user.elapsed_s += dt_s;
        }
        self.top_speed_kt = self.top_speed_kt.max(motion.speed_kt);
        let airport = motion.airport.unwrap_or_default();
        let moving = motion.speed_kt >= FLYING_KT;
        if !self.flying && moving && !motion.on_ground {
            self.flying = true;
            self.slow_s = 0.0;
            self.tank_s = 0.0;
            self.current = Flight {
                began_utc_s: motion.utc_s,
                from: airport.to_owned(),
                ..Flight::default()
            };
        }
        if self.flying {
            self.fly(motion, moving, airport, dt_s);
        }
        self.trace(motion);
    }

    fn fly(&mut self, motion: Motion<'_>, moving: bool, airport: &str, dt_s: f64) {
        self.flight_s += dt_s;
        self.tank_s += dt_s;
        self.current.lasted_s += dt_s;
        self.current.distance_nm += motion.speed_kt * dt_s / 3_600.0;
        self.slow_s = if motion.on_ground && !moving {
            self.slow_s + dt_s
        } else {
            0.0
        };
        if self.slow_s >= LANDED_S {
            self.flying = false;
            let mut done = core::mem::take(&mut self.current);
            done.lasted_s -= self.slow_s;
            airport.clone_into(&mut done.to);
            self.flights.insert(0, done);
            self.flights.truncate(FLIGHTS_KEPT);
        }
    }

    fn trace(&mut self, motion: Motion<'_>) {
        let Some(at) = motion.at.filter(|_| self.recording) else {
            return;
        };
        let moved = self
            .last_at
            .is_none_or(|last| last.distance_nm(at) >= TRACK_STEP_NM);
        if moved {
            self.last_at = Some(at);
            self.track.push(at);
            if self.track.len() > TRACK_KEPT {
                // Every other point of the older half makes room for as long a flight
                // again.
                let half = self.track.len() / 2;
                let mut index = 0_usize;
                self.track.retain(|_| {
                    let keep = index >= half || index.is_multiple_of(2);
                    index = index.wrapping_add(1);
                    keep
                });
            }
        }
    }

    pub(super) fn command(&mut self, command: TimerCommand) {
        match command {
            TimerCommand::Start => self.user.running = true,
            TimerCommand::Stop => self.user.running = false,
            TimerCommand::Reset => self.user = Stopwatch::default(),
            TimerCommand::ResetFlight => self.flight_s = 0.0,
            TimerCommand::RecordTrack(on) => self.recording = on,
            TimerCommand::ClearTrack => {
                self.track.clear();
                self.last_at = None;
            }
            TimerCommand::DeleteFlight(index) if index < self.flights.len() => {
                self.flights.remove(index);
            }
            TimerCommand::DeleteFlight(_) => {}
        }
    }
}
