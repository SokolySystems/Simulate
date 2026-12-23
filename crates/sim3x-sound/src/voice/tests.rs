//! What the voice is measured to do. Whether it is understood is for a listener to say:
//! `write_sounds` in the tests of this crate writes every phrase to a file.

use std::vec::Vec;

use sim3x_avionics::suite::alerts::Sound;

use super::phone::{Phone, say as hold};
use super::vowels::{AA, IY, UH};
use super::{Phrase, SPEAKER, Speaker, phrase, say};
use crate::bank::ALL;
use crate::tests::{amount, loudness};

const RATE_HZ: u32 = 16_000;

fn phrases() -> impl Iterator<Item = (Sound, Phrase)> {
    let spoken = ALL.into_iter().map(|sound| (sound, phrase(sound)));
    spoken.filter(|(_, words)| !words.is_empty())
}

/// The strongest pitch from `from` to `to` hertz, looked for in steps of `step`.
fn strongest(samples: &[f32], [from, to]: [u32; 2], step: usize) -> f64 {
    let pitches = (from..=to).step_by(step).map(f64::from);
    let by_amount =
        |a: &f64, b: &f64| amount(samples, *a, RATE_HZ).total_cmp(&amount(samples, *b, RATE_HZ));
    pitches.max_by(by_amount).unwrap()
}

/// A vowel held at a low pitch, so that its overtones show its resonances closely.
fn held(vowel: Phone) -> Vec<f32> {
    let speaker = Speaker {
        pitch_hz: 60.0,
        lively: 0.0,
        ..SPEAKER
    };
    let samples = say(&speaker, &[&[hold(vowel, 900.0)]], RATE_HZ);
    let third = samples.len() / 3;
    samples[third..2 * third].to_vec()
}

#[test]
fn every_phrase_is_said_in_a_few_seconds_and_as_loud_as_the_others() {
    assert_eq!(phrases().count(), 18);
    for (sound, words) in phrases() {
        let samples = say(&SPEAKER, words, RATE_HZ);
        let seconds = samples.len() as f64 / f64::from(RATE_HZ);
        assert!((0.3..3.5).contains(&seconds), "{sound:?}: {seconds} s");
        assert!(samples.iter().all(|sample| sample.abs() < 1.0), "{sound:?}");
        let loud = loudness(&samples, RATE_HZ, 50);
        let most = loud.iter().copied().fold(0.0, f64::max);
        assert!((0.15..0.5).contains(&most), "{sound:?}: {most}");
        let ends = [loud[0], loud[loud.len() - 1]];
        assert!(ends.iter().all(|end| *end < most), "{sound:?} is cut off");
        let middle: f64 = samples.iter().copied().map(f64::from).sum();
        assert!((middle / samples.len() as f64).abs() < 0.01, "{sound:?}");
    }
}

#[test]
fn a_phrase_is_the_same_every_time_and_unlike_the_others() {
    let said: Vec<_> = phrases().map(|(_, p)| say(&SPEAKER, p, RATE_HZ)).collect();
    let again = phrases().map(|(_, p)| say(&SPEAKER, p, RATE_HZ));
    assert!(again.eq(said.iter().cloned()));
    for (index, phrase) in said.iter().enumerate() {
        assert!(!said[..index].contains(phrase));
    }
}

#[test]
fn it_sounds_the_same_at_the_rate_of_every_device() {
    let words = phrase(Sound::Minimums);
    let shape = |rate_hz| loudness(&say(&SPEAKER, words, rate_hz), rate_hz, 20);
    let low = shape(16_000);
    for rate_hz in [22_050, 44_100, 48_000, 96_000] {
        let other = shape(rate_hz);
        assert!(low.len().abs_diff(other.len()) <= 1, "{rate_hz}");
        for (a, b) in low.iter().zip(&other) {
            assert!((a - b).abs() < 0.04, "{rate_hz}: {a} and {b}");
        }
    }
}

/// The time after which `samples` are most like themselves again, as a pitch in hertz.
fn repeats_at(samples: &[f32]) -> f64 {
    let alike = |late: usize| {
        let pairs = samples.iter().zip(&samples[late..]);
        pairs.map(|(a, b)| f64::from(a * b)).sum::<f64>() / (samples.len() - late) as f64
    };
    // From 400 down to 60 hertz.
    let late = (RATE_HZ as usize / 400..RATE_HZ as usize / 60)
        .max_by(|a, b| alike(*a).total_cmp(&alike(*b)))
        .unwrap();
    f64::from(RATE_HZ) / late as f64
}

#[test]
fn it_speaks_at_the_pitch_of_its_speaker() {
    for pitch_hz in [SPEAKER.pitch_hz, 1.5 * SPEAKER.pitch_hz] {
        let speaker = Speaker {
            pitch_hz,
            lively: 0.0,
            ..SPEAKER
        };
        let samples = say(&speaker, &[&[hold(IY, 600.0)]], RATE_HZ);
        let third = samples.len() / 3;
        let pitch = repeats_at(&samples[third..2 * third]);
        assert!((pitch / pitch_hz - 1.0).abs() < 0.03, "{pitch}");
    }
}

#[test]
fn a_vowel_has_the_resonances_of_its_table() {
    for vowel in [IY, AA, UH] {
        let samples = held(vowel);
        // The middle of a gliding vowel lies between its two ends.
        let ends = [vowel.formants[0], vowel.towards[0]].map(|hz| hz * SPEAKER.tract[0]);
        let first = strongest(&samples, [200, 1_000], 5);
        let near = (ends[0].min(ends[1]) - 70.0)..(ends[0].max(ends[1]) + 70.0);
        assert!(near.contains(&first), "{first} is not in {near:?}");
    }
}
