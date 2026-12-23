//! Judging how threatening each aircraft around is.

use alloc::vec::Vec;
use libm::{cos, hypot, round, sin};
use serde::{Deserialize, Serialize};

use crate::earth::wrap_360;
use crate::sensed::{GpsFix, Traffic};

/// Traffic within this height is near, feet.
const NEAR_FT: f64 = 1_200.0;
/// Traffic within this distance is near, nautical miles.
const NEAR_NM: f64 = 5.0;
/// Traffic within this height may be an alert, feet.
const ALERT_FT: f64 = 800.0;
/// Traffic within this distance is an alert, nautical miles.
const ALERT_NM: f64 = 0.55;
/// Traffic this many seconds from the closest approach is an alert.
const ALERT_S: f64 = 30.0;
/// Its closest approach must be within this distance, nautical miles.
const MISS_NM: f64 = 0.75;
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
}

impl TrafficTrack {
    /// Where to look for it, as an hour of the clock, flying the true track `track_deg`.
    #[must_use]
    pub fn clock(&self, track_deg: f64) -> u8 {
        let hour = round(wrap_360(self.bearing_deg - track_deg) / 30.0) as u8 % 12;
        if hour == 0 { 12 } else { hour }
    }
}

/// Judges the traffic `received` from the aircraft at `fix`. Every transponder reports
/// pressure altitude, so heights are compared with the aircraft's own pressure altitude,
/// whatever its altimeter is set to.
pub(super) fn judge(
    fix: &GpsFix,
    pressure_altitude_ft: Option<f64>,
    received: &[Traffic],
) -> Vec<TrafficTrack> {
    received
        .iter()
        .map(|traffic| {
            let distance_nm = fix.at.distance_nm(traffic.at);
            let above_ft = traffic
                .altitude_ft
                .zip(pressure_altitude_ft)
                .map(|(its, own)| its - own);
            TrafficTrack {
                threat: threat(fix, traffic, distance_nm, above_ft),
                traffic: traffic.clone(),
                distance_nm,
                bearing_deg: fix.at.course_deg(traffic.at),
                above_ft,
            }
        })
        .collect()
}

fn threat(fix: &GpsFix, traffic: &Traffic, distance_nm: f64, above_ft: Option<f64>) -> Threat {
    if traffic.on_ground {
        return Threat::Ground;
    }
    let height = above_ft.map_or(0.0, f64::abs);
    if traffic.age_s < STALE_S && height <= ALERT_FT {
        let closing = closest_approach(fix, traffic, distance_nm);
        if distance_nm <= ALERT_NM || closing {
            return Threat::Alert;
        }
    }
    if height <= NEAR_FT && distance_nm <= NEAR_NM {
        Threat::Near
    } else {
        Threat::Other
    }
}

/// The two are closing on a near miss within the time an alert needs.
fn closest_approach(fix: &GpsFix, traffic: &Traffic, distance_nm: f64) -> bool {
    let Some(track) = traffic.track_deg else {
        return false;
    };
    let bearing = fix.at.course_deg(traffic.at).to_radians();
    let (north, east) = (distance_nm * cos(bearing), distance_nm * sin(bearing));
    let velocity = |speed: f64, track: f64| {
        let track = track.to_radians();
        (speed * cos(track) / 3_600.0, speed * sin(track) / 3_600.0)
    };
    let own = velocity(fix.ground_speed_kt, fix.track_deg);
    let its = velocity(traffic.ground_speed_kt, track);
    let (vn, ve) = (its.0 - own.0, its.1 - own.1);
    let speed_squared = vn * vn + ve * ve;
    if speed_squared < 1.0e-9 {
        return false;
    }
    let to_closest_s = -(north * vn + east * ve) / speed_squared;
    let miss = hypot(north + vn * to_closest_s, east + ve * to_closest_s);
    (0.0..=ALERT_S).contains(&to_closest_s) && miss <= MISS_NM
}
