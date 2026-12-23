//! Waypoints with a circle around them that the pilot is warned of entering.

use alloc::boxed::Box;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::navdata::{NavPoint, PointKind};
use crate::refusal::{LogRefusal, Refusal};

/// Proximity waypoints the memory holds.
pub const PROXIMITY_KEPT: usize = 10;
/// Radius of a new circle, nautical miles.
const RADIUS_NM: f64 = 1.0;
/// Smallest and largest circle, nautical miles.
const RADII_NM: core::ops::RangeInclusive<f64> = 0.1..=99.9;

/// A waypoint and the radius of its circle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProximityPoint {
    /// The waypoint.
    pub point: NavPoint,
    /// The radius, nautical miles.
    pub radius_nm: f64,
}

impl ProximityPoint {
    /// Whether `at` is inside the circle.
    #[must_use]
    pub fn holds(&self, at: LatLon) -> bool {
        self.point.at.distance_nm(at) <= self.radius_nm
    }
}

/// Something the pilot does with the proximity waypoints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ProximityCommand {
    /// Puts a circle around a waypoint.
    Add(Box<NavPoint>),
    /// Changes the radius of a circle, nautical miles.
    Radius(usize, f64),
    /// Takes a circle away.
    Remove(usize),
}

/// The proximity waypoints, which outlast the power.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Proximity {
    /// The waypoints.
    pub points: Vec<ProximityPoint>,
}

impl Proximity {
    /// Two of the circles overlap.
    #[must_use]
    pub fn overlap(&self) -> bool {
        self.points.iter().enumerate().any(|(index, a)| {
            let later = self.points.iter().skip(index + 1);
            later
                .into_iter()
                .any(|b| a.point.at.distance_nm(b.point.at) < a.radius_nm + b.radius_nm)
        })
    }

    /// Without circles no unit has drawn: what kept them may have damaged them.
    pub(super) fn sound(mut self) -> Self {
        let whole = |kept: &ProximityPoint| {
            kept.point.at.is_on_earth() && RADII_NM.contains(&kept.radius_nm)
        };
        self.points.retain(whole);
        self.points.truncate(PROXIMITY_KEPT);
        self
    }

    /// The circle of a waypoint the pilot has `stored` lies around it wherever it is moved
    /// to, and is gone when the waypoint is.
    pub(super) fn follow(&mut self, stored: &[NavPoint]) {
        self.points.retain_mut(|kept| {
            if kept.point.kind != PointKind::User {
                return true;
            }
            let point = stored.iter().find(|point| point.ident == kept.point.ident);
            if let Some(point) = point
                && *point != kept.point
            {
                kept.point = point.clone();
            }
            point.is_some()
        });
    }

    pub(super) fn command(&mut self, command: ProximityCommand) -> Result<(), Refusal> {
        match command {
            ProximityCommand::Add(point) => {
                if !point.at.is_on_earth() {
                    return Err(Refusal::ValueOutOfRange);
                }
                if self.points.len() >= PROXIMITY_KEPT {
                    return Err(LogRefusal::ProximityMemoryFull.into());
                }
                self.points.push(ProximityPoint {
                    point: *point,
                    radius_nm: RADIUS_NM,
                });
            }
            ProximityCommand::Radius(index, nm) => {
                let kept = self.points.get_mut(index).ok_or(Refusal::NoSuchItem)?;
                if !RADII_NM.contains(&nm) {
                    return Err(Refusal::ValueOutOfRange);
                }
                kept.radius_nm = nm;
            }
            ProximityCommand::Remove(index) => {
                self.points.get(index).ok_or(Refusal::NoSuchItem)?;
                self.points.remove(index);
            }
        }
        Ok(())
    }
}
