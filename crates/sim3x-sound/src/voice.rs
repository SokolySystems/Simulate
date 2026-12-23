//! The voice: a formant synthesizer of speech for the phrases an aircraft says.
//!
//! A phrase is a list of speech sounds with their lengths and the melody over them. From it
//! come the positions of the vocal tract's resonances from one millisecond to the next,
//! which pass through each other as the tongue would move them, and how loud the voice, the
//! breath and the hiss of a narrow place are. A pulse like that of the vocal folds then runs
//! through those resonances one after another, and noise through bands of its own beside
//! them: the arrangement D. H. Klatt described in "Software for a cascade/parallel formant
//! synthesizer" (J. Acoust. Soc. Am. 67, 1980).

mod consonants;
mod melody;
mod movement;
mod phone;
mod phrases;
mod resample;
mod source;
mod speaker;
#[cfg(test)]
mod tests;
mod tract;
mod vowels;

use alloc::vec::Vec;

use movement::Movement;
use phone::Say;
pub(crate) use phrases::phrase;
use source::{Folds, Hiss};
pub(crate) use speaker::{SPEAKER, Speaker};
use tract::Tract;

/// Samples a second the voice is made at, whatever rate it is asked for: the resonances
/// then sound the same everywhere.
const RATE_HZ: u32 = 24_000;
/// Samples between two positions of the tract.
const STEP: usize = 24;
/// How loud a phrase is on average, the middle of the root of its mean square.
const LOUD: f64 = 0.16;

/// The words of a phrase.
pub(crate) type Phrase = &'static [&'static [Say]];

/// The samples of `phrase` at `rate_hz`, as `speaker` says it.
pub(crate) fn say(speaker: &Speaker, phrase: &[&[Say]], rate_hz: u32) -> Vec<f32> {
    let said: Vec<Say> = phrase.iter().copied().flatten().copied().collect();
    let movement = Movement::of(&said, speaker);
    let mut tract = Tract::of(speaker);
    let mut folds = Folds::of(speaker);
    let mut hiss = Hiss::default();
    let mut samples = Vec::new();
    for position in movement.positions() {
        tract.take(&position);
        for _ in 0..STEP {
            let (pulse, open) = folds.next(position.pitch_hz);
            samples.push(tract.next(pulse, open, &mut hiss));
        }
    }
    even_out(&mut samples);
    resample::to_rate(&samples, RATE_HZ, rate_hz)
}

/// Makes the phrase as loud as the others, and rounds off its highest peaks: a voice that
/// is to be understood over an engine has few of them.
fn even_out(samples: &mut [f64]) {
    let sum: f64 = samples.iter().map(|s| s * s).sum();
    let spoken = samples.iter().filter(|s| s.abs() > 1.0e-4).count().max(1);
    let gain = LOUD / libm::sqrt(sum / spoken as f64).max(1.0e-9);
    for sample in samples {
        *sample = libm::tanh(*sample * gain * 1.2) / 1.2;
    }
}
