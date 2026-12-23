//! Vertical navigation: a descent to an altitude at a place along the plan.

use alloc::string::String;
use core::slice;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;

use super::fms::{Fms, LegKind, PlanPoint};

/// Slowest ground speed a profile is flown at, knots.
const MIN_GROUND_SPEED_KT: f64 = 35.0;
/// The pilot is told this long before the descent starts, seconds.
const NOTICE_S: f64 = 60.0;
/// Guidance ends this far above the target altitude, feet.
const TARGET_NEAR_FT: f64 = 200.0;
/// Deviation of a full-scale indication, feet.
pub const FULL_SCALE_FT: f64 = 500.0;

/// The descent the pilot asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VnavProfile {
    /// Identifier of the reference waypoint.
    pub waypoint: String,
    /// Descent rate, feet per minute, a positive number.
    pub rate_fpm: f64,
    /// Target altitude, feet, above the sea or above the waypoint.
    pub altitude_ft: f64,
    /// The altitude is above the waypoint's elevation.
    pub above_waypoint: bool,
    /// The target is this far before the waypoint, nautical miles; after it when
    /// negative.
    pub before_nm: f64,
}

impl VnavProfile {
    /// The descent the pilot begins with who has set up none on this route: to the last of
    /// its points, 1000 feet above it where its elevation is known.
    #[must_use]
    pub fn first(fms: &Fms) -> Option<Self> {
        let last = &route(fms).last()?.point;
        Some(Self {
            waypoint: last.ident.clone(),
            rate_fpm: 500.0,
            altitude_ft: 1_000.0,
            above_waypoint: last.elevation_ft.is_some(),
            before_nm: 5.0,
        })
    }
}

/// The points a descent can end at: those of the plan, or the one alone that the aircraft
/// flies direct to outside it.
#[must_use]
pub fn route(fms: &Fms) -> &[PlanPoint] {
    match &fms.leg {
        Some(leg) if leg.kind == LegKind::DirectTo => slice::from_ref(&leg.to),
        _ => &fms.plan.points,
    }
}

/// Where the aircraft is about the descent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VnavPath {
    /// Target altitude above mean sea level, feet.
    pub target_ft: f64,
    /// Distance to where the target altitude is reached, nautical miles.
    pub to_target_nm: f64,
    /// Time to the start of the descent, seconds, while it lies ahead.
    pub to_descent_s: Option<f64>,
    /// Height of the aircraft above the path, feet, once the path is being followed.
    pub above_ft: Option<f64>,
    /// Vertical speed that reaches the target on time, feet per minute.
    pub required_fpm: f64,
    /// Vertical speed of the path itself at the present ground speed, feet per minute.
    pub path_fpm: f64,
    /// The target altitude is so near that the deviation is no longer shown.
    pub near_target: bool,
}

impl VnavPath {
    /// Height of the aircraft above the path while the deviation from it is shown, feet.
    #[must_use]
    pub fn shown_above_ft(&self) -> Option<f64> {
        self.above_ft.filter(|_| !self.near_target)
    }
}

/// The state of vertical navigation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Vnav {
    /// The descent asked for.
    pub profile: Option<VnavProfile>,
    /// Messages are given.
    pub messages: bool,
    /// Where the aircraft is about it.
    pub path: Option<VnavPath>,
    /// Slope held once the descent is near, feet per nautical mile: a change of speed no
    /// longer moves the path.
    held_slope: Option<f64>,
    near_told: bool,
}

/// What just happened on a vertical profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VnavEvent {
    /// The descent starts within a minute.
    Approaching,
    /// The target altitude is near.
    NearTarget,
}

impl Vnav {
    /// Asks for `profile`, or for none.
    pub fn set(&mut self, profile: Option<VnavProfile>) {
        *self = Self {
            profile,
            messages: self.messages,
            ..Self::default()
        };
    }

    /// Centres the path on the aircraft where it is. Returns whether there is a descent
    /// left to centre.
    pub fn capture(&mut self, altitude_ft: Option<f64>) -> bool {
        if let (Some(path), Some(altitude)) = (self.path, altitude_ft)
            && path.to_target_nm > 0.1
            && altitude > path.target_ft
        {
            self.held_slope = Some((altitude - path.target_ft) / path.to_target_nm);
            return true;
        }
        false
    }

    pub(super) fn step(
        &mut self,
        fms: &Fms,
        ground_speed_kt: Option<f64>,
        altitude_ft: Option<f64>,
    ) -> Option<VnavEvent> {
        self.path = None;
        let profile = self.profile.as_ref()?;
        let (speed, altitude) = (ground_speed_kt?, altitude_ft?);
        if speed < MIN_GROUND_SPEED_KT {
            return None;
        }
        let (distance, elevation) = distance_to(fms, &profile.waypoint, speed)?;
        let target = if profile.above_waypoint {
            profile.altitude_ft + elevation?
        } else {
            profile.altitude_ft
        };
        let to_target = distance - profile.before_nm;
        let slope = self.held_slope.unwrap_or(profile.rate_fpm * 60.0 / speed);
        if to_target <= 0.0 || slope <= 0.0 {
            return None;
        }
        let to_descent_nm = to_target - (altitude - target).max(0.0) / slope;
        let to_descent_s = to_descent_nm / speed * 3_600.0;
        let mut event = None;
        if to_descent_s <= NOTICE_S && self.held_slope.is_none() && altitude > target {
            self.held_slope = Some(slope);
            event = Some(VnavEvent::Approaching);
        }
        let near = self.held_slope.is_some() && altitude - target <= TARGET_NEAR_FT;
        if near && !self.near_told {
            self.near_told = true;
            event = Some(VnavEvent::NearTarget);
        }
        let minutes = to_target / speed * 60.0;
        self.path = Some(VnavPath {
            target_ft: target,
            to_target_nm: to_target,
            to_descent_s: self.held_slope.is_none().then_some(to_descent_s),
            above_ft: self
                .held_slope
                .map(|held| altitude - (target + held * to_target)),
            required_fpm: -(altitude - target).max(0.0) / minutes.max(0.05),
            path_fpm: -slope * speed / 60.0,
            near_target: near,
        });
        event
    }

    /// The descent has begun to be followed.
    #[must_use]
    pub fn following(&self) -> bool {
        self.path.is_some_and(|path| path.above_ft.is_some())
    }
}

/// Distance along the plan to the waypoint `ident`, and its elevation.
fn distance_to(fms: &Fms, ident: &str, speed: f64) -> Option<(f64, Option<f64>)> {
    if let Some(leg) = &fms.leg
        && leg.to.point.ident == ident
    {
        let guidance = fms.guidance?;
        return Some((guidance.distance_nm, leg.to.point.elevation_ft));
    }
    // The target may lie after a waypoint the active leg has started at.
    let index = fms.active_index().and_then(|index| index.checked_sub(1));
    if let Some(behind) = index.and_then(|index| fms.plan.points.get(index))
        && behind.point.ident == ident
    {
        let to = fms.leg.as_ref()?.to.point.at;
        let flown = behind.point.at.distance_nm(to) - fms.guidance?.distance_nm;
        return Some((-flown, behind.point.elevation_ft));
    }
    let along = fms.cumulative(speed);
    fms.ahead()
        .iter()
        .zip(along)
        .find(|(p, _)| p.point.ident == ident)
        .map(|(p, (nm, _))| (nm, p.point.elevation_ft))
}

/// The point the descent starts at, along a straight line to the target.
#[must_use]
pub fn descent_start(path: &VnavPath, here: LatLon, course_deg: f64, speed: f64) -> Option<LatLon> {
    let seconds = path.to_descent_s?;
    Some(here.moved(course_deg, seconds / 3_600.0 * speed))
}
