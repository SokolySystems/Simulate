//! Altitudes that clear the ground around the aircraft and along its route.

use libm::ceil;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::navdata::NavDb;

/// How far to each side the ground is looked at, nautical miles.
const REACH_NM: f64 = 10.0;
/// Distance between two looks at it, nautical miles.
const STEP_NM: f64 = 2.5;
/// Ground above this is cleared by the larger margin, feet.
const MOUNTAINS_FT: f64 = 5_000.0;
/// Farthest along the leg that is looked at, nautical miles.
const LEG_NM: f64 = 60.0;

/// Altitudes that clear the ground, feet above mean sea level.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SafeAltitudes {
    /// Within ten nautical miles of the aircraft.
    pub around_ft: Option<f64>,
    /// Within ten nautical miles of the leg being flown.
    pub route_ft: Option<f64>,
}

impl SafeAltitudes {
    pub(super) fn from(at: LatLon, leg_end: Option<LatLon>, db: &dyn NavDb) -> Self {
        let steps = (REACH_NM / STEP_NM) as i32;
        let around = (-steps..=steps).filter_map(|north| {
            let across = at.moved(0.0, f64::from(north) * STEP_NM);
            highest(across, 90.0, db)
        });
        let route = leg_end.and_then(|end| {
            let course = at.course_deg(end);
            let along = ceil(at.distance_nm(end).min(LEG_NM) / STEP_NM) as i32;
            (0..=along)
                .filter_map(|step| {
                    let on_leg = at.moved(course, f64::from(step) * STEP_NM);
                    highest(on_leg, course + 90.0, db)
                })
                .max_by(f64::total_cmp)
        });
        Self {
            around_ft: around.max_by(f64::total_cmp).map(cleared),
            route_ft: route.map(cleared),
        }
    }
}

/// The highest ground on a line through `at` toward `course_deg` and back.
fn highest(at: LatLon, course_deg: f64, db: &dyn NavDb) -> Option<f64> {
    let steps = (REACH_NM / STEP_NM) as i32;
    (-steps..=steps)
        .filter_map(|step| db.terrain_ft(at.moved(course_deg, f64::from(step) * STEP_NM)))
        .max_by(f64::total_cmp)
}

/// The altitude that clears `ground_ft`, to the next hundred feet up.
fn cleared(ground_ft: f64) -> f64 {
    let margin = if ground_ft > MOUNTAINS_FT {
        2_000.0
    } else {
        1_000.0
    };
    ceil((ground_ft + margin) / 100.0) * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_is_cleared_by_more_in_the_mountains() {
        assert!((cleared(120.0) - 1_200.0).abs() < 1e-9);
        assert!((cleared(6_010.0) - 8_100.0).abs() < 1e-9);
    }
}
