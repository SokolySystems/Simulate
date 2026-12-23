//! Whether another aircraft comes too close.

use libm::{fabs, sqrt};

use crate::sensed::GpsFix;

/// The airspace kept free around the aircraft, and how long before another one enters it
/// the pilot is told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Protection {
    pub(super) seconds: f64,
    pub(super) height_ft: f64,
    pub(super) within_nm: f64,
}

/// Speed under which the least is protected, as the pilot's guide has it, knots.
const SLOW_KT: f64 = 120.0;

impl Protection {
    /// What is protected around an aircraft that flies as `fix` says. It grows with speed
    /// and with altitude: low and slow aircraft are near airports, where others are near
    /// and no danger. The two lowest levels are those the pilot's guide prints; above ten
    /// thousand feet they are the traffic alert levels of FAA's introduction to TCAS II.
    pub(super) fn around(fix: &GpsFix) -> Self {
        let [seconds, height_ft, within_nm] = match (fix.altitude_ft, fix.ground_speed_kt) {
            (20_000.0.., _) => [48.0, 850.0, 1.3],
            (10_000.0.., _) => [45.0, 850.0, 1.0],
            (_, SLOW_KT..) => [30.0, 800.0, 0.55],
            _ => [20.0, 600.0, 0.2],
        };
        Self {
            seconds,
            height_ft,
            within_nm,
        }
    }

    /// Another aircraft will be inside within the time. `place` is where it is now, north
    /// and east of the aircraft in nautical miles and above it in feet; `moves` how that
    /// changes, in knots and feet per minute.
    pub(super) fn is_entered(&self, place: [f64; 3], moves: [f64; 3]) -> bool {
        let [north, east, above] = place;
        let [to_north, to_east] = [moves[0], moves[1]].map(|kt| kt / 3_600.0);
        let climb = moves[2] / 60.0;
        let level = while_within(climb, above, self.height_ft);
        let near = {
            // The times at which its distance is that of the protected edge.
            let a = to_north * to_north + to_east * to_east;
            let b = north * to_north + east * to_east;
            let c = north * north + east * east - self.within_nm * self.within_nm;
            if a < 1.0e-12 {
                (c <= 0.0).then_some([0.0, f64::INFINITY])
            } else {
                let root = b * b - a * c;
                (root >= 0.0).then(|| [(-b - sqrt(root)) / a, (-b + sqrt(root)) / a])
            }
        };
        let (Some(level), Some(near)) = (level, near) else {
            return false;
        };
        let from = level[0].max(near[0]).max(0.0);
        let to = level[1].min(near[1]).min(self.seconds);
        from <= to
    }
}

/// The times between which `start + rate * t` is no further from zero than `limit`.
fn while_within(rate: f64, start: f64, limit: f64) -> Option<[f64; 2]> {
    if fabs(rate) < 1.0e-9 {
        return (fabs(start) <= limit).then_some([f64::NEG_INFINITY, f64::INFINITY]);
    }
    let [a, b] = [(-limit - start) / rate, (limit - start) / rate];
    Some([a.min(b), a.max(b)])
}
