//! What the sounds are made of, and when they are heard.

mod files;
mod listener;
mod mixer;
mod tones;

use core::f64::consts::TAU;
use std::vec::Vec;

/// How much of `hz` is in `samples`, as the size of a sine wave of that pitch.
pub(crate) fn amount(samples: &[f32], hz: f64, rate_hz: u32) -> f64 {
    let turn = TAU * hz / f64::from(rate_hz);
    let (mut along, mut across) = (0.0, 0.0);
    for (index, sample) in samples.iter().enumerate() {
        let angle = turn * index as f64;
        along += f64::from(*sample) * libm::cos(angle);
        across += f64::from(*sample) * libm::sin(angle);
    }
    2.0 * libm::hypot(along, across) / samples.len().max(1) as f64
}

/// How loud each stretch of `ms` milliseconds is, as the root of its mean square.
pub(crate) fn loudness(samples: &[f32], rate_hz: u32, ms: u32) -> Vec<f64> {
    samples
        .chunks_exact((rate_hz * ms / 1_000) as usize)
        .map(|chunk| {
            let sum: f64 = chunk.iter().map(|s| f64::from(s * s)).sum();
            libm::sqrt(sum / chunk.len() as f64)
        })
        .collect()
}
