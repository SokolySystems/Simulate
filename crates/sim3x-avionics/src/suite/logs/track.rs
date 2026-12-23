//! The flown track, and the tracks the pilot has saved.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::refusal::{LogRefusal, Refusal};
use crate::suite::settings::{RecordMode, TrackColour, TrackInterval, TrackSetup};

use super::Progress;
use super::trail::{Trail, TrailPoint};

/// Places the active track holds.
pub const TRACK_KEPT: usize = 3_000;
/// Tracks that can be saved.
pub const TRACKS_SAVED: usize = 15;
/// Places all saved tracks hold together.
pub const PLACES_SAVED: usize = 12_000;
/// Letters in the name of a track.
const LONGEST_NAME: usize = 20;
/// The track is drawn no further off than this when only the needed places are kept,
/// nautical miles.
const AUTO_OFF_NM: f64 = 0.02;
/// Even a straight track has a place this often, nautical miles.
const AUTO_LONGEST_NM: f64 = 5.0;

/// Which part of the active track is saved.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TrackPart {
    /// All of it.
    Entire,
    /// The last twenty-four hours.
    PastDay,
    /// The last seven days.
    PastWeek,
    /// A flight of the log, by its line in the list.
    Flight(usize),
    /// Between two times, seconds since 1970.
    Dates([f64; 2]),
}

/// Something the pilot does with the track log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TrackCommand {
    /// Forgets the active track, and records it anew.
    Clear,
    /// Saves a part of it.
    Save(TrackPart),
    /// Names a saved track.
    Rename(usize, String),
    /// Colours a saved track.
    Colour(usize, TrackColour),
    /// Draws a saved track on the map, or takes it off.
    Show(usize, bool),
    /// Forgets a saved track.
    Delete(usize),
    /// Forgets every saved track.
    DeleteAll,
}

/// A saved track.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SavedTrack {
    /// Its name.
    pub name: String,
    /// Its colour on the map.
    pub colour: TrackColour,
    /// It is drawn on the map.
    pub shown: bool,
    /// Its places.
    pub trail: Trail,
}

/// Where the last place was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Last {
    at: LatLon,
    track_deg: f64,
    since_s: f64,
}

/// The track log.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TrackLog {
    /// The active track.
    pub active: Trail,
    /// The recording has ended because the log is full.
    pub full: bool,
    /// The saved tracks.
    pub saved: Vec<SavedTrack>,
    last: Option<Last>,
}

impl TrackLog {
    /// Takes out what no unit has written.
    pub(super) fn keep_sound(&mut self) {
        if self.active.len() > TRACK_KEPT || !self.active.is_sound() {
            self.active = Trail::default();
            self.last = None;
        }
        self.saved.retain(|track| track.trail.is_sound());
        self.saved.truncate(TRACKS_SAVED);
    }

    /// How much of its memory the active track takes, percent.
    #[must_use]
    pub fn used_percent(&self) -> f64 {
        self.active.len() as f64 * 100.0 / TRACK_KEPT as f64
    }

    pub(super) fn step(&mut self, progress: &Progress<'_>, setup: &TrackSetup, dt_s: f64) {
        if let Some(last) = &mut self.last {
            last.since_s += dt_s;
        }
        let room = self.active.len() < TRACK_KEPT;
        self.full = !room && setup.record == RecordMode::Fill;
        let Some(at) = progress.at.filter(|_| !self.full) else {
            return;
        };
        let due = self
            .last
            .is_none_or(|last| is_due(&last, at, setup.interval));
        if !due {
            return;
        }
        if !room {
            self.active.drop_first();
        }
        self.active.push(TrailPoint {
            at,
            utc_s: progress.utc_s.unwrap_or_default(),
        });
        self.last = Some(Last {
            at,
            track_deg: progress.track_deg,
            since_s: 0.0,
        });
    }

    pub(super) fn command(&mut self, command: TrackCommand) -> Result<(), Refusal> {
        match command {
            TrackCommand::Clear => {
                self.active = Trail::default();
                self.last = None;
            }
            TrackCommand::Save(_) => return Err(Refusal::NoSuchItem),
            TrackCommand::Rename(index, name) => self.rename(index, &name)?,
            TrackCommand::Colour(index, colour) => self.track(index)?.colour = colour,
            TrackCommand::Show(index, shown) => self.track(index)?.shown = shown,
            TrackCommand::Delete(index) => {
                self.track(index)?;
                self.saved.remove(index);
            }
            TrackCommand::DeleteAll => self.saved.clear(),
        }
        Ok(())
    }

    fn track(&mut self, index: usize) -> Result<&mut SavedTrack, Refusal> {
        self.saved.get_mut(index).ok_or(Refusal::NoSuchItem)
    }

    fn rename(&mut self, index: usize, name: &str) -> Result<(), Refusal> {
        let name = name.trim();
        if !(1..=LONGEST_NAME).contains(&name.chars().count()) {
            return Err(Refusal::ValueOutOfRange);
        }
        let mut others = self.saved.iter().enumerate().filter(|(i, _)| *i != index);
        if others.any(|(_, track)| track.name == name) {
            return Err(LogRefusal::TrackExists.into());
        }
        name.clone_into(&mut self.track(index)?.name);
        Ok(())
    }

    /// Saves the places of the active track between two times.
    pub(super) fn save(&mut self, [from, to]: [f64; 2]) -> Result<(), Refusal> {
        let within = |point: &TrailPoint| (from..=to).contains(&point.utc_s);
        let trail: Trail = self.active.points().filter(within).collect();
        if trail.is_empty() {
            return Err(LogRefusal::NothingRecorded.into());
        }
        let held: usize = self.saved.iter().map(|track| track.trail.len()).sum();
        if self.saved.len() >= TRACKS_SAVED || held + trail.len() > PLACES_SAVED {
            return Err(LogRefusal::TrackMemoryFull.into());
        }
        let taken = |name: &String| self.saved.iter().any(|track| track.name == *name);
        let name = (1..=TRACKS_SAVED + 1)
            .map(|number| format!("Track {number:02}"))
            .find(|name| !taken(name))
            .unwrap_or_default();
        self.saved.push(SavedTrack {
            name,
            trail,
            ..SavedTrack::default()
        });
        Ok(())
    }
}

/// Whether the aircraft at `at` is due another place.
fn is_due(last: &Last, at: LatLon, interval: TrackInterval) -> bool {
    match interval {
        TrackInterval::Distance(nm) => last.at.distance_nm(at) >= nm,
        TrackInterval::Time(seconds) => last.since_s >= f64::from(seconds),
        TrackInterval::Auto => {
            let place = at.about(last.at, last.track_deg);
            let moved = last.at.distance_nm(at);
            // Behind the last place the aircraft has turned round, however near its line.
            let turned = place.across_nm.abs() > AUTO_OFF_NM || place.along_nm < -AUTO_OFF_NM;
            moved >= AUTO_LONGEST_NM || turned
        }
    }
}
