//! What the avionics write down of the flying: the log of flights and the track.

pub mod flights;
pub mod track;
pub mod trail;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::refusal::{LogRefusal, Refusal};

use super::settings::TrackSetup;
use flights::FlightLog;
use track::{TrackCommand, TrackLog, TrackPart};

/// Something the pilot does with the logs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LogCommand {
    /// Takes the flight in a line of the list out of the log.
    DeleteFlight(usize),
    /// Takes every flight out of the log.
    DeleteFlights,
    /// Shows flight times in hours and minutes, or in tenths of an hour.
    HoursAndMinutes(bool),
    /// Works the track log.
    Track(TrackCommand),
}

/// The logs, which outlast the power.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Logs {
    /// The flights.
    pub flights: FlightLog,
    /// The flown track and the saved ones.
    pub track: TrackLog,
}

/// What the logs follow.
#[derive(Debug, Clone, Copy)]
pub(super) struct Progress<'a> {
    pub(super) at: Option<LatLon>,
    pub(super) speed_kt: f64,
    pub(super) track_deg: f64,
    pub(super) utc_s: Option<f64>,
    /// The nearest airport.
    pub(super) airport: Option<&'a str>,
    /// The engine hours run.
    pub(super) engine_runs: bool,
    /// The aircraft is in the air.
    pub(super) flying: bool,
}

impl Logs {
    /// Without what no unit has written: what kept the logs may have damaged them.
    pub(super) fn sound(mut self) -> Self {
        self.flights.keep_sound();
        self.track.keep_sound();
        self
    }

    pub(super) fn step(&mut self, progress: &Progress<'_>, setup: &TrackSetup, dt_s: f64) {
        self.flights.step(progress, dt_s);
        self.track.step(progress, setup, dt_s);
    }

    pub(super) fn command(
        &mut self,
        command: LogCommand,
        now_s: Option<f64>,
    ) -> Result<(), Refusal> {
        match command {
            LogCommand::DeleteFlight(index) => self.flights.delete(index)?,
            LogCommand::DeleteFlights => self.flights.clear(),
            LogCommand::HoursAndMinutes(on) => self.flights.hours_and_minutes = on,
            LogCommand::Track(TrackCommand::Save(part)) => {
                let window = self.window(part, now_s)?;
                self.track.save(window)?;
            }
            LogCommand::Track(track) => self.track.command(track)?,
        }
        Ok(())
    }

    /// The times between which `part` of the track was flown, seconds since 1970.
    fn window(&self, part: TrackPart, now_s: Option<f64>) -> Result<[f64; 2], Refusal> {
        const DAY_S: f64 = 86_400.0;
        let since = |days: f64| {
            let now = now_s.ok_or(Refusal::NothingMeasured)?;
            Ok([now - days * DAY_S, f64::INFINITY])
        };
        match part {
            TrackPart::Entire => Ok([f64::NEG_INFINITY, f64::INFINITY]),
            TrackPart::PastDay => since(1.0),
            TrackPart::PastWeek => since(7.0),
            TrackPart::Flight(index) => {
                let flight = self.flights.listed(index).ok_or(Refusal::NoSuchItem)?;
                let began = flight.began_utc_s.ok_or(LogRefusal::NothingRecorded)?;
                Ok([began, flight.ended_utc_s.unwrap_or(f64::INFINITY)])
            }
            TrackPart::Dates([first, last]) if first.is_finite() && last.is_finite() => {
                Ok([first.min(last), first.max(last)])
            }
            TrackPart::Dates(_) => Err(Refusal::ValueOutOfRange),
        }
    }
}
