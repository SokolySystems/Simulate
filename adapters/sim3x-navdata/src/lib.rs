//! The navigation database of the Sim3X flight deck, over the data a simulator host has.
//!
//! [`Sim3xNavDb`] answers `sim3x`'s [`NavDb`](sim3x_avionics::navdata::NavDb). Airports, runways,
//! frequencies and magnetic variation come from data embedded in the program. The rest is
//! optional and comes in [`Parts`]: a waypoint pack, a procedure pack, an airspace archive,
//! an obstacle file and a source of terrain heights. A query a missing part would answer
//! returns nothing; it never fails.
//!
//! Everything is read once and never changes afterwards, so a database can be shared
//! between threads and no query waits for another.

mod airports;
mod airspace;
mod airways;
mod database;
mod editions;
mod error;
#[cfg(test)]
mod fixtures;
mod grid;
mod landings;
mod marks;
mod navaids;
mod obstacles;
mod parts;
mod places;
mod procedures;
mod terrain;

pub use database::Sim3xNavDb;
pub use error::NavDataError;
pub use parts::Parts;
pub use terrain::{EllipsoidalTerrain, TerrainHeights};
