//! Places flown over, each with its time.

use alloc::vec::Vec;
use libm::round;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;

/// Steps in a degree: one is about a metre.
const PER_DEGREE: f64 = 100_000.0;

/// A place flown over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailPoint {
    /// Where.
    pub at: LatLon,
    /// When, whole seconds since 1970; zero while the time was not known.
    pub utc_s: f64,
}

/// A row of places.
///
/// A panel on another device is sent the whole of it many times a second, so each place
/// is kept as its small difference from the one before: latitude, longitude and time.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Trail {
    steps: Vec<[i32; 3]>,
    end: [i32; 3],
}

fn whole(point: TrailPoint) -> [i32; 3] {
    [
        round(point.at.lat_deg * PER_DEGREE) as i32,
        round(point.at.lon_deg * PER_DEGREE) as i32,
        round(point.utc_s) as i32,
    ]
}

fn joined(a: [i32; 3], b: [i32; 3], join: impl Fn(i32, i32) -> i32) -> [i32; 3] {
    let ([a0, a1, a2], [b0, b1, b2]) = (a, b);
    [join(a0, b0), join(a1, b1), join(a2, b2)]
}

impl Trail {
    /// Puts a place at the end.
    pub fn push(&mut self, point: TrailPoint) {
        let end = whole(point);
        self.steps.push(joined(end, self.end, i32::wrapping_sub));
        self.end = end;
    }

    /// Takes the first place out.
    pub fn drop_first(&mut self) {
        if self.steps.is_empty() {
            return;
        }
        let gone = self.steps.remove(0);
        match self.steps.first_mut() {
            Some(first) => *first = joined(*first, gone, i32::wrapping_add),
            None => self.end = [0; 3],
        }
    }

    /// The places, the earliest first.
    pub fn points(&self) -> impl Iterator<Item = TrailPoint> + '_ {
        self.steps.iter().scan([0; 3], |now, step| {
            *now = joined(*now, *step, i32::wrapping_add);
            let [lat, lon, utc] = *now;
            Some(TrailPoint {
                at: LatLon::new(f64::from(lat) / PER_DEGREE, f64::from(lon) / PER_DEGREE),
                utc_s: f64::from(utc),
            })
        })
    }

    /// Every place is on the Earth.
    pub(super) fn is_sound(&self) -> bool {
        self.points().all(|point| point.at.is_on_earth())
    }

    /// How many places there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.steps.len()
    }

    /// There is none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Length along the places, nautical miles.
    #[must_use]
    pub fn length_nm(&self) -> f64 {
        let next = self.points().skip(1);
        let legs = self.points().zip(next);
        legs.map(|(a, b)| a.at.distance_nm(b.at))
            .fold(0.0, |sum, nm| sum + nm)
    }

    /// Every second place, and the last.
    #[must_use]
    pub fn thinned(&self) -> Self {
        let last = self.len().saturating_sub(1);
        let places = self.points().enumerate();
        places
            .filter(|(index, _)| index.is_multiple_of(2) || *index == last)
            .map(|(_, point)| point)
            .collect()
    }
}

impl FromIterator<TrailPoint> for Trail {
    fn from_iter<I: IntoIterator<Item = TrailPoint>>(points: I) -> Self {
        let mut trail = Self::default();
        for point in points {
            trail.push(point);
        }
        trail
    }
}
