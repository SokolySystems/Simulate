//! Great-circle geometry on a sphere: distance, course, destination, offset from a leg, and
//! where two courses meet.
//!
//! The simulator, the flight deck and its bridges all take these numbers from here, so a
//! distance is the same in the nav log, on the map and in the search list
//! (`scripts/check-great-circle.sh`). For positions on the ellipsoid, heights and tangent
//! planes use `world_core`.
//!
//! A coordinate that is not a number gives a result that is not a number. It never gives a
//! distance of zero, which a search for the nearest point would take for a match.

mod arc;
mod place;
mod sphere;

pub use arc::{Arc, CircleOffset, NearestOnArc, courses_meet};
pub use place::LatLon;
pub use sphere::{Bounds, EARTH_MEAN_RADIUS_M, Leg, METRES_PER_NM, Sphere};

#[cfg(test)]
mod tests;
