//! Sounds, and all of them made ready.

use alloc::vec::Vec;

use sim3x_avionics::suite::alerts::Sound;

use crate::{tone, voice};

/// Every sound there is.
pub(crate) const ALL: [Sound; 23] = [
    Sound::TerrainPullUp,
    Sound::TerrainTwicePullUp,
    Sound::ObstaclePullUp,
    Sound::ObstacleTwicePullUp,
    Sound::SinkRatePullUp,
    Sound::PullUp,
    Sound::CautionTerrain,
    Sound::CautionTerrainAhead,
    Sound::CautionObstacle,
    Sound::CautionObstacleAhead,
    Sound::CautionSinkRate,
    Sound::Airspeed,
    Sound::Traffic,
    Sound::TrafficLost,
    Sound::Minimums,
    Sound::FiveHundred,
    Sound::VerticalTrack,
    Sound::EngagingAutopilot,
    Sound::Disconnect,
    Sound::YawDamper,
    Sound::Altitude,
    Sound::Warning,
    Sound::Chime,
];

/// The samples of `sound` at `rate_hz`, between minus one and one. They are the same every
/// time.
#[must_use]
pub fn render(sound: Sound, rate_hz: u32) -> Vec<f32> {
    let notes = match sound {
        Sound::Altitude => tone::ALTITUDE,
        Sound::Disconnect => tone::DISCONNECT,
        Sound::YawDamper => tone::YAW_DAMPER,
        Sound::Chime => tone::CHIME,
        Sound::Warning => tone::WARNING,
        spoken => return voice::say(&voice::SPEAKER, voice::phrase(spoken), rate_hz),
    };
    tone::render(notes, rate_hz)
}

/// Sounds made ready at one rate, so that a device's callback only has to copy them.
#[derive(Debug, Clone)]
pub struct Bank {
    rate_hz: u32,
    sounds: Vec<(Sound, Vec<f32>)>,
}

impl Bank {
    /// A bank with nothing in it yet.
    #[must_use]
    pub const fn empty(rate_hz: u32) -> Self {
        Self {
            rate_hz,
            sounds: Vec::new(),
        }
    }

    /// Every sound at `rate_hz`.
    #[must_use]
    pub fn full(rate_hz: u32) -> Self {
        let mut bank = Self::empty(rate_hz);
        while bank.make_next() {}
        bank
    }

    /// Makes the next sound that is not in it, the most urgent first. False once all are.
    pub fn make_next(&mut self) -> bool {
        let Some(sound) = ALL.get(self.sounds.len()) else {
            return false;
        };
        self.sounds.push((*sound, render(*sound, self.rate_hz)));
        true
    }

    /// The samples a second it was made for.
    #[must_use]
    pub const fn rate_hz(&self) -> u32 {
        self.rate_hz
    }

    pub(crate) fn sample(&self, sound: Sound, at: usize) -> Option<f32> {
        let (_, samples) = self.sounds.iter().find(|(held, _)| *held == sound)?;
        samples.get(at).copied()
    }
}
