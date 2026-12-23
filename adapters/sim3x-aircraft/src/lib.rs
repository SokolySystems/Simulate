//! The Sim3X flight deck installed in a simulated aircraft.
//!
//! [`Installation`] is the avionics with the units they are wired to: the air data and
//! attitude computer, the engine monitor's probes, the radio receivers and the satellite
//! receiver. It reads what the aircraft's sensors give, never the simulation's truth but
//! where an antenna stands in it. [`AttitudeServos`] couples the autopilot to the
//! aircraft's flight controller, which flies the attitude the flight director asks for
//! while the pilot keeps the throttle and the rudder.

mod air_data;
mod engine;
mod installation;
mod radio;
mod satellites;
mod servos;
#[cfg(test)]
mod tests;

pub use installation::{Installation, Readings};
pub use servos::AttitudeServos;
