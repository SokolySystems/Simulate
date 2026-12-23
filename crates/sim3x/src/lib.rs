//! Sim3X: a touch-controlled integrated flight display and the avionics behind it.
//!
//! [`suite::Suite`] is the avionics: it takes what the sensors measure, keeps what the
//! pilots select, and works out navigation, the flight director, the engine monitor and
//! the alerts. A display draws from a copy of the suite and turns touches, knobs and keys
//! into [`command::Command`]s for it. Neither reads a sensor, a file or a clock: the host
//! gives them [`sensed::Sensed`] data, a [`navdata::NavDb`] and the time step.

pub mod aircraft;
pub mod command;
pub mod demo;
pub mod earth;
pub mod face;
pub mod navdata;
pub mod sensed;
pub mod suite;
pub mod unit;

pub use command::Command;
pub use suite::Suite;
pub use unit::DisplayUnit;
