//! When the panel is heard.
//!
//! The simulator speaks for the panel it shows, and a tablet stands beside it: were both
//! heard, every alert would come twice. So the display is heard only while it flies its own
//! demonstration, unless [`SOUND_ENV`] says otherwise.

#[cfg(test)]
mod tests;

use sim3x_speaker::Speaker;
use tracing::warn;

use crate::session::{Session, Whose};

/// Environment variable that says when the display is heard, and how loud: `off` for never,
/// `on` or a percentage for a simulator's panel too.
const SOUND_ENV: &str = "SIM3X_DISPLAY_SOUND";

/// How loud the panel is, from zero to one, by whose it is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Loudness {
    demonstration: f32,
    simulator: f32,
}

impl Loudness {
    const OF_ITS_OWN: Self = Self {
        demonstration: 1.0,
        simulator: 0.0,
    };

    /// What a person `wrote`, if it means anything.
    fn written(wrote: &str) -> Option<Self> {
        let both = |loud| Self {
            demonstration: loud,
            simulator: loud,
        };
        match wrote.trim() {
            "" => Some(Self::OF_ITS_OWN),
            "off" => Some(both(0.0)),
            "on" => Some(both(1.0)),
            percent => {
                let percent: f32 = percent.trim_end_matches('%').parse().ok()?;
                (0.0..=100.0)
                    .contains(&percent)
                    .then(|| both(percent / 100.0))
            }
        }
    }

    const fn of(self, whose: Whose) -> f32 {
        match whose {
            Whose::Demonstration => self.demonstration,
            Whose::Simulator => self.simulator,
        }
    }
}

/// The voice of the panel.
pub(crate) struct Sound {
    speaker: Speaker,
    loudness: Loudness,
}

impl Sound {
    pub(crate) fn new() -> Self {
        let wrote = std::env::var(SOUND_ENV).unwrap_or_default();
        let loudness = Loudness::written(&wrote).unwrap_or_else(|| {
            warn!(wrote, "{SOUND_ENV} is neither off, on nor a percentage");
            Loudness::OF_ITS_OWN
        });
        Self {
            speaker: Speaker::new(),
            loudness,
        }
    }

    /// Plays what the avionics of `session` give to hear, once for every frame.
    pub(crate) fn follow(&mut self, session: &Session) {
        let heard = session.heard();
        let heard = heard.map(|heard| (self.loudness.of(heard.whose), heard));
        match heard.filter(|(loud, _)| *loud > 0.0) {
            Some((loud, heard)) => self.speaker.hear(heard.number, heard.suite, loud),
            None => self.speaker.rest(),
        }
    }

    /// Falls silent, as when the display is put away.
    pub(crate) fn rest(&mut self) {
        self.speaker.rest();
    }
}
