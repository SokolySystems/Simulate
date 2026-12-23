//! The Sim3X flight deck in an aircraft that FlightGear flies.
//!
//! FlightGear sends its properties as one line of text a frame, which [`Record`] reads and
//! [`Sensing`] turns into what the avionics' own sensors would give. Back go the radios and
//! the altimeter setting ([`settings`]), and the positions of the controls while the
//! autopilot has them ([`Servos`]): FlightGear takes a control only from a line that is
//! sent, so the pilot has them the rest of the time.
//!
//! The folder `flightgear` of this crate tells FlightGear what the lines are made of. It is
//! named with `--data`, and nothing has to be copied into FlightGear.

mod error;
mod protocol;
mod sensing;
mod servos;
mod settings;
#[cfg(test)]
mod tests;

pub use error::ProtocolError;
pub use protocol::{Definition, Record, definitions};
pub use sensing::{Sensing, yoke};
pub use servos::{Controls, Servos};
pub use settings::settings;
