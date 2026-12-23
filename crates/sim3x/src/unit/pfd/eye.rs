//! Where what is outside appears behind the instruments.

use sim_glass::{Point, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::{FEET_PER_NM, LatLon, wrap_180};

use super::super::cache::Ahead;
use super::{Layout, PX_PER_DEG};

/// Least share of a sight line that must lie ahead: beside and behind nothing is seen.
const AHEAD: f64 = 0.2;
/// How far the round Earth falls away from a level line at one nautical mile, feet. It
/// grows with the square of the distance.
const FALL_FT: f64 = 0.883;

/// The eye of the pilot: where it is and how the aircraft holds it. It sees what the
/// terrain ahead is drawn with, so that symbols lie on the ground they belong to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Eye {
    /// Where the aircraft is.
    pub(super) at: LatLon,
    /// Its height above mean sea level, feet.
    pub(super) altitude_ft: f64,
    heading_true: f64,
    pitch_rad: f64,
    roll_rad: f32,
    centre: Point,
}

impl Eye {
    /// The eye, when position, attitude and heading are known.
    pub(super) fn of(suite: &Suite, at: &Layout) -> Option<Self> {
        let (fix, attitude) = (suite.sensed.gps?, suite.sensed.attitude?);
        Some(Self {
            at: fix.at,
            altitude_ft: fix.altitude_ft,
            heading_true: attitude.heading_deg? + suite.flight.variation_deg,
            pitch_rad: attitude.pitch_deg.to_radians(),
            roll_rad: attitude.roll_deg.to_radians() as f32,
            centre: at.centre,
        })
    }

    /// The bank, radians right wing down.
    pub(super) const fn roll_rad(&self) -> f32 {
        self.roll_rad
    }

    /// How far right of the nose the true bearing `deg` is, degrees.
    pub(super) fn right_deg(&self, deg: f64) -> f64 {
        wrap_180(deg - self.heading_true)
    }

    /// How high the ground of the net reaches above the level `right_deg` of the nose,
    /// degrees.
    pub(super) fn skyline_deg(&self, right_deg: f32, ahead: &Ahead) -> f64 {
        let bearing = self.heading_true + f64::from(right_deg);
        let looks = (1..=20_u8).map(|look| f64::from(look) * 0.3);
        let ups = looks.filter_map(|nm| {
            let ground = ahead.ground_ft(self.at.moved(bearing, nm))?;
            Some(Self::up_deg(nm, ground - self.altitude_ft))
        });
        ups.fold(-90.0, f64::max)
    }

    /// Where the direction `right_deg` of the nose and `up_deg` above the level appears.
    pub(super) fn sight(&self, right_deg: f64, up_deg: f64) -> Option<Point> {
        let (side, forth) = right_deg.to_radians().sin_cos();
        let (up, level) = up_deg.to_radians().sin_cos();
        let (dip, along) = self.pitch_rad.sin_cos();
        let ahead = level * forth * along + up * dip;
        if ahead < AHEAD {
            return None;
        }
        let focal = f64::from(PX_PER_DEG).to_degrees();
        let x = (level * side / ahead * focal) as f32;
        let y = (-(up * along - level * forth * dip) / ahead * focal) as f32;
        let (sin, cos) = (-self.roll_rad).sin_cos();
        Some(pt(
            self.centre.x + x * cos - y * sin,
            self.centre.y + x * sin + y * cos,
        ))
    }

    /// How far above the level something appears that is `above_ft` higher than the
    /// aircraft and `nm` away, degrees.
    pub(super) fn up_deg(nm: f64, above_ft: f64) -> f64 {
        let along = nm.max(0.02) * FEET_PER_NM;
        ((above_ft - FALL_FT * nm * nm) / along).atan().to_degrees()
    }

    /// Where a place on the Earth, `altitude_ft` above mean sea level, appears.
    pub(super) fn place(&self, at: LatLon, altitude_ft: f64) -> Option<Point> {
        let nm = self.at.distance_nm(at);
        let up = Self::up_deg(nm, altitude_ft - self.altitude_ft);
        self.sight(self.right_deg(self.at.course_deg(at)), up)
    }
}
