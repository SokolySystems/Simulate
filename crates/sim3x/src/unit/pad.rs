//! Keypads: what has been typed, what it means, and how it looks.

mod draw;
mod meaning;
mod prefill;

pub(crate) use draw::{draw, size};
pub(crate) use meaning::matches;

use crate::Suite;
use crate::navdata::NavDb;

use super::act::{Act, Entry, KeyCap, NumberFor, Pad};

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
            Self::Number(number) => match number {
                NumberFor::FuelRemaining
                | NumberFor::FuelUsed
                | NumberFor::ActualFuel
                | NumberFor::Burn
                | NumberFor::VnavBefore
                | NumberFor::ArrivalAlarm
                | NumberFor::WaypointDistance
                | NumberFor::TransitionDistance => Keys::Digits {
                    point: true,
                    sign: false,
                },
                _ => Keys::Digits {
                    point: false,
                    sign: false,
                },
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
            Self::Heading | Self::Course => 3,
            Self::Baro | Self::Code => 4,
            Self::Altitude | Self::Minimums | Self::Number(_) => 5,
            Self::Frequency(_) => 6,
            Self::Point(_) => 6,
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
            KeyCap::Enter => return,
        }
        self.fresh = false;
    }

    /// Turns the last character with the knob's inner ring.
    pub(crate) fn turn(&mut self, detents: i32) {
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

    /// What entering it does, or why it cannot be entered.
    pub(crate) fn enter(&self, suite: &Suite, db: &dyn NavDb) -> Result<Act, &'static str> {
        meaning::of(self, suite, db)
    }
}
