//! Small packs in the real formats, so tests read them through the real readers.

mod airspace;
mod procedures;
mod waypoints;

pub(crate) use airspace::{Shelf, airspace_archive};
pub(crate) use procedures::delaware_pack;
pub(crate) use waypoints::{Waypoint, waypoint_pack};
