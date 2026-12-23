//! Sim3X: a touch-controlled integrated flight display.
//!
//! A [`DisplayUnit`] draws its pages from a copy of the avionics, a
//! [`sim3x_avionics::Suite`], and turns touches, knobs and keys into
//! [`sim3x_avionics::Command`]s for them. It reads no sensor, file or clock: the host gives
//! it the avionics, a [`sim3x_avionics::navdata::NavDb`] and the time.

pub mod face;
pub mod unit;

pub use unit::DisplayUnit;
