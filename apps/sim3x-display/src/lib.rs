//! The Sim3X panel on a screen of its own: a tablet beside the simulator, or a second
//! monitor.
//!
//! It finds the simulator on the network, shows the avionics it sends with the same
//! [`Panel`](sim3x_panel::Panel) the simulator has, and sends back what is done on it. With
//! no simulator it flies a demonstration.

mod app;
mod error;
mod notice;
mod screenshot;
mod session;
mod sound;
mod stage;
#[cfg(test)]
mod tests;

pub use app::run;
pub use error::DisplayError;
