//! The resonances between the vocal folds and the open air.

use core::f64::consts::{PI, TAU};

use libm::{cos, exp, sin, sqrt};

use super::RATE_HZ;
use super::movement::Position;
use super::source::Hiss;
use super::speaker::Speaker;

/// The resonances above those that move: hertz, and how wide.
const HIGH: [(f64, f64); 2] = [(4_500.0, 350.0), (5_500.0, 500.0)];
/// The nose's own resonance beside what it takes out: how far above that it is.
const NOSE_ABOVE: f64 = 1.35;
/// Above about two kilohertz the voice is lifted: a part of the way a sample goes.
const BRIGHT_ABOVE: f64 = 0.4;
/// Below this there is only a hum, hertz.
const LOWEST_HZ: f64 = 130.0;

/// Two samples of a filter's past.
#[derive(Debug, Clone, Copy, Default)]
struct Past(f64, f64);

/// A resonance: it lifts what is near its pitch, and leaves the lowest as it was.
#[derive(Debug, Clone, Copy, Default)]
struct Resonance {
    a: f64,
    b: f64,
    c: f64,
    past: Past,
}

impl Resonance {
    fn tune(&mut self, hz: f64, wide_hz: f64) {
        let rate = f64::from(RATE_HZ);
        self.c = -exp(-TAU * wide_hz / rate);
        self.b = 2.0 * exp(-PI * wide_hz / rate) * cos(TAU * hz.min(0.48 * rate) / rate);
        self.a = 1.0 - self.b - self.c;
    }

    fn lift(&mut self, x: f64) -> f64 {
        let y = self.a * x + self.b * self.past.0 + self.c * self.past.1;
        self.past = Past(y, self.past.0);
        y
    }

    /// The opposite: it takes out what is near its pitch.
    fn take_out(&mut self, x: f64) -> f64 {
        let y = (x - self.b * self.past.0 - self.c * self.past.1) / self.a;
        self.past = Past(x, self.past.0);
        y
    }
}

/// Lets a band of noise through, as loud as asked for whatever its width. The noise goes
/// through it twice, so that little is left beside the band.
#[derive(Debug, Clone, Copy, Default)]
struct Passage {
    b: f64,
    a1: f64,
    a2: f64,
    loud: f64,
    past: [(Past, Past); 2],
}

impl Passage {
    fn tune(&mut self, hz: f64, wide_hz: f64, loud: f64) {
        let rate = f64::from(RATE_HZ);
        let turn = TAU * hz.clamp(100.0, 0.45 * rate) / rate;
        let alpha = sin(turn) * wide_hz / (2.0 * hz.max(100.0));
        let whole = 1.0 + alpha;
        self.b = alpha / whole;
        self.a1 = -2.0 * cos(turn) / whole;
        self.a2 = (1.0 - alpha) / whole;
        // The part of an even noise that such a band lets through twice.
        let through = (0.5 * PI * wide_hz / rate).clamp(1.0e-3, 1.0);
        self.loud = loud / sqrt(through);
    }

    fn pass(&mut self, x: f64) -> f64 {
        let mut sound = x;
        for (before, after) in &mut self.past {
            let y = self.b * (sound - before.1) - self.a1 * after.0 - self.a2 * after.1;
            *before = Past(sound, before.0);
            *after = Past(y, after.0);
            sound = y;
        }
        sound * self.loud
    }
}

/// Everything the sound goes through.
#[derive(Debug, Clone, Default)]
pub(super) struct Tract {
    voice: f64,
    breath: f64,
    /// The levels as they are heard, which follow without a step.
    voice_now: f64,
    breath_now: f64,
    moving: [Resonance; 4],
    high: [Resonance; 2],
    nose_takes: Resonance,
    nose_lifts: Resonance,
    nose: f64,
    bands: [Passage; 2],
    hum: Past,
    /// What the overtones are lifted by, and the voice without them.
    bright: f64,
    dull: f64,
}

impl Tract {
    pub(super) fn of(speaker: &Speaker) -> Self {
        let mut tract = Self {
            bright: speaker.bright,
            ..Self::default()
        };
        let [.., size] = speaker.tract;
        for (resonance, (hz, wide_hz)) in tract.high.iter_mut().zip(HIGH) {
            resonance.tune(hz * size, wide_hz);
        }
        tract
    }

    /// Moves to `position`.
    pub(super) fn take(&mut self, position: &Position) {
        self.voice = position.voice;
        self.breath = position.breath;
        let places = position.formants.into_iter().zip(position.widths);
        for (resonance, (hz, wide_hz)) in self.moving.iter_mut().zip(places) {
            resonance.tune(hz, wide_hz);
        }
        self.nose_takes.tune(position.nose_hz, 250.0);
        self.nose_lifts.tune(position.nose_hz * NOSE_ABOVE, 350.0);
        self.nose = position.nose;
        for (passage, band) in self.bands.iter_mut().zip(position.bands) {
            passage.tune(band.hz, band.wide_hz, band.loud);
        }
    }

    /// The next sample, for a `pulse` of the vocal folds that are `open` so far.
    pub(super) fn next(&mut self, pulse: f64, open: f64, hiss: &mut Hiss) -> f64 {
        self.voice_now += (self.voice - self.voice_now) * 0.1;
        self.breath_now += (self.breath - self.breath_now) * 0.1;
        let noise = hiss.next();
        // Breath under the voice comes in puffs, as the folds part.
        let puff = 1.0 - self.voice_now.min(1.0) * (1.0 - open);
        self.dull += (pulse - self.dull) * BRIGHT_ABOVE;
        let pulse = pulse + self.bright * (pulse - self.dull);
        let mut sound = pulse * self.voice_now + 0.8 * noise * self.breath_now * puff;
        let taken = self.nose_takes.take_out(sound);
        let nasal = self.nose_lifts.lift(taken);
        sound += (nasal - sound) * self.nose;
        for resonance in self.moving.iter_mut().chain(&mut self.high) {
            sound = resonance.lift(sound);
        }
        let mut sum = sound;
        for passage in &mut self.bands {
            sum += passage.pass(noise);
        }
        let kept = exp(-TAU * LOWEST_HZ / f64::from(RATE_HZ));
        let out = kept * (self.hum.1 + sum - self.hum.0);
        self.hum = Past(sum, out);
        out
    }
}
