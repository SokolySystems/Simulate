//! Looking at the ground and the obstacles ahead.

use crate::earth::LatLon;
use crate::navdata::NavDb;
use crate::suite::alerts::AlertLevel;
use crate::suite::settings::HazardSetup;

use super::{HazardAlert, HazardKind, Surroundings};

/// The flight path is looked along this far for a warning, seconds.
const WARNING_S: f64 = 30.0;
/// And this far for a caution.
const CAUTION_S: f64 = 60.0;
/// Seconds between two places looked at.
const STEP_S: f64 = 5.0;
/// Clearance below which a warning is given, feet.
const WARNING_FT: f64 = 100.0;
/// Below this height over an airport within reach of its runways nothing is said.
const LANDING_FT: f64 = 1_500.0;
/// How near those runways are, nautical miles.
const LANDING_NM: f64 = 2.0;
/// Ground speed below which nothing is looked at, knots.
const SLOW_KT: f64 = 40.0;

/// Clearance a caution wants `airport_nm` from the nearest airport, feet: less where an
/// aircraft descends to land.
fn wanted_ft(airport_nm: Option<f64>) -> f64 {
    match airport_nm {
        Some(nm) if nm < 5.0 => 150.0,
        Some(nm) if nm < 15.0 => 300.0,
        _ => 500.0,
    }
}

fn worse(a: Option<HazardAlert>, b: Option<HazardAlert>) -> Option<HazardAlert> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b.level > a.level { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// The most urgent hazard ahead.
pub(super) fn look(
    around: &Surroundings<'_>,
    setup: &HazardSetup,
    db: &dyn NavDb,
) -> Option<HazardAlert> {
    let fix = around.fix?;
    if around.on_ground || fix.ground_speed_kt < SLOW_KT {
        return None;
    }
    let airport_nm = around.airport.map(|airport| airport.at.distance_nm(fix.at));
    let descent = setup.descent_rate.then(|| descent_rate(around)).flatten();
    let landing = airport_nm.is_some_and(|nm| nm < LANDING_NM)
        && around.above_ground_ft.is_none_or(|ft| ft < LANDING_FT);
    if landing {
        return descent;
    }
    let wanted = wanted_ft(airport_nm);
    let judge = |kind, clearance: f64, ahead_s: f64, at: LatLon| {
        let level = if clearance < WARNING_FT && ahead_s <= WARNING_S {
            AlertLevel::Warning
        } else if clearance < wanted {
            AlertLevel::Caution
        } else {
            return None;
        };
        Some(HazardAlert {
            kind,
            level,
            at: Some(at),
        })
    };
    // A climb is not counted on to clear the ground; a descent is.
    let sinking = fix.vertical_fpm.min(0.0) / 60.0;
    let place = |ahead_s: f64| {
        let nm = fix.ground_speed_kt * ahead_s / 3_600.0;
        (
            fix.at.moved(fix.track_deg, nm),
            fix.altitude_ft + sinking * ahead_s.min(WARNING_S),
        )
    };
    let mut found = descent;
    if setup.terrain {
        let mut ahead_s = 0.0;
        while ahead_s <= CAUTION_S {
            let (at, height) = place(ahead_s);
            if let Some(ground) = db.terrain_ft(at) {
                found = worse(
                    found,
                    judge(HazardKind::Terrain, height - ground, ahead_s, at),
                );
            }
            ahead_s += STEP_S;
        }
    }
    if setup.obstacles {
        let reach = fix.ground_speed_kt * CAUTION_S / 3_600.0;
        for obstacle in db.obstacles(fix.at, reach.max(0.5)) {
            let leg = obstacle.at.about(fix.at, fix.track_deg);
            if leg.along_nm < 0.0 || leg.across_nm.abs() > 0.15 + leg.along_nm * 0.05 {
                continue;
            }
            let ahead_s = leg.along_nm / fix.ground_speed_kt * 3_600.0;
            let (_, height) = place(ahead_s);
            let clearance = height - obstacle.top_msl_ft;
            found = worse(
                found,
                judge(HazardKind::Obstacle, clearance, ahead_s, obstacle.at),
            );
        }
    }
    found
}

/// Coming down too fast for the height left.
fn descent_rate(around: &Surroundings<'_>) -> Option<HazardAlert> {
    let above = around.above_ground_ft.filter(|ft| *ft < 2_450.0)?;
    let sink = -around.vs_fpm;
    let level = if sink > 1_500.0 + 1.6 * above {
        AlertLevel::Warning
    } else if sink > 1_200.0 + 1.1 * above {
        AlertLevel::Caution
    } else {
        return None;
    };
    Some(HazardAlert {
        kind: HazardKind::DescentRate,
        level,
        at: None,
    })
}
