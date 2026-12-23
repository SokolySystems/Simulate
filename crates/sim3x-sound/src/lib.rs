//! The voices and tones of the Sim3X flight display.
//!
//! The avionics queue a [`Sound`](sim3x_avionics::suite::alerts::Sound) whenever the crew is
//! to hear something, and hold some states that have a tone of their own. This crate makes
//! all of them audible without a recording: [`render`] works out the samples of a sound,
//! the words with a formant speech synthesizer. A [`Listener`] follows the avionics and
//! gives [`Order`]s to a [`Mixer`], which makes the samples that a loudspeaker needs next
//! and decides what is heard first.
//!
//! The listener belongs beside the avionics and the mixer in the audio device's callback:
//! the orders between them are small values, and a mixer allocates nothing once it is made.
//! It is all a function of what it is given: it opens no device and reads no clock.
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod bank;
mod held;
mod listener;
mod mixer;
mod tone;
mod urgency;
mod voice;

#[cfg(test)]
mod tests;

pub use bank::{Bank, render};
pub use held::{Held, Marker, Stalling};
pub use listener::Listener;
pub use mixer::{Levels, Mixer, Order};
pub use urgency::Urgency;
