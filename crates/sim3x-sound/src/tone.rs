//! The tones that are heard once.

use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::TAU;

use libm::{exp, round, sin};

/// Seconds a steady note takes to swell and to fade, short enough to be crisp and long
/// enough not to click.
const EDGE_S: f64 = 0.008;
/// The harmonics of a note, the first being the note itself.
const HARMONICS: [f64; 3] = [1.0, 0.22, 0.08];
/// The loudest sample of a tone.
const PEAK: f64 = 0.6;

/// How a note sounds.
#[derive(Debug, Clone, Copy)]
enum Touch {
    /// As loud from its beginning to its end.
    Held,
    /// Struck like a bell, dying away with this time constant, seconds.
    Struck(f64),
}

/// A note of a tone.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Note {
    at_s: f64,
    for_s: f64,
    hz: f64,
    touch: Touch,
}

const fn held(at_s: f64, for_s: f64, hz: f64) -> Note {
    Note {
        at_s,
        for_s,
        hz,
        touch: Touch::Held,
    }
}

const fn struck(at_s: f64, for_s: f64, hz: f64, dying_s: f64) -> Note {
    Note {
        at_s,
        for_s,
        hz,
        touch: Touch::Struck(dying_s),
    }
}

/// The altitude alerter: one long steady note.
pub(crate) const ALTITUDE: &[Note] = &[held(0.0, 0.9, 1_000.0)];
/// The autopilot let go by hand: high and low, twice.
pub(crate) const DISCONNECT: &[Note] = &[
    held(0.0, 0.18, 1_150.0),
    held(0.2, 0.22, 820.0),
    held(0.5, 0.18, 1_150.0),
    held(0.7, 0.26, 820.0),
];
/// The yaw damper let go: high and low once, below the autopilot's.
pub(crate) const YAW_DAMPER: &[Note] = &[held(0.0, 0.18, 780.0), held(0.2, 0.3, 560.0)];
/// A message: a small bell.
pub(crate) const CHIME: &[Note] = &[
    struck(0.0, 0.7, 1_320.0, 0.16),
    struck(0.0, 0.7, 1_980.0, 0.09),
];
/// A warning: three hard strokes.
pub(crate) const WARNING: &[Note] = &[
    struck(0.0, 0.22, 1_760.0, 0.12),
    struck(0.22, 0.22, 1_760.0, 0.12),
    struck(0.44, 0.6, 1_760.0, 0.18),
];

/// The samples of `notes` at `rate_hz`.
pub(crate) fn render(notes: &[Note], rate_hz: u32) -> Vec<f32> {
    let rate = f64::from(rate_hz);
    let end_s = notes
        .iter()
        .fold(0.0, |end: f64, note| end.max(note.at_s + note.for_s));
    let mut sum = vec![0.0; round(end_s * rate) as usize];
    for note in notes {
        let from = round(note.at_s * rate) as usize;
        for (index, sample) in sum.iter_mut().skip(from).enumerate() {
            let at_s = index as f64 / rate;
            if at_s >= note.for_s {
                break;
            }
            *sample += note.sample(at_s, rate);
        }
    }
    let loudest = sum.iter().fold(1.0e-9, |most: f64, v| most.max(v.abs()));
    sum.iter()
        .map(|sample| (sample / loudest * PEAK) as f32)
        .collect()
}

impl Note {
    fn sample(&self, at_s: f64, rate: f64) -> f64 {
        let swell = (at_s / EDGE_S).min(1.0) * ((self.for_s - at_s) / EDGE_S).clamp(0.0, 1.0);
        let loud = match self.touch {
            Touch::Held => swell,
            Touch::Struck(dying_s) => swell * exp(-at_s / dying_s),
        };
        loud * timbre(at_s * self.hz, self.hz, rate)
    }
}

/// The wave of a note after so many `turns` of it, without the harmonics `rate` cannot carry.
pub(crate) fn timbre(turns: f64, hz: f64, rate: f64) -> f64 {
    let harmonics = HARMONICS.iter().zip([1.0, 2.0, 3.0]);
    harmonics
        .filter(|(_, order)| hz * order < 0.45 * rate)
        .map(|(loud, order)| loud * sin(TAU * turns * order))
        .sum()
}
