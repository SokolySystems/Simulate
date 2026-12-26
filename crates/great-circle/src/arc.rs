//! The part of a great circle between two places.

use glam::DVec3;
use libm::{asin, atan2, cos, sin};

use crate::LatLon;

/// The shorter great circle between two places.
#[derive(Clone, Copy, Debug)]
pub struct Arc {
    from: DVec3,
    to: DVec3,
    /// Unit normal of the plane of the circle, to the left of the way. `None` when the ends are the
    /// same place or opposite ones, which leaves the circle open.
    left: Option<DVec3>,
}

/// Where a place is as seen from a whole great circle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CircleOffset {
    /// From the start of the arc to abeam the place, radians. Negative before the start.
    pub along_rad: f64,
    /// From the circle to the place, radians. Positive to the right of the way.
    pub right_rad: f64,
}

/// The part of an arc that is nearest to a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NearestOnArc {
    /// From the start of the arc to its nearest part, radians.
    pub along_rad: f64,
    /// From there to the place, radians.
    pub away_rad: f64,
}

impl Arc {
    /// The arc from one place to another.
    #[must_use]
    pub fn between(from: LatLon, to: LatLon) -> Self {
        let (from, to) = (from.unit_vector(), to.unit_vector());
        Self {
            from,
            to,
            left: direction(from.cross(to)),
        }
    }

    /// Length, radians.
    #[must_use]
    pub fn length_rad(&self) -> f64 {
        angle(self.from, self.to)
    }

    /// The place `along_rad` from the start.
    #[must_use]
    pub fn at(&self, along_rad: f64) -> LatLon {
        let ahead = self
            .left
            .map_or(DVec3::ZERO, |left| left.cross(self.from) * sin(along_rad));
        LatLon::from_unit_vector(self.from * cos(along_rad) + ahead)
    }

    /// Where `place` is as seen from the whole circle of this arc. For an arc without a circle,
    /// the distance from its start, and zero to the side.
    #[must_use]
    pub fn offset(&self, place: LatLon) -> CircleOffset {
        let place = place.unit_vector();
        let Some(left) = self.left else {
            let along_rad = angle(self.from, place);
            return CircleOffset {
                along_rad,
                // Not a number when a coordinate is not one.
                right_rad: along_rad * 0.0,
            };
        };
        CircleOffset {
            along_rad: atan2(place.dot(left.cross(self.from)), place.dot(self.from)),
            right_rad: -asin(place.dot(left).clamp(-1.0, 1.0)),
        }
    }

    /// The part of this arc that is nearest to `place`.
    #[must_use]
    pub fn nearest(&self, place: LatLon) -> NearestOnArc {
        let place = place.unit_vector();
        let abeam = self.left.and_then(|left| {
            direction(place - left * place.dot(left)).filter(|foot| self.spans(left, *foot))
        });
        if let Some(foot) = abeam {
            return NearestOnArc {
                along_rad: angle(self.from, foot),
                away_rad: angle(place, foot),
            };
        }
        let (to_start, to_end) = (angle(place, self.from), angle(place, self.to));
        if to_start <= to_end {
            NearestOnArc {
                along_rad: 0.0,
                away_rad: to_start,
            }
        } else {
            NearestOnArc {
                along_rad: self.length_rad(),
                // Not a number when either end is not a place.
                away_rad: to_end + to_start * 0.0,
            }
        }
    }

    /// Angle from the start of this arc to the place where it crosses `other`, radians.
    #[must_use]
    pub fn crossing_rad(&self, other: &Self) -> Option<f64> {
        let (left, other_left) = (self.left?, other.left?);
        let line = direction(left.cross(other_left))?;
        [line, -line]
            .into_iter()
            .find(|point| self.spans(left, *point) && other.spans(other_left, *point))
            .map(|point| angle(self.from, point))
    }

    /// Whether `point`, which lies on the circle, is between the ends.
    fn spans(&self, left: DVec3, point: DVec3) -> bool {
        left.dot(self.from.cross(point)) >= 0.0 && left.dot(point.cross(self.to)) >= 0.0
    }
}

/// Where the true course `bearing_a_deg` from `a` meets the true course `bearing_b_deg` from `b`,
/// if that is ahead of both and less than `within_rad` from each. `None` from a pole, which has no
/// north.
#[must_use]
pub fn courses_meet(
    a: LatLon,
    bearing_a_deg: f64,
    b: LatLon,
    bearing_b_deg: f64,
    within_rad: f64,
) -> Option<LatLon> {
    if [a, b]
        .iter()
        .any(|place| cos(place.lat_deg.to_radians()).abs() < 1e-9)
    {
        return None;
    }
    let (at_a, ahead_a) = (a.unit_vector(), a.ahead(bearing_a_deg));
    let (at_b, ahead_b) = (b.unit_vector(), b.ahead(bearing_b_deg));
    let line = direction(at_a.cross(ahead_a).cross(at_b.cross(ahead_b)))?;
    [line, -line]
        .into_iter()
        .find(|point| {
            angle(at_a, *point) < within_rad
                && angle(at_b, *point) < within_rad
                && ahead_a.dot(*point) > 0.0
                && ahead_b.dot(*point) > 0.0
        })
        .map(LatLon::from_unit_vector)
}

/// Unit vector along `vector`, or `None` where only rounding is left of it, whose direction would be
/// arbitrary.
fn direction(vector: DVec3) -> Option<DVec3> {
    let length = vector.length();
    (length > 1.0e-12).then(|| vector / length)
}

fn angle(a: DVec3, b: DVec3) -> f64 {
    atan2(a.cross(b).length(), a.dot(b))
}
