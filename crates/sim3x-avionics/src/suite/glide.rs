//! How far the aircraft can glide, and the best airport it can reach.

use alloc::vec::Vec;
use core::cmp::Ordering;
use libm::{cos, floor, sin, sqrt};
use serde::{Deserialize, Serialize};

use crate::aircraft::Aircraft;
use crate::earth::{FEET_PER_NM, LatLon, wrap_180, wrap_360};
use crate::navdata::{Airport, NavDb, NavPoint, Obstacle, PointKind, Surface};

use super::flight::Wind;

#[cfg(test)]
mod tests;

/// Directions the ring is worked out in.
const DIRECTIONS: u16 = 36;
/// Distance between two looks at the terrain, nautical miles.
const STEP_NM: f64 = 0.5;
/// Farthest glide looked at, nautical miles.
const FARTHEST_NM: f64 = 60.0;
/// Airports weighed.
const CANDIDATES: usize = 12;
/// Height over the airport that leaves room for a circuit, feet.
const AMPLE_FT: f64 = 1_000.0;
/// How fast the aircraft is turned toward the airport, degrees a second.
const TURN_DEG_S: f64 = 3.0;

/// The glide.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Glide {
    /// Where a glide in each direction meets the ground, clockwise from north.
    pub ring: Vec<LatLon>,
    /// The best airport within reach.
    pub best: Option<NavPoint>,
}

/// Where a glide starts.
#[derive(Debug, Clone, Copy)]
pub(super) struct Start {
    pub(super) at: LatLon,
    pub(super) altitude_ft: f64,
    /// The way the aircraft flies, true degrees.
    pub(super) track_deg: f64,
    pub(super) wind: Option<Wind>,
}

impl Start {
    /// Distance flown over the ground for each nautical mile flown through the air,
    /// going toward the true course `course_deg`.
    fn ground_share(&self, aircraft: &Aircraft, course_deg: f64) -> f64 {
        let Some(wind) = self.wind else { return 1.0 };
        let course = course_deg.to_radians();
        let along = wind.toward_north_kt * cos(course) + wind.toward_east_kt * sin(course);
        let across = wind.toward_east_kt * cos(course) - wind.toward_north_kt * sin(course);
        let speed = aircraft.glide_kt;
        let forward = sqrt((speed * speed - across * across).max(0.0));
        ((forward + along) / speed).max(0.0)
    }

    /// Altitude left after gliding `nm` over the ground toward `course_deg`, feet.
    fn altitude_after(&self, aircraft: &Aircraft, course_deg: f64, nm: f64) -> f64 {
        let share = self.ground_share(aircraft, course_deg);
        if share < 0.05 {
            return f64::NEG_INFINITY;
        }
        self.altitude_ft - nm * FEET_PER_NM / (aircraft.glide_ratio * share)
    }

    /// Height the turn from the way the aircraft flies toward `course_deg` costs, feet.
    fn turn_costs_ft(&self, aircraft: &Aircraft, course_deg: f64) -> f64 {
        let seconds = wrap_180(course_deg - self.track_deg).abs() / TURN_DEG_S;
        let nm = aircraft.glide_kt * seconds / 3_600.0;
        nm * FEET_PER_NM / aircraft.glide_ratio
    }
}

/// The ground and what stands on it, round where the glide starts.
struct Below<'a> {
    start: Start,
    aircraft: &'a Aircraft,
    db: &'a dyn NavDb,
    obstacles: Vec<Ahead>,
}

/// An obstacle as it lies from where the glide starts.
#[derive(Debug, Clone, Copy)]
struct Ahead {
    course_deg: f64,
    nm: f64,
    top_ft: f64,
}

impl Ahead {
    fn seen_from(at: LatLon, obstacle: &Obstacle) -> Self {
        Self {
            course_deg: at.course_deg(obstacle.at),
            nm: at.distance_nm(obstacle.at),
            top_ft: obstacle.top_msl_ft,
        }
    }
}

impl Glide {
    /// Works the glide out from `start`.
    pub(super) fn from(start: Start, aircraft: &Aircraft, db: &dyn NavDb) -> Self {
        let mut below = Below {
            start,
            aircraft,
            db,
            obstacles: Vec::new(),
        };
        // Only what stands where the glide passes over open ground can end it.
        let open = (0..DIRECTIONS).map(|index| below.reach_nm(direction(index)));
        let farthest = open.fold(0.0, f64::max);
        let obstacles = db.obstacles(start.at, farthest);
        let seen = |obstacle| Ahead::seen_from(start.at, obstacle);
        below.obstacles = obstacles.iter().map(seen).collect();
        let ring = (0..DIRECTIONS)
            .map(|index| {
                let course = direction(index);
                start.at.moved(course, below.reach_nm(course))
            })
            .collect();
        Self {
            ring,
            best: below.best_airport(),
        }
    }
}

/// The course of one of the directions the ring is worked out in.
fn direction(index: u16) -> f64 {
    f64::from(index) * 360.0 / f64::from(DIRECTIONS)
}

/// The direction of the ring nearest to `course_deg`.
fn nearest_direction(course_deg: f64) -> f64 {
    let apart = 360.0 / f64::from(DIRECTIONS);
    wrap_360(floor(course_deg / apart + 0.5) * apart)
}

impl Below<'_> {
    /// How far a glide toward `course_deg` goes before the ground, or before an obstacle on
    /// the way that it does not clear.
    fn reach_nm(&self, course_deg: f64) -> f64 {
        let start = self.start;
        let mut nm = 0.0;
        while nm < FARTHEST_NM {
            let next = nm + STEP_NM;
            let ground = self
                .db
                .terrain_ft(start.at.moved(course_deg, next))
                .unwrap_or(0.0);
            if start.altitude_after(self.aircraft, course_deg, next) <= ground {
                break;
            }
            nm = next;
        }
        let half = 180.0 / f64::from(DIRECTIONS);
        let ahead = self.obstacles.iter().filter(|obstacle| {
            let height = start.altitude_after(self.aircraft, course_deg, obstacle.nm);
            wrap_180(obstacle.course_deg - course_deg).abs() <= half && height <= obstacle.top_ft
        });
        ahead.map(|obstacle| obstacle.nm).fold(nm, f64::min)
    }

    /// The best airport the glide reaches.
    fn best_airport(&self) -> Option<NavPoint> {
        let start = self.start;
        self.db
            .nearest(PointKind::Airport, start.at, CANDIDATES)
            .into_iter()
            .filter_map(|point| {
                let course = start.at.course_deg(point.at);
                let nm = start.at.distance_nm(point.at);
                let arrival = start.altitude_after(self.aircraft, course, nm)
                    - start.turn_costs_ft(self.aircraft, course);
                let above = arrival - point.elevation_ft?;
                let within = self.reach_nm(nearest_direction(course)) + STEP_NM >= nm;
                let airport = self.db.airport(&point.ident)?;
                let merit = Merit::of(&airport, above, start.wind)?;
                (above > 0.0 && within).then_some((merit, point))
            })
            .max_by(|(a, _), (b, _)| a.against(b))
            .map(|(_, point)| point)
    }
}

/// What speaks for an airport, what counts most first.
#[derive(Debug, Clone, Copy)]
struct Merit {
    /// The aircraft arrives with height for a circuit.
    ample: bool,
    /// Its longest runway is paved.
    hard: bool,
    length_ft: f64,
    /// How far that runway points into the wind, knots of head wind.
    head_wind_kt: f64,
}

impl Merit {
    fn of(airport: &Airport, above_ft: f64, wind: Option<Wind>) -> Option<Self> {
        let hard = |surface: &str| Surface::named(surface) == Surface::Hard;
        let runway = airport.runways.iter().max_by(|a, b| {
            let paved = hard(&a.surface).cmp(&hard(&b.surface));
            paved.then(a.length_ft.total_cmp(&b.length_ft))
        })?;
        let head_wind = |wind: Wind| {
            let along = |course: f64| cos(wrap_180(course - wind.from_deg()).to_radians());
            let ends = runway.ends.iter().map(|end| along(end.course_deg));
            ends.fold(0.0, f64::max) * wind.speed_kt()
        };
        Some(Self {
            ample: above_ft >= AMPLE_FT,
            hard: hard(&runway.surface),
            length_ft: runway.length_ft,
            head_wind_kt: wind.map_or(0.0, head_wind),
        })
    }

    fn against(&self, other: &Self) -> Ordering {
        let ample = self.ample.cmp(&other.ample);
        ample
            .then(self.hard.cmp(&other.hard))
            .then(self.length_ft.total_cmp(&other.length_ft))
            .then(self.head_wind_kt.total_cmp(&other.head_wind_kt))
    }
}
