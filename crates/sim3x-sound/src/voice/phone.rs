//! The speech sounds, and how each is made.

/// Resonances that move: the first four.
pub(crate) type Formants = [f64; 4];

/// Decibels at which nothing is heard.
pub(crate) const NONE: f64 = -90.0;

/// How a speech sound is made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Manner {
    /// The mouth is open, or nearly: vowels, and what is sung like them.
    Open,
    /// The mouth is nearly closed, and the voice rings through it: L and R.
    Ringing,
    /// The mouth is closed or nearly, for the whole of the sound.
    Narrow,
    /// The mouth is closed and then lets go: a burst, and then breath for so many
    /// milliseconds before the voice is back.
    Released { breath_ms: f64 },
    /// Nothing.
    Silent,
}

/// A band of the hiss of a narrow place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Band {
    pub(crate) hz: f64,
    pub(crate) wide_hz: f64,
    pub(crate) db: f64,
    /// How far the band goes with the second resonance, from zero to one, as at the back of
    /// the tongue.
    pub(crate) follows: f64,
}

/// A speech sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Phone {
    pub(crate) manner: Manner,
    /// The resonances it begins with, or those a consonant pulls its neighbours to.
    pub(crate) formants: Formants,
    /// Those it ends with.
    pub(crate) towards: Formants,
    /// How far each resonance of a consonant gives way to the vowel beside it.
    pub(crate) yields: Formants,
    /// Milliseconds its neighbour takes to come from it or to go to it.
    pub(crate) reach_ms: f64,
    /// How loud the voice is, decibels beside a vowel.
    pub(crate) voice_db: f64,
    /// How loud the breath is.
    pub(crate) breath_db: f64,
    /// The hiss.
    pub(crate) bands: [Band; 2],
    /// What the nose takes out of the voice, hertz.
    pub(crate) nose_hz: Option<f64>,
}

const SILENT_BAND: Band = band(2_000.0, 1_000.0, NONE);

pub(crate) const fn band(hz: f64, wide_hz: f64, db: f64) -> Band {
    Band {
        hz,
        wide_hz,
        db,
        follows: 0.0,
    }
}

impl Band {
    pub(crate) const fn following(self, follows: f64) -> Self {
        Self { follows, ..self }
    }
}

impl Phone {
    /// A vowel that stays where it is.
    pub(crate) const fn vowel(formants: Formants) -> Self {
        Self::gliding(formants, formants)
    }

    /// A vowel that goes from one place to another.
    pub(crate) const fn gliding(formants: Formants, towards: Formants) -> Self {
        Self {
            manner: Manner::Open,
            formants,
            towards,
            yields: [0.0; 4],
            reach_ms: 40.0,
            voice_db: 0.0,
            breath_db: -30.0,
            bands: [SILENT_BAND; 2],
            nose_hz: None,
        }
    }

    /// A consonant at the place `formants`, which gives way by `yields` to its neighbours.
    pub(crate) const fn consonant(manner: Manner, formants: Formants, yields: Formants) -> Self {
        Self {
            manner,
            yields,
            voice_db: NONE,
            breath_db: NONE,
            ..Self::vowel(formants)
        }
    }

    pub(crate) const fn reaching(self, reach_ms: f64) -> Self {
        Self { reach_ms, ..self }
    }

    pub(crate) const fn voiced(self, voice_db: f64) -> Self {
        Self { voice_db, ..self }
    }

    pub(crate) const fn breathed(self, breath_db: f64) -> Self {
        Self { breath_db, ..self }
    }

    pub(crate) const fn hissed(self, bands: [Band; 2]) -> Self {
        Self { bands, ..self }
    }

    pub(crate) const fn through_nose(self, nose_hz: f64) -> Self {
        Self {
            nose_hz: Some(nose_hz),
            ..self
        }
    }
}

/// A speech sound in a phrase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Say {
    pub(crate) phone: Phone,
    /// How long it lasts; of a released sound, how long the mouth is closed.
    pub(crate) ms: f64,
    /// Where the melody is in its middle, semitones above the voice's own pitch.
    pub(crate) pitch: Option<f64>,
}

/// `phone` for `ms`.
pub(crate) const fn say(phone: Phone, ms: f64) -> Say {
    Say {
        phone,
        ms,
        pitch: None,
    }
}

/// `phone` for `ms`, with the melody at `pitch`.
pub(crate) const fn sing(phone: Phone, ms: f64, pitch: f64) -> Say {
    Say {
        phone,
        ms,
        pitch: Some(pitch),
    }
}

/// Nothing for `ms`.
pub(crate) const fn pause(ms: f64) -> Say {
    let nothing = Phone::consonant(Manner::Silent, [500.0, 1_500.0, 2_500.0, 3_500.0], [1.0; 4]);
    say(nothing.reaching(20.0), ms)
}
