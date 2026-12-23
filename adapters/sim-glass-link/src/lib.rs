//! A glass panel on another device than the avionics it shows.
//!
//! The host, which steps the avionics, is a [`Host`]; the device beside it is a
//! [`Station`]. The host publishes the whole state of the avionics many times a second and
//! a station draws it with the same code as the host would, so that both always show the
//! same and nothing about a page crosses the network. A station that is slow gets the
//! newest state and never a queue of old ones. What its crew does comes back as actions,
//! and it can [fetch](Station::fetch) the files its pages look things up in.
//!
//! The state and the actions are any types [`serde`] can write. Which panel they are of,
//! and in what form, is the [`Protocol`] both ends must have in common. [`search`] finds
//! hosts of every panel and says which each has, so one device can show whichever runs.
//!
//! The link has no secrets and no encryption: it belongs on a network whose devices may all
//! see and work the simulated aircraft.

mod error;
mod files;
mod host;
mod protocol;
mod search;
mod station;
#[cfg(test)]
mod tests;
mod wire;

pub use error::LinkError;
pub use files::{Fetched, FileHead};
pub use host::{Heard, Host};
pub use protocol::Protocol;
pub use search::{Found, search};
pub use station::Station;

/// The port a host listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 46_420;
