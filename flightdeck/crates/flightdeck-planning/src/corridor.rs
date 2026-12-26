//! Lines flown beside the planned path, so that the profile answers for a width and not a line.

use flightdeck_map::airspace::query::RouteSample;
use great_circle::{METRES_PER_NM, Sphere};
use serde::{Deserialize, Serialize};

use crate::navlog::TrackPoint;

/// Distance between two lines. Half the width of the narrowest charted restricted areas, so that
/// none fits between them.
const LANE_GAP_NM: f64 = 0.5;

/// Prohibited areas and flight restrictions are looked for this far to each side, whatever the
/// corridor. Entering one by drifting off the route has consequences no other airspace has.
pub const RESTRICTION_RANGE_NM: f64 = 10.0;

/// Stretch before and after a turn over which the lines swing round, so that they also cover the
/// outside of the turn.
const TURN_NM: f64 = 1.0;

/// A line parallel to the planned path.
#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    /// Distance to the right of the path in nautical miles, negative to the left.
    pub offset_nm: f64,
    /// True when the line is outside the corridor and only answers for restrictions.
    pub is_restrictions_only: bool,
    /// One position for every point of the path.
    pub samples: Vec<RouteSample>,
}

/// The planned path first, then lines to both sides of it, nearest first.
#[must_use]
pub fn lanes(track: &[TrackPoint], half_width_nm: f64) -> Vec<Lane> {
    let half_width_nm = half_width_nm.max(0.0);
    let beside = offsets(0.0, half_width_nm)
        .map(|offset_nm| (offset_nm, false))
        .chain(offsets(half_width_nm, RESTRICTION_RANGE_NM).map(|offset_nm| (offset_nm, true)))
        .flat_map(|(offset_nm, only)| [(-offset_nm, only), (offset_nm, only)]);
    std::iter::once((0.0, false))
        .chain(beside)
        .map(|(offset_nm, is_restrictions_only)| Lane {
            offset_nm,
            is_restrictions_only,
            samples: beside_track(track, offset_nm),
        })
        .collect()
}

/// Offsets beyond `from_nm` up to and including `to_nm`.
fn offsets(from_nm: f64, to_nm: f64) -> impl Iterator<Item = f64> {
    let count = ((to_nm - from_nm) / LANE_GAP_NM).ceil().max(0.0) as u32;
    (1..=count).map(move |step| from_nm + (to_nm - from_nm) * f64::from(step) / f64::from(count))
}

fn beside_track(track: &[TrackPoint], offset_nm: f64) -> Vec<RouteSample> {
    track
        .iter()
        .map(|point| {
            let right_deg = smoothed_course(track, point).to_degrees() + 90.0;
            let beside =
                Sphere::EARTH.destination(point.position(), right_deg, offset_nm * METRES_PER_NM);
            RouteSample {
                distance_nm: point.distance_nm,
                lat_deg: beside.lat_deg,
                lon_deg: beside.lon_deg,
            }
        })
        .collect()
}

/// Mean course in radians over the turn around a point.
fn smoothed_course(track: &[TrackPoint], at: &TrackPoint) -> f64 {
    let first = track.partition_point(|p| p.distance_nm < at.distance_nm - TURN_NM);
    let (north, east) = track
        .iter()
        .skip(first)
        .take_while(|p| p.distance_nm <= at.distance_nm + TURN_NM)
        .map(|p| p.course_true_deg.to_radians())
        .fold((0.0, 0.0), |(north, east), course| {
            (north + course.cos(), east + course.sin())
        });
    // Turning back on the inbound course has no mean; the outbound course is as good as any.
    if north.hypot(east) < 1e-6 {
        at.course_true_deg.to_radians()
    } else {
        east.atan2(north)
    }
}

/// Which side of the path something is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    /// Left of the path.
    Left,
    /// Right of the path.
    Right,
}

/// How far to the side something is that the path does not cross.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Abeam {
    /// Side of the path in the direction of flight.
    pub side: Side,
    /// Distance from the path in nautical miles.
    pub distance_nm: f64,
}

impl Abeam {
    /// Reads the offset of a lane; `None` for the path itself.
    #[must_use]
    pub fn from_offset(offset_nm: f64) -> Option<Self> {
        (offset_nm != 0.0).then(|| Self {
            side: if offset_nm < 0.0 {
                Side::Left
            } else {
                Side::Right
            },
            distance_nm: offset_nm.abs(),
        })
    }

    /// Reads "3 NM left of the path".
    #[must_use]
    pub fn words(&self) -> String {
        let side = match self.side {
            Side::Left => "left",
            Side::Right => "right",
        };
        format!("{:.0} NM {side} of the path", self.distance_nm.max(1.0))
    }
}

#[cfg(test)]
mod tests;
