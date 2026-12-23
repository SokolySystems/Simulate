//! What sets the air in motion: the vocal folds, and air through a narrow place.

use core::f64::consts::TAU;

use libm::{floor, sin};

use super::RATE_HZ;
use super::speaker::Speaker;

/// How far the pitch wavers, a part of itself. Without it a voice is a buzzer.
const WAVERS: f64 = 0.006;

/// The vocal folds: the change of the air that flows between them, which is what the ear
/// hears of it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Folds {
    /// The part of each period they are apart.
    apart: f64,
    /// Turns of the present period.
    turn: f64,
    /// Seconds since the voice began.
    at_s: f64,
}

impl Folds {
    pub(super) const fn of(speaker: &Speaker) -> Self {
        Self {
            apart: speaker.apart,
            turn: 0.0,
            at_s: 0.0,
        }
    }

    /// The next sample at `pitch_hz`, and how far the folds are apart, from zero to one.
    ///
    /// The flow swells as `2x - 3x²` and stops at once. The stop is rounded over the two
    /// samples around it, or its overtones above the rate would come back as false notes.
    pub(super) fn next(&mut self, pitch_hz: f64) -> (f64, f64) {
        let rate = f64::from(RATE_HZ);
        self.at_s += 1.0 / rate;
        let waver =
            sin(TAU * 12.7 * self.at_s) + sin(TAU * 7.1 * self.at_s) + sin(TAU * 4.7 * self.at_s);
        let step = pitch_hz * (1.0 + WAVERS * waver / 3.0) / rate;
        self.turn += step;
        self.turn -= floor(self.turn);
        let x = self.turn / self.apart;
        let (flow, apart) = if x < 1.0 {
            (2.0 * x - 3.0 * x * x, 4.0 * x * x * (1.0 - x) * 1.6)
        } else {
            (0.0, 0.0)
        };
        let past = (self.turn - self.apart) / step;
        let rounded = if (-1.0..0.0).contains(&past) {
            0.5 * (past + 1.0) * (past + 1.0)
        } else if (0.0..1.0).contains(&past) {
            -0.5 * (1.0 - past) * (1.0 - past)
        } else {
            0.0
        };
        (flow + rounded, apart)
    }
}

/// Air through a narrow place: noise, the same every time.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hiss(u32);

impl Default for Hiss {
    fn default() -> Self {
        Self(0x9E37_79B9)
    }
}

impl Hiss {
    /// The next sample, as often above as below zero, with a mean square of one.
    pub(super) fn next(&mut self) -> f64 {
        // Marsaglia's three shifts, twice, for a noise that is nearly normal.
        let mut sum = 0.0;
        for _ in 0..2 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            sum += f64::from(self.0) / f64::from(u32::MAX) - 0.5;
        }
        sum * 2.449_489_742_783_178
    }
}
