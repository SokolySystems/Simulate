//! Envelope protection: the servos push back when the pilot flies past its limits.

use alloc::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::laws::State;
use super::{Afcs, Lateral, Situation, Vertical};

/// Protection arms above this height over the ground, feet.
const ARM_ABOVE_FT: f64 = 500.0;
/// Protection disarms below this height, feet.
const DISARM_BELOW_FT: f64 = 200.0;
/// The autopilot may level the aircraft once it has been above this height, feet.
const LEVEL_ABOVE_FT: f64 = 2_000.0;
/// The autopilot no longer levels the aircraft below this height, feet.
const LEVEL_BELOW_FT: f64 = 1_500.0;
/// Seconds of pushing within the window that engage the autopilot.
const LEVEL_AFTER_S: f64 = 10.0;
/// The window, seconds.
const WINDOW_S: f64 = 20.0;
/// Holding the disconnect button this long in flight turns protection off, seconds.
const HOLD_TO_DISABLE_S: f64 = 5.0;

/// The force the servos apply against the pilot.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct EnvelopePush {
    /// Bank being pushed back to, degrees.
    pub roll_deg: Option<f64>,
    /// Pitch being pushed back to, degrees.
    pub pitch_deg: Option<f64>,
}

impl EnvelopePush {
    /// The servos are pushing.
    #[must_use]
    pub const fn active(&self) -> bool {
        self.roll_deg.is_some() || self.pitch_deg.is_some()
    }
}

/// The state of envelope protection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvelopeProtection {
    /// The pilot has left it on.
    pub enabled: bool,
    /// It watches the envelope.
    pub armed: bool,
    push: EnvelopePush,
    may_level: bool,
    held_s: f64,
    /// Lengths of the steps in the window and whether each was spent pushing.
    window: VecDeque<(f32, bool)>,
}

impl Default for EnvelopeProtection {
    fn default() -> Self {
        Self {
            enabled: true,
            armed: false,
            push: EnvelopePush::default(),
            may_level: false,
            held_s: 0.0,
            window: VecDeque::new(),
        }
    }
}

impl EnvelopeProtection {
    /// The force being applied.
    #[must_use]
    pub const fn push(&self) -> EnvelopePush {
        self.push
    }

    pub(super) fn release(&mut self) {
        self.push = EnvelopePush::default();
        self.armed = false;
        self.window.clear();
    }

    fn arm(&mut self, above_ground_ft: Option<f64>) {
        let Some(height) = above_ground_ft else {
            self.may_level = false;
            return;
        };
        if height > ARM_ABOVE_FT {
            self.armed = true;
        } else if height < DISARM_BELOW_FT {
            self.armed = false;
        }
        if height > LEVEL_ABOVE_FT {
            self.may_level = true;
        } else if height < LEVEL_BELOW_FT {
            self.may_level = false;
        }
    }

    /// Seconds of the last twenty spent pushing, after a step of `dt_s`.
    fn pushed_s(&mut self, dt_s: f64) -> f64 {
        self.window.push_back((dt_s as f32, self.push.active()));
        let mut total: f64 = self.window.iter().map(|(step, _)| f64::from(*step)).sum();
        while total > WINDOW_S {
            let Some((step, _)) = self.window.pop_front() else {
                break;
            };
            total -= f64::from(step);
        }
        let pushing = self.window.iter().filter(|(_, pushing)| *pushing);
        pushing.map(|(step, _)| f64::from(*step)).sum()
    }
}

/// The bound a value past its limit is pushed back to. Once pushing, it goes on until the
/// value is back at `release`.
fn past(value: f64, engage: f64, release: f64, pushing: bool) -> bool {
    value > if pushing { release } else { engage }
}

impl Afcs {
    /// Pushes back at the edge of the envelope, which only the attitude and the airspeed
    /// together show.
    pub(super) fn protect(&mut self, situation: &Situation<'_>, state: &State, dt_s: f64) {
        let Some(air) = &state.air else {
            self.protection.release();
            return;
        };
        let servos = situation.sensed.servos;
        let guard = &mut self.protection;
        guard.arm(situation.above_ground_ft);
        guard.held_s = if servos.disconnect_held && !situation.sensed.on_ground {
            guard.held_s + dt_s
        } else {
            0.0
        };
        if guard.held_s >= HOLD_TO_DISABLE_S {
            guard.enabled = false;
        }
        let watching = guard.enabled
            && guard.armed
            && servos.available
            && !servos.disconnect_held
            && !self.engaged;
        if !watching {
            guard.push = EnvelopePush::default();
            guard.window.clear();
            return;
        }
        let limits = situation.limits;
        let was = guard.push;
        let [bank_on, bank_off] = limits.protected_bank_deg;
        guard.push.roll_deg = past(
            state.roll_deg.abs(),
            bank_on,
            bank_off,
            was.roll_deg.is_some(),
        )
        .then_some(bank_off * state.roll_deg.signum());
        let [low, high] = limits.protected_pitch_deg;
        let pushing = was.pitch_deg.is_some();
        let [slowest, fastest] = limits.protected_speed_kt;
        let nose_high = past(state.pitch_deg, high, high - 2.0, pushing)
            || past(-air.ias_kt, -slowest, -slowest - 5.0, pushing);
        let nose_low = past(-state.pitch_deg, -low, -low - 2.0, pushing)
            || past(air.ias_kt, fastest, fastest - 5.0, pushing);
        guard.push.pitch_deg = match (nose_high, nose_low) {
            (true, false) => Some(state.pitch_deg.min(high) - 5.0),
            (false, true) => Some(state.pitch_deg.max(low) + 5.0),
            _ => None,
        };
        if guard.pushed_s(dt_s) >= LEVEL_AFTER_S && guard.may_level {
            guard.push = EnvelopePush::default();
            guard.window.clear();
            self.director = true;
            self.engaged = true;
            self.disconnect = None;
            self.lateral_armed = None;
            self.path_armed = None;
            self.select_lateral(Lateral::Level, state);
            self.select_vertical(Vertical::Level, state);
        }
    }
}
