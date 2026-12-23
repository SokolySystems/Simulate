//! How far the aircraft can glide, and the best airport it can reach.

use serde::{Deserialize, Serialize};

use crate::aircraft::Aircraft;
use crate::earth::{FEET_PER_NM, LatLon, wrap_180};
use crate::navdata::{Airport, NavDb, NavPoint, PointKind};

use super::flight::Wind;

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
    pub(super) wind: Option<Wind>,
}

impl Start {
    /// Distance flown over the ground for each nautical mile flown through the air,
    /// going toward the true course `course_deg`.
    fn ground_share(&self, aircraft: &Aircraft, course_deg: f64) -> f64 {
        let Some(wind) = self.wind else { return 1.0 };
        let course = course_deg.to_radians();
        let along = wind.toward_north_kt * course.cos() + wind.toward_east_kt * course.sin();
        let across = wind.toward_east_kt * course.cos() - wind.toward_north_kt * course.sin();
        let speed = aircraft.glide_kt;
        let forward = (speed * speed - across * across).max(0.0).sqrt();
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
}

impl Glide {
    /// Works the glide out from `start`.
    pub(super) fn from(start: Start, aircraft: &Aircraft, db: &dyn NavDb) -> Self {
        let ring = (0..DIRECTIONS)
            .map(|index| {
                let course = f64::from(index) * 360.0 / f64::from(DIRECTIONS);
                start
                    .at
                    .moved(course, reach_nm(start, aircraft, course, db))
            })
            .collect();
        Self {
            ring,
            best: best_airport(start, aircraft, db),
        }
    }
}

/// How far a glide toward `course_deg` goes before the ground.
fn reach_nm(start: Start, aircraft: &Aircraft, course_deg: f64, db: &dyn NavDb) -> f64 {
    let mut nm = 0.0;
    while nm < FARTHEST_NM {
        let next = nm + STEP_NM;
        let ground = db
            .terrain_ft(start.at.moved(course_deg, next))
            .unwrap_or(0.0);
        if start.altitude_after(aircraft, course_deg, next) <= ground {
            break;
        }
        nm = next;
    }
    nm
}

/// The airport to glide to: ample height before a paved runway, before its length, before
/// its alignment with the wind.
fn best_airport(start: Start, aircraft: &Aircraft, db: &dyn NavDb) -> Option<NavPoint> {
    db.nearest(PointKind::Airport, start.at, CANDIDATES)
        .into_iter()
        .filter_map(|point| {
            let course = start.at.course_deg(point.at);
            let nm = start.at.distance_nm(point.at);
            let arrival = start.altitude_after(aircraft, course, nm);
            let above = arrival - point.elevation_ft?;
            let airport = db.airport(&point.ident)?;
            (above > 0.0).then(|| (score(&airport, above, start.wind), point))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, point)| point)
}

fn score(airport: &Airport, above_ft: f64, wind: Option<Wind>) -> f64 {
    let runway = airport
        .runways
        .iter()
        .max_by(|a, b| a.length_ft.total_cmp(&b.length_ft));
    let Some(runway) = runway else { return 0.0 };
    let paved = ["ASPH", "CONC", "PAVED"]
        .iter()
        .any(|name| runway.surface.to_ascii_uppercase().contains(name));
    let into_wind = wind.map_or(0.0, |wind| {
        runway
            .ends
            .iter()
            .map(|end| {
                wrap_180(end.course_deg - wind.from_deg())
                    .to_radians()
                    .cos()
            })
            .fold(0.0, f64::max)
            * wind.speed_kt().min(30.0)
    });
    let ample = if above_ft >= AMPLE_FT { 10_000.0 } else { 0.0 };
    let hard = if paved { 5_000.0 } else { 0.0 };
    ample + hard + runway.length_ft.min(4_000.0) + into_wind * 10.0
}
