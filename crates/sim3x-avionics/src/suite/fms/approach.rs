//! The final path of an approach and the vertical guidance down it.

use libm::tan;
use serde::{Deserialize, Serialize};

use crate::earth::{FEET_PER_NM, LatLon, wrap_180};
use crate::navdata::{Airport, ApproachGuidance, FixRole, ProcedureKind, RunwayEnd};
use crate::sensed::GpsFix;

use super::{Fms, PlanPoint, PointOrigin};

/// Glide path angle where none is published, degrees.
const DEFAULT_ANGLE_DEG: f64 = 3.0;
/// Height the path crosses the threshold at, feet.
const THRESHOLD_CROSSING_FT: f64 = 50.0;
/// Full-scale deviation as a fraction of the path angle.
const FULL_SCALE_RATIO: f64 = 0.25;
/// Least full-scale deviation close in, feet.
const MIN_FULL_SCALE_FT: f64 = 50.0;
/// Farthest from the threshold the path is shown, nautical miles.
const RANGE_NM: f64 = 20.0;
/// Widest angle off the final course the path is shown at, degrees.
const SECTOR_DEG: f64 = 35.0;

/// The straight path an approach comes down.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FinalPath {
    /// The runway threshold.
    pub threshold: LatLon,
    /// Its elevation above mean sea level, feet.
    pub elevation_ft: f64,
    /// True final course, degrees.
    pub course_deg: f64,
    /// Angle of the path, degrees.
    pub angle_deg: f64,
}

/// Deviation from the path.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GlidepathSignal {
    /// Height of the path above the aircraft, feet.
    pub up_ft: f64,
    /// The same as a fraction of full scale, up positive, not limited.
    pub up: f64,
    /// Rate of descent that keeps the path at the present ground speed, feet per minute.
    pub path_fpm: f64,
}

impl FinalPath {
    pub(super) fn to_runway(end: &RunwayEnd) -> Self {
        Self {
            threshold: end.threshold,
            elevation_ft: end.elevation_ft,
            course_deg: end.course_deg,
            angle_deg: end
                .glidepath_deg
                .filter(|angle| *angle > 0.0)
                .unwrap_or(DEFAULT_ANGLE_DEG),
        }
    }

    /// Altitude of the path `out_nm` nautical miles before the threshold, feet.
    #[must_use]
    pub fn height_ft(&self, out_nm: f64) -> f64 {
        let slope = tan(self.angle_deg.to_radians());
        self.elevation_ft + THRESHOLD_CROSSING_FT + out_nm * FEET_PER_NM * slope
    }

    /// Where the aircraft at `fix` is about the path.
    #[must_use]
    pub fn deviation(&self, fix: &GpsFix) -> Option<GlidepathSignal> {
        let place = fix.at.about(self.threshold, self.course_deg);
        let out_nm = -place.along_nm;
        if !(0.0..=RANGE_NM).contains(&out_nm) {
            return None;
        }
        let off = wrap_180(fix.at.course_deg(self.threshold) - self.course_deg).abs();
        if off > SECTOR_DEG && out_nm > 0.5 {
            return None;
        }
        let slope = tan(self.angle_deg.to_radians());
        let up_ft = self.height_ft(out_nm) - fix.altitude_ft;
        let full = (out_nm * FEET_PER_NM * slope * FULL_SCALE_RATIO).max(MIN_FULL_SCALE_FT);
        Some(GlidepathSignal {
            up_ft,
            up: up_ft / full,
            path_fpm: -fix.ground_speed_kt * FEET_PER_NM / 60.0 * slope,
        })
    }
}

/// The end of `airport`'s runway `ident`, `04R`.
pub(super) fn runway_end<'a>(airport: &'a Airport, ident: &str) -> Option<&'a RunwayEnd> {
    let wanted = ident.trim_start_matches("RW").trim_start_matches('0');
    airport
        .runways
        .iter()
        .flat_map(|runway| runway.ends.iter())
        .find(|end| end.ident.trim_start_matches('0') == wanted)
}

impl Fms {
    pub(super) fn vertical(&self, fix: &GpsFix) -> Option<GlidepathSignal> {
        let role = self.leg.as_ref()?.to.role;
        let inbound = matches!(role, FixRole::Final | FixRole::MissedApproachPoint);
        if !self.has_glidepath() || !inbound || self.suspended || self.downgraded {
            return None;
        }
        self.final_path?.deviation(fix)
    }

    /// The deviation from the path of an approach whose first legs are being flown, before
    /// that path guides.
    pub(in crate::suite) fn vertical_ahead(&self, fix: &GpsFix) -> Option<GlidepathSignal> {
        let to = &self.leg.as_ref()?.to;
        let before = matches!(to.role, FixRole::Initial | FixRole::Enroute)
            && to.origin == PointOrigin::Procedure(ProcedureKind::Approach);
        if !self.has_glidepath() || !before || self.suspended || self.downgraded {
            return None;
        }
        self.final_path?.deviation(fix)
    }

    /// Altitude of the published descent over `at` on the leg that ends at `to`, feet; none
    /// where the approach has no vertical guidance or that has been lost.
    #[must_use]
    pub fn published_ft(&self, to: &PlanPoint, at: LatLon) -> Option<f64> {
        let inbound = matches!(to.role, FixRole::Final | FixRole::MissedApproachPoint);
        let slope = self.has_glidepath() && !self.downgraded
            || self
                .approach()
                .is_some_and(|loaded| loaded.guidance == ApproachGuidance::Ils);
        let path = self.final_path.filter(|_| inbound && slope)?;
        Some(path.height_ft(path.threshold.distance_nm(at)))
    }

    /// The loaded approach is published with vertical satellite guidance.
    pub(super) fn has_glidepath(&self) -> bool {
        self.approach().is_some_and(|loaded| {
            matches!(
                loaded.guidance,
                ApproachGuidance::Lpv | ApproachGuidance::LnavVnav | ApproachGuidance::LnavPlusV
            )
        })
    }

    /// The glidepath was lost with the final approach fix behind.
    pub(in crate::suite) fn glidepath_lost(&self) -> bool {
        let past_final = |leg: &super::ActiveLeg| leg.to.role == FixRole::MissedApproachPoint;
        self.downgraded && !self.suspended && self.leg.as_ref().is_some_and(past_final)
    }
}
