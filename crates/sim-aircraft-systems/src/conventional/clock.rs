//! Supplement 9 pp 4–6. Time of day is always derived from the flight epoch.
//! The fused keep-alive retains the local correction. Assume the switched
//! clock feed runs the flight timer. No airborne switch is identified.

use sim_core::TICKS_PER_SECOND as SECOND;
use sim_core::analog::auxiliary::{Buttons, Environment, TimeField, Timing};

const HOLD: u64 = 3 * SECOND;
const LIMIT: u64 = 100 * 3600 * SECOND - 1;

/// Entire button and timer state retained by a checkpoint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Clock {
    upper: u8,
    mode: Timing,
    local_offset: u32,
    flight: u64,
    elapsed: u64,
    counting: bool,
    previous: Buttons,
    select_ticks: u64,
    control_ticks: u64,
    chord: bool,
    edit: Option<u8>,
    blink_ticks: u64,
}

impl Clock {
    /// Advance powered counters and sample momentary buttons.
    pub(super) fn step(&mut self, dt: u64, buttons: Buttons, powered: bool, utc_s: Option<f64>) {
        if !powered {
            self.upper = 0;
            self.mode = Timing::Universal;
            self.previous = buttons;
            self.edit = None;
            self.chord = buttons.select || buttons.control;
            self.select_ticks = 0;
            self.control_ticks = 0;
            self.counting = false;
            self.elapsed = 0;
            return;
        }
        self.flight = self.flight.saturating_add(dt).min(LIMIT);
        if self.counting {
            self.elapsed = self.elapsed.saturating_add(dt).min(LIMIT);
        }
        if buttons.environment && !self.previous.environment {
            self.upper = self.upper.wrapping_add(1) % 3;
        }
        self.blink_ticks = self.blink_ticks.wrapping_add(dt) % SECOND;
        if buttons.select && buttons.control && !self.chord && self.mode == Timing::Local {
            self.select_ticks = 0;
            self.control_ticks = 0;
            self.edit = Some(0);
            self.chord = true;
            self.blink_ticks = 0;
        }
        if self.chord {
            self.chord = buttons.select || buttons.control;
        } else {
            self.keys(dt, buttons, utc_s);
        }
        self.previous = buttons;
    }

    fn keys(&mut self, dt: u64, keys: Buttons, utc_s: Option<f64>) {
        if keys.select {
            self.select_ticks = self.select_ticks.saturating_add(dt);
        } else if self.previous.select {
            if self.select_ticks < HOLD {
                self.select();
            }
            self.select_ticks = 0;
        }
        if keys.control {
            self.control_ticks = self.control_ticks.saturating_add(dt);
            if !self.previous.control {
                self.control(utc_s);
            }
        } else if self.previous.control {
            if self.mode == Timing::Flight && self.control_ticks >= HOLD {
                self.flight = 0;
            }
            self.control_ticks = 0;
        }
    }

    fn select(&mut self) {
        if let Some(digit) = self.edit {
            self.edit = (digit == 0).then_some(1);
            return;
        }
        self.mode = match self.mode {
            Timing::Universal => Timing::Local,
            Timing::Local => Timing::Flight,
            Timing::Flight => Timing::Elapsed,
            Timing::Elapsed | Timing::Test => Timing::Universal,
        };
    }

    fn control(&mut self, utc_s: Option<f64>) {
        if let Some(digit) = self.edit {
            // Only whole hours are adjustable. Minutes follow UT even at rollover.
            let Some(utc) = time_of_day(utc_s) else {
                return;
            };
            let hour = utc / 3600;
            let local = (hour + self.local_offset) % 24;
            let tens = local / 10;
            let units = local % 10;
            let next = if digit == 0 {
                // When selecting 2, discard a ones digit that would make 24–29.
                let base = (tens + 1) % 3 * 10;
                base + if base + units < 24 { units } else { 0 }
            } else {
                tens * 10 + (units + 1) % if tens == 2 { 4 } else { 10 }
            };
            self.local_offset = (next + 24 - hour) % 24;
        } else if self.mode == Timing::Elapsed {
            self.counting = !self.counting;
            self.elapsed = 0;
        }
    }

    /// Selected electrical or temperature field.
    pub(super) fn upper(&self, volts: f64, oat: Option<f32>) -> Option<Environment> {
        let c = oat.filter(|v| v.is_finite());
        match self.upper {
            1 => c.map(|v| Environment::Fahrenheit(v * 1.8 + 32.)),
            2 => c.map(Environment::Celsius),
            _ => Some(Environment::Volts(volts as f32)),
        }
    }

    /// Selected time field and flashing setting digit.
    pub(super) fn lower(&self, utc_s: Option<f64>) -> Option<TimeField> {
        let mode = if self.select_ticks >= HOLD {
            Timing::Test
        } else {
            self.mode
        };
        let seconds = match mode {
            Timing::Universal | Timing::Local => {
                let utc = time_of_day(utc_s)?;
                let hours = if mode == Timing::Local {
                    self.local_offset
                } else {
                    0
                };
                (utc + hours * 3600) % 86_400
            }
            Timing::Flight if self.control_ticks >= HOLD => 99 * 3600 + 59 * 60,
            Timing::Flight => (self.flight / SECOND) as u32,
            Timing::Elapsed => (self.elapsed / SECOND) as u32,
            Timing::Test => 0,
        };
        let hide_digit = self
            .edit
            .filter(|_| mode == Timing::Local && self.blink_ticks >= SECOND / 2);
        Some(TimeField {
            mode,
            seconds,
            hide_digit,
        })
    }
}

fn time_of_day(utc_s: Option<f64>) -> Option<u32> {
    Some(utc_s.filter(|s| s.is_finite())?.rem_euclid(86_400.) as u32)
}
