//! The avionics of Sim3X, a touch-controlled integrated flight display.
//!
//! [`suite::Suite`] takes what the sensors measure, keeps what the pilots select, and works
//! out navigation, the flight director, the engine monitor and the alerts. It is a function
//! of its state, its inputs and the time step: it reads no sensor, file or clock, knows no
//! display, and needs no operating system. The host gives it [`sensed::Sensed`] data, a
//! [`navdata::NavDb`] and [`command::Command`]s.
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod aircraft;
pub mod calendar;
pub mod command;
#[cfg(any(test, feature = "demo"))]
pub mod demo;
pub mod earth;
pub mod navdata;
pub mod refusal;
pub mod sensed;
pub mod suite;
pub mod sun;

pub use command::Command;
pub use refusal::Refusal;
pub use suite::Suite;
