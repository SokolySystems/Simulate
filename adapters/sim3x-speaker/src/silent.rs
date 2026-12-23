//! The speaker of a build that has no way to a sound device.

use sim3x_avionics::Suite;
use tracing::warn;

/// Says once that the avionics are not heard, and is silent.
#[derive(Debug, Default)]
pub struct Speaker {
    warned: bool,
}

impl Speaker {
    /// A speaker without a device.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Plays nothing of what the avionics give to hear.
    pub fn hear(&mut self, _source: u32, _suite: &Suite, _volume: f32) {
        if !self.warned {
            warn!("the voices and tones of the panel are not heard: built without a sound device");
            self.warned = true;
        }
    }

    /// Stays silent.
    pub const fn rest(&mut self) {}
}
