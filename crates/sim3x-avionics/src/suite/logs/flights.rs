//! The log of flights.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::refusal::Refusal;

use super::Progress;
use super::trail::{Trail, TrailPoint};

/// Flights the log holds.
pub const FLIGHTS_KEPT: usize = 50;
/// A stop shorter than this belongs to the flight, seconds.
const BRIEF_STOP_S: f64 = 600.0;
/// Places kept of each flight's path. A longer path has fewer in it, never more.
const PATH_KEPT: usize = 160;
/// Distance between two places of the path at first, nautical miles.
const PATH_STEP_NM: f64 = 0.1;

/// A flight in the log.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Flight {
    /// When the engine was started for it, seconds since 1970, once the time is known.
    pub began_utc_s: Option<f64>,
    /// When it was stopped.
    pub ended_utc_s: Option<f64>,
    /// How long the engine ran, seconds.
    pub lasted_s: f64,
    /// Nearest airport where it began.
    pub from: String,
    /// Nearest airport where it ended; empty while it is under way.
    pub to: String,
    /// Distance covered, nautical miles.
    pub distance_nm: f64,
    /// The path.
    pub path: Trail,
    /// Distance between two places of the path, nautical miles.
    path_step_nm: f64,
    /// Distance covered since the last place of the path, nautical miles.
    since_place_nm: f64,
    /// It has left the ground.
    airborne: bool,
}

impl Flight {
    fn follow(&mut self, progress: &Progress<'_>, dt_s: f64) {
        let covered = progress.speed_kt * dt_s / 3_600.0;
        self.lasted_s += dt_s;
        self.distance_nm += covered;
        self.since_place_nm += covered;
        self.airborne |= progress.flying;
        self.began_utc_s = self.began_utc_s.or(progress.utc_s);
        if self.from.is_empty() {
            progress
                .airport
                .unwrap_or_default()
                .clone_into(&mut self.from);
        }
        if self.path.is_empty() || self.since_place_nm >= self.path_step_nm {
            self.place(progress);
        }
    }

    fn place(&mut self, progress: &Progress<'_>) {
        let Some(at) = progress.at else { return };
        self.since_place_nm = 0.0;
        self.path.push(TrailPoint {
            at,
            utc_s: progress.utc_s.unwrap_or_default(),
        });
        if self.path.len() > PATH_KEPT {
            self.path = self.path.thinned();
            self.path_step_nm *= 2.0;
        }
    }
}

/// The log of flights.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FlightLog {
    /// The flights that have ended, latest first.
    pub flights: Vec<Flight>,
    /// The flight under way.
    pub current: Option<Flight>,
    /// Times are shown in hours and minutes instead of tenths of an hour.
    pub hours_and_minutes: bool,
    /// Seconds since the latest flight ended, while the time of day does not tell.
    stopped_s: f64,
}

impl FlightLog {
    /// Takes out what no unit has written.
    pub(super) fn keep_sound(&mut self) {
        let sound = |flight: &Flight| {
            let kept = [
                flight.lasted_s,
                flight.distance_nm,
                flight.path_step_nm,
                flight.since_place_nm,
            ];
            kept.iter().all(|value| value.is_finite()) && flight.path.is_sound()
        };
        self.flights.retain(sound);
        self.flights.truncate(FLIGHTS_KEPT);
        self.current = self.current.take().filter(sound);
    }

    /// The flight in line `index` of the list, which the one under way heads.
    #[must_use]
    pub fn listed(&self, index: usize) -> Option<&Flight> {
        self.current.iter().chain(&self.flights).nth(index)
    }

    /// Takes the flight in line `index` of the list out. What follows of a flight under way
    /// is recorded as another.
    pub(super) fn delete(&mut self, index: usize) -> Result<(), Refusal> {
        self.listed(index).ok_or(Refusal::NoSuchItem)?;
        match (self.current.take(), index.checked_sub(1)) {
            (Some(_), None) => {}
            (Some(current), Some(filed)) => {
                self.current = Some(current);
                self.flights.remove(filed);
            }
            (None, _) => {
                self.flights.remove(index);
            }
        }
        Ok(())
    }

    /// Takes every flight out.
    pub(super) fn clear(&mut self) {
        self.current = None;
        self.flights.clear();
    }

    pub(super) fn step(&mut self, progress: &Progress<'_>, dt_s: f64) {
        self.stopped_s += dt_s;
        if !progress.engine_runs {
            if let Some(flight) = self.current.take() {
                self.end(flight, progress);
            }
            return;
        }
        if self.current.is_none() {
            self.current = Some(self.resumed(progress).unwrap_or(Flight {
                path_step_nm: PATH_STEP_NM,
                ..Flight::default()
            }));
        }
        if let Some(flight) = &mut self.current {
            flight.follow(progress, dt_s);
        }
    }

    /// The latest flight, if the engine was stopped for a moment only.
    fn resumed(&mut self, progress: &Progress<'_>) -> Option<Flight> {
        let ended = self.flights.first()?.ended_utc_s;
        let stopped_s = match (progress.utc_s, ended) {
            (Some(now), Some(ended)) => now - ended,
            _ => self.stopped_s,
        };
        if !(0.0..BRIEF_STOP_S).contains(&stopped_s) {
            return None;
        }
        let mut flight = self.flights.remove(0);
        flight.to.clear();
        flight.ended_utc_s = None;
        Some(flight)
    }

    /// Puts a flight that is over in the log. An engine run on the ground is no flight.
    fn end(&mut self, mut flight: Flight, progress: &Progress<'_>) {
        if !flight.airborne {
            return;
        }
        flight.place(progress);
        flight.ended_utc_s = progress.utc_s;
        progress
            .airport
            .unwrap_or_default()
            .clone_into(&mut flight.to);
        self.stopped_s = 0.0;
        self.flights.insert(0, flight);
        self.flights.truncate(FLIGHTS_KEPT);
    }
}

impl Flight {
    /// Its route as the list shows it: `KOJC-KMCI`, or `KOJC-___` while under way.
    #[must_use]
    pub fn route(&self) -> String {
        let named = |ident: &str| if ident.is_empty() { "___" } else { ident }.to_owned();
        let mut route = named(&self.from);
        route.push('-');
        route.push_str(&named(&self.to));
        route
    }
}
