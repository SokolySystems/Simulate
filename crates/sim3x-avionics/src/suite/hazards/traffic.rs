//! Judging how threatening each aircraft around is.

use alloc::vec::Vec;
use libm::{cos, round, sin};
use serde::{Deserialize, Serialize};

use super::threat::Protection;
use super::{Hazards, Surroundings};
use crate::earth::wrap_360;
use crate::sensed::{GpsFix, Traffic, TrafficService};
use crate::suite::alerts::{Alerts, Sound};
use crate::suite::settings::TrafficSetup;

/// Traffic within this height is near, feet.
const NEAR_FT: f64 = 1_200.0;
/// Traffic within this distance is near, nautical miles.
const NEAR_NM: f64 = 6.0;
/// A report older than this is not judged, seconds.
const STALE_S: f64 = 20.0;

/// How threatening traffic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Threat {
    /// On the ground.
    Ground,
    /// Not a threat.
    Other,
    /// Near.
    Near,
    /// Closing: look for it now.
    Alert,
}

/// Traffic as seen from the aircraft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrafficTrack {
    /// What was received.
    pub traffic: Traffic,
    /// How threatening it is.
    pub threat: Threat,
    /// Its distance, nautical miles.
    pub distance_nm: f64,
    /// Its true bearing, degrees.
    pub bearing_deg: f64,
    /// Its height above the aircraft, feet.
    pub above_ft: Option<f64>,
    /// How it moves seen from the aircraft, knots toward the north and the east.
    pub relative_kt: Option<[f64; 2]>,
}

impl TrafficTrack {
    /// Where to look for it, as an hour of the clock, flying the true track `track_deg`.
    #[must_use]
    pub fn clock(&self, track_deg: f64) -> u8 {
        let hour = round(wrap_360(self.bearing_deg - track_deg) / 30.0) as u8 % 12;
        if hour == 0 { 12 } else { hour }
    }

    /// Where it is, nautical miles north and east of the aircraft.
    #[must_use]
    pub fn place_nm(&self) -> [f64; 2] {
        let bearing = self.bearing_deg.to_radians();
        [
            self.distance_nm * cos(bearing),
            self.distance_nm * sin(bearing),
        ]
    }

    /// Where it will be seen from the aircraft in `seconds`, as [`Self::place_nm`] has it.
    #[must_use]
    pub fn place_in_nm(&self, seconds: f64) -> Option<[f64; 2]> {
        let [north, east] = self.place_nm();
        let [to_north, to_east] = self.relative_kt?;
        let hours = seconds / 3_600.0;
        Some([north + to_north * hours, east + to_east * hours])
    }

    /// The rate the distance shrinks at, knots; negative when it grows.
    #[must_use]
    pub fn closing_kt(&self) -> Option<f64> {
        let [north, east] = self.place_nm();
        let [to_north, to_east] = self.relative_kt?;
        (self.distance_nm > 0.0).then(|| -(north * to_north + east * to_east) / self.distance_nm)
    }
}

impl Hazards {
    /// The traffic alert being given.
    #[must_use]
    pub fn traffic_alert(&self) -> Option<&TrafficTrack> {
        self.traffic
            .first()
            .filter(|track| track.threat == Threat::Alert)
    }

    /// Judges the traffic, and calls what is new about it.
    pub(super) fn follow_traffic(
        &mut self,
        around: &Surroundings<'_>,
        (setup, lost_is_called): (TrafficSetup, bool),
        alerts: &mut Alerts,
    ) {
        let setup = setup.in_force();
        let was = core::mem::replace(&mut self.service, around.service);
        if self.service < was && lost_is_called {
            alerts.play(Sound::TrafficLost);
        }
        if self.service == TrafficService::Full && was != TrafficService::Full {
            alerts.play(Sound::Traffic);
        }
        let (Some(received), Some(fix)) = (around.traffic, around.fix) else {
            self.traffic.clear();
            return;
        };
        let mut tracks = judge(fix, around.pressure_altitude_ft, received);
        if !setup.alerts || around.on_ground {
            for track in &mut tracks {
                track.threat = track.threat.min(Threat::Near);
            }
        }
        tracks.retain(|track| {
            matches!(track.threat, Threat::Alert | Threat::Ground)
                || setup.altitude.shows(track.above_ft)
        });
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
        self.traffic_silenced &= !is_new && self.traffic_alert().is_some();
    }
}

/// Judges the traffic `received` from the aircraft at `fix`. Every transponder reports
/// pressure altitude, so heights are compared with the aircraft's own pressure altitude,
/// whatever its altimeter is set to.
fn judge(
    fix: &GpsFix,
    pressure_altitude_ft: Option<f64>,
    received: &[Traffic],
) -> Vec<TrafficTrack> {
    received
        .iter()
        .map(|traffic| {
            let above_ft = traffic
                .altitude_ft
                .zip(pressure_altitude_ft)
                .map(|(its, own)| its - own);
            let own = velocity(fix.ground_speed_kt, fix.track_deg);
            let its = traffic
                .track_deg
                .map(|track| velocity(traffic.ground_speed_kt, track));
            let mut track = TrafficTrack {
                threat: Threat::Ground,
                distance_nm: fix.at.distance_nm(traffic.at),
                bearing_deg: fix.at.course_deg(traffic.at),
                above_ft,
                relative_kt: its.map(|its| [its[0] - own[0], its[1] - own[1]]),
                traffic: traffic.clone(),
            };
            if !traffic.on_ground && !traffic.vehicle {
                track.threat = threat(fix, &track);
            }
            track
        })
        .collect()
}

fn velocity(speed_kt: f64, track_deg: f64) -> [f64; 2] {
    let track = track_deg.to_radians();
    [speed_kt * cos(track), speed_kt * sin(track)]
}

fn threat(fix: &GpsFix, track: &TrafficTrack) -> Threat {
    // Without a height there is no telling whether it comes near, so it is no alert.
    if let Some(above) = track.above_ft
        && track.traffic.age_s < STALE_S
    {
        let [north, east] = track.place_nm();
        // One that sends no track is taken to stay where it is seen.
        let [to_north, to_east] = track.relative_kt.unwrap_or_default();
        let climb = track.traffic.vs_fpm - fix.vertical_fpm;
        let protection = Protection::around(fix);
        if protection.is_entered([north, east, above], [to_north, to_east, climb]) {
            return Threat::Alert;
        }
    }
    let height = track.above_ft.map_or(0.0, f64::abs);
    if height <= NEAR_FT && track.distance_nm <= NEAR_NM {
        Threat::Near
    } else {
        Threat::Other
    }
}
