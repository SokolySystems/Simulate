//! Draws the maps a display unit asks for.
//!
//! A [`sim_glass::UnitFrame`] names its maps and says where each looks. [`GlassMaps`]
//! draws every one with the map engine into a texture of its own, and hands the textures
//! to [`sim_glass_view::UnitView`] by name. A map from above lies in the same Web Mercator
//! projection the unit places its symbols with; terrain through the windscreen is a pinhole
//! picture about the aircraft symbol at the scale the unit draws there. Published charts
//! come from archives on the local disk ([`Charts`]).
//!
//! The maps look from the position and attitude in the frame, which are the aircraft's own
//! estimate, and know nothing of the simulation around it.

mod attribution;
mod camera;
mod charts;
mod error;
mod maps;
mod palette;
mod sources;
mod style;
mod surface;
#[cfg(test)]
mod tests;
mod vectors;

pub use charts::{ChartArchive, Charts};
pub use error::{ChartError, GlassMapError};
pub use maps::GlassMaps;
pub use sources::{MapSources, Pacing};
