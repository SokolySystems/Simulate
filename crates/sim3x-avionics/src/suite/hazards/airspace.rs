//! Airspaces the aircraft is in, near or heading for.

use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::navdata::{Airspace, AirspaceClass, NavDb};
use crate::sensed::GpsFix;

/// Within this distance an airspace is near, nautical miles.
const NEAR_NM: f64 = 2.0;
/// The track is looked along this far, minutes.
const AHEAD_MIN: f64 = 10.0;
/// Places looked at along the track.
const LOOKS: u8 = 40;
/// Height margin above and below an airspace, feet.
const MARGIN_FT: f64 = 200.0;

/// How near an airspace is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Nearness {
    /// Close by.
    Near,
    /// On the track.
    Ahead,
    /// Close by and on the track.
    NearAndAhead,
    /// The aircraft is in it.
    Inside,
}

impl Nearness {
    pub(super) const fn text(self) -> &'static str {
        match self {
            Self::Near => "Airspace Near, Within 2 nm",
            Self::Ahead => "Airspace Ahead, Within 10 Minutes",
            Self::NearAndAhead => "Airspace Near and Ahead",
            Self::Inside => "Inside Airspace",
        }
    }

    /// The pilot is told again when it grows.
    pub(super) const fn urgency(self) -> u8 {
        match self {
            Self::Near => 0,
            Self::Ahead => 1,
            Self::NearAndAhead => 2,
            Self::Inside => 3,
        }
    }
}

/// Position of an airspace's class among the alarm switches.
const fn switch(class: AirspaceClass) -> usize {
    match class {
        AirspaceClass::B => 0,
        AirspaceClass::C => 1,
        AirspaceClass::D => 2,
        AirspaceClass::Restricted | AirspaceClass::Prohibited => 3,
        AirspaceClass::Military => 4,
        AirspaceClass::Warning | AirspaceClass::Alert | AirspaceClass::Other => 5,
        AirspaceClass::EuroAirway => 6,
    }
}

/// The airspaces to tell the pilot about.
pub(super) fn near(
    fix: &GpsFix,
    altitude_ft: f64,
    switches: [bool; 7],
    db: &dyn NavDb,
) -> Vec<(String, Nearness)> {
    let reach = (fix.ground_speed_kt * AHEAD_MIN / 60.0).max(NEAR_NM);
    db.airspaces(fix.at, reach)
        .into_iter()
        .filter(|space| {
            switches.get(switch(space.class)).copied().unwrap_or(false)
                && altitude_ft > space.floor_ft - MARGIN_FT
                && altitude_ft < space.ceiling_ft + MARGIN_FT
        })
        .filter_map(|space| {
            let nearness = judge(&space, fix, reach)?;
            Some((space.name, nearness))
        })
        .collect()
}

fn judge(space: &Airspace, fix: &GpsFix, reach_nm: f64) -> Option<Nearness> {
    if contains(&space.outline, fix.at) {
        return Some(Nearness::Inside);
    }
    let ahead = (1..=LOOKS).any(|look| {
        let nm = reach_nm * f64::from(look) / f64::from(LOOKS);
        contains(&space.outline, fix.at.moved(fix.track_deg, nm))
    });
    let near = distance_nm(&space.outline, fix.at) <= NEAR_NM;
    match (near, ahead) {
        (true, true) => Some(Nearness::NearAndAhead),
        (false, true) => Some(Nearness::Ahead),
        (true, false) => Some(Nearness::Near),
        (false, false) => None,
    }
}

fn edges(outline: &[LatLon]) -> impl Iterator<Item = (LatLon, LatLon)> + '_ {
    outline
        .iter()
        .copied()
        .zip(outline.iter().copied().cycle().skip(1))
}

/// Whether `at` is inside `outline`, by the crossings of a line going east.
fn contains(outline: &[LatLon], at: LatLon) -> bool {
    edges(outline).fold(false, |inside, (a, b)| {
        let spans = (a.lat_deg > at.lat_deg) != (b.lat_deg > at.lat_deg);
        let crosses = spans && {
            let share = (at.lat_deg - a.lat_deg) / (b.lat_deg - a.lat_deg);
            at.lon_deg < a.lon_deg + share * (b.lon_deg - a.lon_deg)
        };
        inside != crosses
    })
}

/// Distance from `at` to the edge of `outline`, nautical miles.
fn distance_nm(outline: &[LatLon], at: LatLon) -> f64 {
    edges(outline)
        .map(|(a, b)| {
            let length = a.distance_nm(b);
            let foot = at.about(a, a.course_deg(b));
            if length > 0.0 && (0.0..=length).contains(&foot.along_nm) {
                foot.across_nm.abs()
            } else {
                at.distance_nm(a).min(at.distance_nm(b))
            }
        })
        .fold(f64::INFINITY, f64::min)
}
