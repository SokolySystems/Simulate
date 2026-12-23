//! The Sim3X panel in a window, whoever's window it is: the simulator's, over the outside
//! view, or the whole screen of a tablet beside it.
//!
//! [`Panel`] draws the display with its maps in its bezel and the autopilot's mode
//! controller above it, from the avionics it is shown. The fingers, the mouse and its wheel
//! come back as [`CrewAction`]s for whoever flies those avionics. To a panel on another
//! device go [`Published`] avionics, with the [`Ground`] around the aircraft. Either host
//! can keep a [`DataLog`] of the flight.

mod crew;
mod data_log;
mod error;
mod panel;
mod placement;
mod remote;
#[cfg(test)]
mod tests;

pub use crew::CrewAction;
pub use data_log::{DataLog, DataLogError};
pub use error::PanelError;
pub use panel::{Panel, Shown};
pub use placement::{GlassSize, standard_margin_px};
pub use remote::{Ground, PROTOCOL, Published, Received, Survey};
