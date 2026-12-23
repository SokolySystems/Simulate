//! Lets the voices and tones of the Sim3X flight display be heard.
//!
//! A [`Speaker`] is shown the avionics once for every frame and plays what they give to hear
//! on the system's own output device. It makes the sounds of
//! [`sim3x_sound`] ready beside the frames, and hands its orders to the device's callback
//! through a ring that neither side ever waits for. Where there is no device it says so once
//! and stays silent.

mod device;
mod line;
mod making;
mod speaker;

#[cfg(test)]
mod tests;

pub use speaker::Speaker;
