//! Terrain, obstacle, airspace and traffic alerting.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

mod airspace;
mod terrain;
#[cfg(test)]
mod tests;
mod threat;
mod traffic;

pub use airspace::Nearness;
pub use traffic::{Threat, TrafficTrack};

use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::navdata::{NavDb, NavPoint, PointKind};
use crate::sensed::{GpsFix, Traffic, TrafficService};

use super::alerts::{AlertLevel, Alerts, Sound};
use super::fms::{Fms, LegKind};
use super::settings::Settings;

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
/// It is not coming down to the destination farther from it than this, nautical miles.
const CALL_NM: f64 = 5.0;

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
    /// The more pressing of its level: a caution of ground the aircraft would meet, not
    /// only pass over too low, and a warning with little time left.
    pub pressing: bool,
    /// Where the aircraft would hit, when it is known.
    pub at: Option<LatLon>,
}

impl HazardAlert {
    /// The word every place that shows the alert gives it: the plate on the flight display
    /// and the window over a page.
    #[must_use]
    pub const fn word(&self) -> &'static str {
        match self.kind {
            HazardKind::Terrain => "TERRAIN",
            HazardKind::Obstacle => "OBSTACLE",
            HazardKind::DescentRate => "SINK RATE",
        }
    }

    const fn sound(&self) -> Sound {
        let warning = matches!(self.level, AlertLevel::Warning);
        match (self.kind, warning, self.pressing) {
            (HazardKind::Terrain, false, false) => Sound::CautionTerrain,
            (HazardKind::Terrain, false, true) => Sound::CautionTerrainAhead,
            (HazardKind::Terrain, true, false) => Sound::TerrainPullUp,
            (HazardKind::Terrain, true, true) => Sound::TerrainTwicePullUp,
            (HazardKind::Obstacle, false, false) => Sound::CautionObstacle,
            (HazardKind::Obstacle, false, true) => Sound::CautionObstacleAhead,
            (HazardKind::Obstacle, true, false) => Sound::ObstaclePullUp,
            (HazardKind::Obstacle, true, true) => Sound::ObstacleTwicePullUp,
            (HazardKind::DescentRate, false, _) => Sound::CautionSinkRate,
            (HazardKind::DescentRate, true, false) => Sound::SinkRatePullUp,
            (HazardKind::DescentRate, true, true) => Sound::PullUp,
        }
    }

    /// What of two alerts is given first.
    fn urgency(&self) -> (AlertLevel, bool) {
        (self.level, self.pressing)
    }
}

/// The hazards around the aircraft.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Hazards {
    /// The terrain alert being given.
    pub terrain: Option<HazardAlert>,
    /// The pilot has seen the terrain alert: its voice and its window are put away until
    /// there is a more urgent one.
    pub terrain_silenced: bool,
    /// The traffic being received, the most threatening first, without what the altitude
    /// mode leaves out.
    pub traffic: Vec<TrafficTrack>,
    /// The pilot has seen the traffic alerts: their window is put away until there is
    /// another.
    pub traffic_silenced: bool,
    service: TrafficService,
    since_terrain_s: f64,
    since_airspace_s: f64,
    since_voice_s: f64,
    call_armed: bool,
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
    pub(super) service: TrafficService,
    /// The airport nearest the aircraft, where it may be taking off or landing.
    pub(super) airport: Option<&'a NavPoint>,
    /// The airport it is flying to.
    pub(super) destination: Option<&'a NavPoint>,
    pub(super) uptime_s: f64,
}

/// The airport the aircraft is flying to: the one it flies direct to, else the last of the
/// plan.
pub(super) fn destination(fms: &Fms) -> Option<&NavPoint> {
    let direct = fms.leg.iter().filter(|leg| leg.kind == LegKind::DirectTo);
    let planned = fms.plan.points.iter().rev();
    direct
        .map(|leg| &leg.to.point)
        .chain(planned.map(|planned| &planned.point))
        .find(|point| point.kind == PointKind::Airport)
}

impl Hazards {
    pub(super) fn step(
        &mut self,
        around: &Surroundings<'_>,
        settings: &Settings,
        db: &dyn NavDb,
        alerts: &mut Alerts,
        dt_s: f64,
    ) {
        let setup = settings.hazards;
        self.since_voice_s += dt_s;
        self.since_terrain_s += dt_s;
        self.since_airspace_s += dt_s;
        self.follow_traffic(around, (setup.traffic, settings.sound.traffic_lost), alerts);
        if self.since_terrain_s >= TERRAIN_EVERY_S {
            self.since_terrain_s = 0.0;
            let found = setup
                .terrain
                .alerts
                .then(|| terrain::look(around, &setup.terrain, db));
            self.give(found.flatten(), alerts);
        }
        if setup.terrain.alerts {
            self.call_five_hundred(around, alerts);
        }
        if self.since_airspace_s >= AIRSPACE_EVERY_S {
            self.since_airspace_s = 0.0;
            self.watch_airspaces(around, &settings.alarms, db, alerts);
        }
    }

    fn give(&mut self, found: Option<HazardAlert>, alerts: &mut Alerts) {
        let urgency = |alert: Option<HazardAlert>| alert.map(|alert| alert.urgency());
        let more_urgent = urgency(found) > urgency(self.terrain);
        self.terrain = found;
        self.terrain_silenced &= found.is_some() && !more_urgent;
        if let Some(alert) = found
            && (more_urgent || self.since_voice_s >= REPEAT_S)
            && !self.terrain_silenced
        {
            self.since_voice_s = 0.0;
            alerts.play(alert.sound());
        }
    }

    /// The call at five hundred feet above the airport the aircraft is flying to.
    fn call_five_hundred(&mut self, around: &Surroundings<'_>, alerts: &mut Alerts) {
        let near = |airport: &&NavPoint| {
            around
                .fix
                .is_some_and(|fix| fix.at.distance_nm(airport.at) <= CALL_NM)
        };
        let above = around
            .destination
            .filter(near)
            .and_then(|airport| airport.elevation_ft)
            .zip(around.altitude_ft)
            .map(|(elevation, altitude)| altitude - elevation);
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

    fn watch_airspaces(
        &mut self,
        around: &Surroundings<'_>,
        alarms: &super::settings::AlarmSetup,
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
