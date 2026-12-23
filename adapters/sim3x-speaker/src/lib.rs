//! Lets the voices and tones of the Sim3X flight display be heard.
//!
//! A [`Speaker`] is shown the avionics once for every frame and plays what they give to hear
//! on the system's own output device. It makes the sounds of `sim3x-sound` ready beside the
//! frames, and hands its orders to the device's callback through a ring that neither side
//! ever waits for. Where there is no device it says so once
//! and stays silent.
//!
//! On Linux the device needs the system's ALSA library to build, so it is there only with the
//! feature `linux-sound`; without it the speaker is one that has no device.

#[cfg(any(
    test,
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_arch = "wasm32",
    all(target_os = "linux", feature = "linux-sound")
))]
mod line;
#[cfg_attr(
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_arch = "wasm32",
        all(target_os = "linux", feature = "linux-sound")
    )),
    path = "silent.rs"
)]
mod speaker;

#[cfg(test)]
mod tests;

pub use speaker::Speaker;
