//! Looking at the ground and the obstacles ahead.

use crate::earth::LatLon;
use crate::navdata::NavDb;
use crate::suite::alerts::AlertLevel;
use crate::suite::settings::{Sensitivity, TerrainSetup};

use super::{HazardAlert, HazardKind, Surroundings};

/// Seconds between two places looked at.
const STEP_S: f64 = 5.0;
/// Clearance below which the aircraft is taken to meet what is ahead, feet.
const MEETS_FT: f64 = 100.0;
/// A warning is given for the nearer half of the way looked along, and is pressing in the
/// nearer half of that.
const WARNING_PART: f64 = 0.5;
/// Below this height over an airport within reach of its runways nothing is said.
const LANDING_FT: f64 = 1_500.0;
/// How near those runways are, nautical miles.
const LANDING_NM: f64 = 2.0;
/// Clearance wanted for each mile from the nearest airport, feet: half the slope of an
/// ordinary approach, so that one flown well is not cautioned against.
const APPROACH_FT_PER_NM: f64 = 160.0;
/// Ground speed below which nothing is looked at, knots.
const SLOW_KT: f64 = 40.0;
/// Half the width of the way looked along beside the aircraft, nautical miles, and how much
/// of the distance is added to it.
const WAY_NM: [f64; 2] = [0.15, 0.05];

impl Sensitivity {
    fn gives(self, alert: &HazardAlert) -> bool {
        let warning = alert.level == AlertLevel::Warning;
        match self {
            Self::Off => false,
            Self::Low => warning,
            Self::Medium => warning || alert.pressing,
            Self::High => true,
        }
    }
}

/// Keeps the most urgent alert of those that are wanted.
struct Found(Option<HazardAlert>);

impl Found {
    fn add(&mut self, alert: Option<HazardAlert>, wanted: Sensitivity) {
        let Some(alert) = alert.filter(|alert| wanted.gives(alert)) else {
            return;
        };
        if self.0.is_none_or(|was| alert.urgency() > was.urgency()) {
            self.0 = Some(alert);
        }
    }
}

/// The way ahead of the aircraft and the clearance it wants.
struct Way<'a> {
    fix: &'a crate::sensed::GpsFix,
    airport: Option<LatLon>,
    caution_ft: f64,
    seconds: f64,
}

impl Way<'_> {
    /// Where the aircraft will be, and how high. A climb is not counted on to clear the
    /// ground; a descent is.
    fn place(&self, ahead_s: f64) -> (LatLon, f64) {
        let nm = self.fix.ground_speed_kt * ahead_s / 3_600.0;
        let sinks_s = ahead_s.min(self.seconds * WARNING_PART);
        (
            self.fix.at.moved(self.fix.track_deg, nm),
            self.fix.altitude_ft + self.fix.vertical_fpm.min(0.0) / 60.0 * sinks_s,
        )
    }

    /// The alert of something whose top is at `top_ft`.
    fn judge(
        &self,
        kind: HazardKind,
        (at, top_ft): (LatLon, f64),
        ahead_s: f64,
    ) -> Option<HazardAlert> {
        let (_, height) = self.place(ahead_s);
        let clearance = height - top_ft;
        let wanted = self.airport.map_or(self.caution_ft, |airport| {
            let landing = MEETS_FT + airport.distance_nm(at) * APPROACH_FT_PER_NM;
            landing.min(self.caution_ft)
        });
        if clearance >= wanted {
            return None;
        }
        let meets = clearance < MEETS_FT;
        let warning_s = self.seconds * WARNING_PART;
        let warning = meets && ahead_s <= warning_s;
        Some(HazardAlert {
            kind,
            level: if warning {
                AlertLevel::Warning
            } else {
                AlertLevel::Caution
            },
            pressing: if warning {
                ahead_s <= warning_s / 2.0
            } else {
                meets
            },
            at: Some(at),
        })
    }
}

/// The most urgent hazard ahead.
pub(super) fn look(
    around: &Surroundings<'_>,
    setup: &TerrainSetup,
    db: &dyn NavDb,
) -> Option<HazardAlert> {
    let fix = around.fix?;
    if around.on_ground || fix.ground_speed_kt < SLOW_KT {
        return None;
    }
    let mut found = Found(None);
    found.add(descent_rate(around), setup.descent_rate);
    let airport = around.airport.map(|airport| airport.at);
    let landing = airport.is_some_and(|at| at.distance_nm(fix.at) < LANDING_NM)
        && around.above_ground_ft.is_none_or(|ft| ft < LANDING_FT);
    if landing {
        return found.0;
    }
    let way = Way {
        fix,
        airport,
        caution_ft: setup.caution.ft(),
        seconds: setup.look_ahead.seconds(),
    };
    if setup.ground != Sensitivity::Off {
        found.add(ground(&way, setup.ground, db), setup.ground);
    }
    if setup.obstacles != Sensitivity::Off {
        let reach = fix.ground_speed_kt * way.seconds / 3_600.0;
        for obstacle in db.obstacles(fix.at, reach.max(0.5)) {
            let leg = obstacle.at.about(fix.at, fix.track_deg);
            let [beside, widening] = WAY_NM;
            if leg.along_nm < 0.0 || leg.across_nm.abs() > beside + leg.along_nm * widening {
                continue;
            }
            let ahead_s = leg.along_nm / fix.ground_speed_kt * 3_600.0;
            if ahead_s > way.seconds {
                continue;
            }
            let top = (obstacle.at, obstacle.top_msl_ft);
            found.add(
                way.judge(HazardKind::Obstacle, top, ahead_s),
                setup.obstacles,
            );
        }
    }
    found.0
}

/// The most urgent alert of the ground ahead. Its place is where the aircraft would first
/// hit, or come closest when it would pass over.
fn ground(way: &Way<'_>, wanted: Sensitivity, db: &dyn NavDb) -> Option<HazardAlert> {
    let mut found = Found(None);
    let mut closest: Option<(f64, LatLon)> = None;
    let mut ahead_s = 0.0;
    while ahead_s <= way.seconds {
        let (at, height) = way.place(ahead_s);
        if let Some(ground) = db.terrain_ft(at) {
            let clearance = height - ground;
            if closest.is_none_or(|(least, _)| least > 0.0 && clearance < least) {
                closest = Some((clearance, at));
            }
            let alert = way.judge(HazardKind::Terrain, (at, ground), ahead_s);
            found.add(alert, wanted);
        }
        ahead_s += STEP_S;
    }
    found.0.map(|alert| HazardAlert {
        at: closest.map(|(_, at)| at),
        ..alert
    })
}

/// Coming down too fast for the height left.
fn descent_rate(around: &Surroundings<'_>) -> Option<HazardAlert> {
    let above = around.above_ground_ft.filter(|ft| *ft < 2_450.0)?;
    let sink = -around.vs_fpm;
    let limit = |fpm: f64, per_ft: f64| sink > fpm + per_ft * above;
    let (level, pressing) = if limit(1_500.0, 1.6) {
        // Seconds to the ground.
        (AlertLevel::Warning, above / sink * 60.0 < 10.0)
    } else if limit(1_200.0, 1.1) {
        (AlertLevel::Caution, limit(1_350.0, 1.35))
    } else {
        return None;
    };
    Some(HazardAlert {
        kind: HazardKind::DescentRate,
        level,
        pressing,
        at: None,
    })
}
