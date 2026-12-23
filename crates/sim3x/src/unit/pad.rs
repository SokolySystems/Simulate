//! Keypads: what has been typed, what it means, and how it looks.

mod draw;
mod meaning;
mod prefill;
mod radio;

pub(crate) use draw::size;
pub(crate) use meaning::matches;
pub(crate) use radio::name as radio_name;

use sim_glass::{Rect, Ui};

use sim3x_avionics::Suite;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::suite::radios::USER_NAME;

use super::View;
use super::act::{Act, Entry, KeyCap, NumberFor, Pad, TextFor};

/// Draws the keypad of `pad` inside `window`.
pub(crate) fn show(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, window: Rect) {
    if radio::has_window(&pad.entry) {
        radio::draw(ui, view, pad, window);
    } else {
        draw::draw(ui, view.suite, pad, window, &view.cache.matches);
    }
}

/// What a keypad accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keys {
    /// Figures, with a decimal point when there is one.
    Digits { point: bool, sign: bool },
    /// Letters and figures.
    Letters,
}

impl Entry {
    /// What its keypad accepts.
    pub(crate) const fn keys(&self) -> Keys {
        match self {
            Self::Point(_) | Self::Text(_) => Keys::Letters,
            Self::Number(
                NumberFor::FuelRemaining
                | NumberFor::FuelUsed
                | NumberFor::ActualFuel
                | NumberFor::Burn
                | NumberFor::VnavBefore
                | NumberFor::ArrivalAlarm
                | NumberFor::WaypointDistance
                | NumberFor::TransitionDistance,
            ) => Keys::Digits {
                point: true,
                sign: false,
            },
            Self::Altitude | Self::Minimums => Keys::Digits {
                point: false,
                sign: true,
            },
            _ => Keys::Digits {
                point: false,
                sign: false,
            },
        }
    }

    /// Most characters it takes.
    const fn longest(&self) -> usize {
        match self {
            Self::Heading | Self::Course | Self::Obs => 3,
            Self::Baro | Self::Code => 4,
            Self::Altitude | Self::Minimums | Self::Number(_) => 5,
            Self::Frequency(_) | Self::OwnFrequency(..) => 6,
            Self::Point(_) => 6,
            Self::Text(TextFor::FlightId) => 8,
            Self::Text(TextFor::FrequencyName(_)) => USER_NAME,
            Self::Text(_) => 16,
        }
    }
}

impl Pad {
    /// The keypad for `entry`, showing the present value.
    pub(crate) fn new(entry: Entry, suite: &Suite) -> Self {
        let typed = prefill::present(&entry, suite);
        Self {
            entry,
            typed,
            fresh: true,
        }
    }

    /// Presses a key.
    pub(crate) fn press(&mut self, key: KeyCap) {
        match key {
            KeyCap::Type(letter) => {
                if self.fresh {
                    self.typed.clear();
                }
                let length = self.typed.trim_start_matches('-').len();
                let second_point = letter == '.' && self.typed.contains('.');
                if length < self.entry.longest() && !second_point {
                    self.typed.push(letter);
                }
            }
            KeyCap::Backspace => {
                self.typed.pop();
            }
            KeyCap::Sign => {
                if let Some(rest) = self.typed.strip_prefix('-') {
                    self.typed = rest.to_owned();
                } else {
                    self.typed.insert(0, '-');
                }
            }
            KeyCap::Enter | KeyCap::Transfer | KeyCap::EnterIdent => return,
        }
        self.fresh = false;
    }

    /// Turns the last character with the knob's inner ring.
    pub(crate) fn turn(&mut self, detents: i32) {
        if self.tune(true, detents) {
            return;
        }
        const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 ";
        const DIGITS: &str = "0123456789";
        let set = if self.entry.keys() == Keys::Letters {
            LETTERS
        } else {
            DIGITS
        };
        if self.fresh {
            self.typed.clear();
            self.fresh = false;
        }
        let last = self.typed.pop();
        let now = last.and_then(|letter| set.find(letter));
        let step = match now {
            Some(at) => at as i32 + detents,
            None => 0,
        };
        let at = step.rem_euclid(set.len() as i32) as usize;
        if let Some(letter) = set.chars().nth(at) {
            self.typed.push(letter);
        }
    }

    /// Moves the cursor with the knob's outer ring: on to a new character, or back.
    pub(crate) fn step(&mut self, detents: i32) {
        if self.tune(false, detents) {
            return;
        }
        if detents > 0 {
            if self.typed.len() < self.entry.longest() {
                let same = self.typed.chars().last().unwrap_or('0');
                let next = if same.is_ascii_digit() { '0' } else { 'A' };
                self.typed.push(next);
            }
        } else {
            self.typed.pop();
        }
        self.fresh = false;
    }

    /// What entering it with `key` does, or why it cannot be entered.
    pub(crate) fn enter(
        &self,
        key: KeyCap,
        suite: &Suite,
        db: &dyn NavDb,
    ) -> Result<Act, &'static str> {
        let act = meaning::of(self, suite, db)?;
        Ok(match key {
            KeyCap::Transfer => radio::transfer(act),
            KeyCap::EnterIdent => radio::with_ident(act),
            _ => act,
        })
    }
}
