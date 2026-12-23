//! What is to be heard first.

use sim3x_avionics::suite::alerts::Sound;

/// How urgent a sound is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    /// It can wait for everything else.
    Message,
    /// The crew expects it, or can wait a moment for it.
    Advisory,
    /// The crew must know of it.
    Caution,
    /// The crew must act now; it cuts short what is less urgent.
    Warning,
}

impl Urgency {
    /// The urgency of `sound`.
    #[must_use]
    pub const fn of(sound: Sound) -> Self {
        match sound {
            Sound::TerrainPullUp
            | Sound::TerrainTwicePullUp
            | Sound::ObstaclePullUp
            | Sound::ObstacleTwicePullUp
            | Sound::SinkRatePullUp
            | Sound::PullUp => Self::Warning,
            Sound::CautionTerrain
            | Sound::CautionTerrainAhead
            | Sound::CautionObstacle
            | Sound::CautionObstacleAhead
            | Sound::CautionSinkRate
            | Sound::Airspeed
            | Sound::Traffic
            | Sound::Warning
            | Sound::Disconnect
            | Sound::EngagingAutopilot => Self::Caution,
            Sound::Minimums
            | Sound::FiveHundred
            | Sound::VerticalTrack
            | Sound::Altitude
            | Sound::YawDamper
            | Sound::TrafficLost => Self::Advisory,
            Sound::Chime => Self::Message,
        }
    }
}
