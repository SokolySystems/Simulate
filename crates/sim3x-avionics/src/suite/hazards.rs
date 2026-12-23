//! Terrain, obstacle, airspace and traffic alerting.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

mod airspace;
mod terrain;
#[cfg(test)]
mod tests;
mod traffic;

pub use airspace::Nearness;
pub use traffic::{Threat, TrafficTrack};

use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::navdata::{NavDb, NavPoint};
use crate::sensed::{GpsFix, Traffic};

use super::alerts::{AlertLevel, Alerts, Sound};
use super::settings::{AlarmSetup, HazardSetup};

/// Seconds between two looks at the terrain ahead.
const TERRAIN_EVERY_S: f64 = 1.0;
/// Seconds between two looks at the airspaces ahead.
const AIRSPACE_EVERY_S: f64 = 5.0;
/// Seconds before a voice repeats itself.
const REPEAT_S: f64 = 7.0;
/// Height the descent is called at, feet.
const CALL_FT: f64 = 500.0;
/// The aircraft must have been this high since the last call, feet.
const CALL_ARM_FT: f64 = 675.0;

/// What a terrain alert is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HazardKind {
    /// The ground ahead.
    Terrain,
    /// An obstacle ahead.
    Obstacle,
    /// The ground coming up too fast.
    DescentRate,
}

/// A terrain alert.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HazardAlert {
    /// What it is about.
    pub kind: HazardKind,
    /// How urgent it is.
    pub level: AlertLevel,
    /// Where the aircraft would hit, when it is known.
    pub at: Option<LatLon>,
}

impl HazardAlert {
    /// The words of the alert.
    #[must_use]
    pub const fn text(&self) -> &'static str {
        match (self.kind, self.level) {
            (HazardKind::Terrain, AlertLevel::Warning) => "TERRAIN - PULL UP",
            (HazardKind::Terrain, _) => "CAUTION - TERRAIN",
            (HazardKind::Obstacle, AlertLevel::Warning) => "OBSTACLE - PULL UP",
            (HazardKind::Obstacle, _) => "CAUTION - OBSTACLE",
            (HazardKind::DescentRate, AlertLevel::Warning) => "SINK RATE - PULL UP",
            (HazardKind::DescentRate, _) => "CAUTION - SINK RATE",
        }
    }

    const fn sound(&self) -> Sound {
        match (self.kind, self.level) {
            (HazardKind::Terrain, AlertLevel::Warning) => Sound::TerrainPullUp,
            (HazardKind::Terrain, _) => Sound::CautionTerrain,
            (HazardKind::Obstacle, AlertLevel::Warning) => Sound::ObstaclePullUp,
            (HazardKind::Obstacle, _) => Sound::CautionObstacle,
            (HazardKind::DescentRate, AlertLevel::Warning) => Sound::SinkRatePullUp,
            (HazardKind::DescentRate, _) => Sound::CautionSinkRate,
        }
    }
}

/// The hazards around the aircraft.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Hazards {
    /// The terrain alert being given.
    pub terrain: Option<HazardAlert>,
    /// The traffic being received, the most threatening first.
    pub traffic: Vec<TrafficTrack>,
    since_terrain_s: f64,
    since_airspace_s: f64,
    since_voice_s: f64,
    call_armed: bool,
    had_traffic: bool,
    airspaces_told: Vec<(String, airspace::Nearness)>,
}

/// What the hazards are judged from.
pub(super) struct Surroundings<'a> {
    pub(super) fix: Option<&'a GpsFix>,
    pub(super) altitude_ft: Option<f64>,
    pub(super) pressure_altitude_ft: Option<f64>,
    pub(super) vs_fpm: f64,
    pub(super) above_ground_ft: Option<f64>,
    pub(super) on_ground: bool,
    pub(super) traffic: Option<&'a [Traffic]>,
    pub(super) airport: Option<&'a NavPoint>,
    pub(super) uptime_s: f64,
}

impl Hazards {
    /// The traffic alert being given.
    #[must_use]
    pub fn traffic_alert(&self) -> Option<&TrafficTrack> {
        self.traffic
            .first()
            .filter(|track| track.threat == Threat::Alert)
    }

    pub(super) fn step(
        &mut self,
        around: &Surroundings<'_>,
        setup: (&HazardSetup, &AlarmSetup),
        db: &dyn NavDb,
        alerts: &mut Alerts,
        dt_s: f64,
    ) {
        let (hazards, alarms) = setup;
        self.since_voice_s += dt_s;
        self.since_terrain_s += dt_s;
        self.since_airspace_s += dt_s;
        self.follow_traffic(around, hazards.traffic, alerts);
        if self.since_terrain_s >= TERRAIN_EVERY_S {
            self.since_terrain_s = 0.0;
            let found = terrain::look(around, hazards, db);
            self.give(found, alerts);
        }
        if hazards.five_hundred {
            self.call_five_hundred(around, alerts);
        }
        if self.since_airspace_s >= AIRSPACE_EVERY_S {
            self.since_airspace_s = 0.0;
            self.watch_airspaces(around, alarms, db, alerts);
        }
    }

    fn give(&mut self, found: Option<HazardAlert>, alerts: &mut Alerts) {
        let more_urgent = match (self.terrain, found) {
            (None, Some(_)) => true,
            (Some(was), Some(now)) => now.level > was.level,
            _ => false,
        };
        self.terrain = found;
        if let Some(alert) = found
            && (more_urgent || self.since_voice_s >= REPEAT_S)
        {
            self.since_voice_s = 0.0;
            alerts.play(alert.sound());
        }
    }

    /// The call at five hundred feet above the airport the aircraft is landing at.
    fn call_five_hundred(&mut self, around: &Surroundings<'_>, alerts: &mut Alerts) {
        let above = around
            .airport
            .and_then(|airport| airport.elevation_ft)
            .zip(around.altitude_ft)
            .map(|(elevation, altitude)| altitude - elevation)
            .or(around.above_ground_ft);
        let Some(above) = above else { return };
        if above > CALL_ARM_FT {
            self.call_armed = true;
        } else if above <= CALL_FT && self.call_armed {
            self.call_armed = false;
            if around.vs_fpm < 0.0 {
                alerts.play(Sound::FiveHundred);
            }
        }
    }

    fn follow_traffic(&mut self, around: &Surroundings<'_>, alert: bool, alerts: &mut Alerts) {
        let Some(received) = around.traffic else {
            if self.had_traffic {
                alerts.play(Sound::TrafficLost);
            }
            self.had_traffic = false;
            self.traffic.clear();
            return;
        };
        self.had_traffic = true;
        let Some(fix) = around.fix else {
            self.traffic.clear();
            return;
        };
        let mut tracks = traffic::judge(fix, around.pressure_altitude_ft, received);
        if !alert || around.on_ground {
            for track in &mut tracks {
                track.threat = track.threat.min(Threat::Near);
            }
        }
        tracks.sort_by(|a, b| {
            b.threat
                .cmp(&a.threat)
                .then(a.distance_nm.total_cmp(&b.distance_nm))
        });
        let known = |ident: &str| {
            self.traffic
                .iter()
                .any(|was| was.traffic.ident == ident && was.threat == Threat::Alert)
        };
        let is_new = tracks
            .iter()
            .any(|now| now.threat == Threat::Alert && !known(&now.traffic.ident));
        if is_new {
            alerts.play(Sound::Traffic);
        }
        self.traffic = tracks;
    }

    fn watch_airspaces(
        &mut self,
        around: &Surroundings<'_>,
        alarms: &AlarmSetup,
        db: &dyn NavDb,
        alerts: &mut Alerts,
    ) {
        let (Some(fix), Some(altitude)) = (around.fix, around.altitude_ft) else {
            return;
        };
        if around.on_ground {
            self.airspaces_told.clear();
            return;
        }
        let near = airspace::near(fix, altitude, alarms.airspace, db);
        for (name, nearness) in &near {
            let was = self.airspaces_told.iter().find(|(told, _)| told == name);
            if was.is_none_or(|(_, before)| nearness > before) {
                alerts.tell(format!("{}: {name}", nearness.text()), around.uptime_s);
            }
        }
        self.airspaces_told = near;
    }
}
