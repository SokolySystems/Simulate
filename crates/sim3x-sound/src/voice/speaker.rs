//! Who speaks.

use super::phone::Formants;

/// What makes one voice another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Speaker {
    /// The pitch the melody moves about, hertz.
    pub(crate) pitch_hz: f64,
    /// How lively the melody is: a part of what the phrases ask for.
    pub(crate) lively: f64,
    /// The size of the mouth: what each resonance of the tables is raised by.
    pub(crate) tract: Formants,
    /// The part of each period in which the vocal folds are apart; the less, the more
    /// pressed and the clearer the voice.
    pub(crate) apart: f64,
    /// How much the voice carries: what is added to its overtones, as a part of them.
    pub(crate) bright: f64,
    /// How long the sounds last, beside the tables.
    pub(crate) slow: f64,
}

/// The voice of the display.
pub(crate) const SPEAKER: Speaker = Speaker {
    pitch_hz: 185.0,
    lively: 0.6,
    tract: [1.12, 1.16, 1.15, 1.14],
    apart: 0.55,
    bright: 1.0,
    slow: 1.0,
};
