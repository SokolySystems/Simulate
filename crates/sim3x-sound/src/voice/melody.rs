//! The melody of a phrase.

use alloc::vec::Vec;

use libm::exp2;

use super::speaker::Speaker;

/// How far the pitch sinks in a second of speech, semitones.
const SINKS: f64 = 1.2;

/// The pitch over a phrase.
pub(super) struct Melody {
    points: Vec<(f64, f64)>,
    speaker: Speaker,
}

impl Melody {
    /// Through `points`: times in milliseconds, and semitones above the voice's own pitch.
    pub(super) fn over(speaker: &Speaker, points: impl Iterator<Item = (f64, f64)>) -> Self {
        Self {
            points: points.collect(),
            speaker: *speaker,
        }
    }

    /// The pitch at `at_ms`.
    pub(super) fn hz(&self, at_ms: f64) -> f64 {
        let after = self.points.partition_point(|(at, _)| *at <= at_ms);
        let before = after
            .checked_sub(1)
            .and_then(|index| self.points.get(index));
        let semitones = match (before, self.points.get(after)) {
            (Some((from, a)), Some((to, b))) => {
                let part = (at_ms - from) / (to - from).max(1.0e-6);
                let part = part * part * (3.0 - 2.0 * part);
                a + (b - a) * part
            }
            (Some((_, only)), None) | (None, Some((_, only))) => *only,
            (None, None) => 0.0,
        };
        let semitones = self.speaker.lively * semitones - SINKS * at_ms / 1_000.0;
        self.speaker.pitch_hz * exp2(semitones / 12.0)
    }
}
