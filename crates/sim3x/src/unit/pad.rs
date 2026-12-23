//! Keypads: what has been typed, what it means, and how it looks.

mod draw;
mod meaning;
pub(crate) mod place;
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
use super::planning::Worked;

/// Draws the keypad of `pad` inside `window`.
pub(crate) fn show(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, window: Rect) {
    if radio::has_window(&pad.entry) {
        radio::draw(ui, view, pad, window);
    } else {
        draw::draw(ui, view, pad, window);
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
                | NumberFor::LoadedFuel
                | NumberFor::Station(_)
                | NumberFor::ProximityRadius(_)
                | NumberFor::TrackEvery
                | NumberFor::VectorLength
                | NumberFor::VnavBefore
                | NumberFor::ArrivalAlarm
                | NumberFor::WaypointDistance
                | NumberFor::TankFuel
                | NumberFor::TransitionDistance
                | NumberFor::PlanFuel,
            ) => Keys::Digits {
                point: true,
                sign: false,
            },
            Self::Number(NumberFor::FlowAdjustment) => Keys::Digits {
                point: true,
                sign: true,
            },
            Self::Altitude | Self::Minimums | Self::UserAltitude(_) => Keys::Digits {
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
            Self::Altitude | Self::Minimums | Self::Number(_) | Self::UserAltitude(_) => 5,
            Self::Frequency(_) | Self::OwnFrequency(..) => 6,
            Self::Text(TextFor::FlightId) => 8,
            Self::Text(TextFor::FrequencyName(_)) => USER_NAME,
            Self::Point(_) | Self::Text(TextFor::UserName(_)) => 10,
            Self::Text(_) => 16,
            Self::Place(_) => 17,
        }
    }
}

impl Pad {
    /// The keypad for `entry`, showing the present value.
    pub(crate) fn new(entry: Entry, suite: &Suite, worked: Worked) -> Self {
        let typed = prefill::present(&entry, suite, worked);
        // A place is changed figure by figure, not typed anew.
        let fresh = !matches!(entry, Entry::Place(_));
        Self {
            entry,
            cursor: if fresh { typed.chars().count() } else { 0 },
            typed,
            fresh,
            worked,
        }
    }

    /// Presses a key.
    pub(crate) fn press(&mut self, key: KeyCap) {
        if matches!(self.entry, Entry::Place(_)) {
            self.press_place(key);
            return;
        }
        match key {
            KeyCap::Type(letter) => {
                if self.fresh {
                    self.clear();
                }
                let second_point = letter == '.' && self.typed.contains('.');
                if !second_point && self.put(letter) {
                    self.cursor = self.cursor.wrapping_add(1);
                }
            }
            KeyCap::Backspace => {
                let before = self.cursor.checked_sub(1).filter(|at| *at >= self.first());
                if let Some(at) = before {
                    self.typed = without(&self.typed, at);
                    self.cursor = at;
                }
            }
            KeyCap::Sign => {
                if let Some(rest) = self.typed.strip_prefix('-') {
                    self.typed = rest.to_owned();
                    self.cursor = self.cursor.saturating_sub(1);
                } else {
                    self.typed.insert(0, '-');
                    self.cursor = self.cursor.wrapping_add(1);
                }
            }
            KeyCap::Enter
            | KeyCap::Transfer
            | KeyCap::EnterIdent
            | KeyCap::Cursor(_)
            | KeyCap::Spin(_) => return,
        }
        self.fresh = false;
    }

    /// Changes the character under the cursor with the knob's inner ring, which begins a
    /// new value when the present one has not been touched yet.
    pub(crate) fn turn(&mut self, detents: i32) {
        if matches!(self.entry, Entry::Place(_)) {
            self.press_place(KeyCap::Spin(detents));
            return;
        }
        if self.tune(true, detents) {
            return;
        }
        const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 ";
        const DIGITS: &str = "0123456789";
        const DECIMALS: &str = "0123456789.";
        let set = match self.entry.keys() {
            Keys::Letters => LETTERS,
            Keys::Digits { point: true, .. } => DECIMALS,
            Keys::Digits { .. } => DIGITS,
        };
        if self.fresh {
            self.clear();
            self.fresh = false;
        }
        let under = self.typed.chars().nth(self.cursor);
        let elsewhere = |letter: char| {
            let mut others = self.typed.chars().enumerate();
            letter == '.' && others.any(|(at, other)| other == '.' && at != self.cursor)
        };
        let last = set.chars().count() as i32;
        let mut at = under.and_then(|letter| set.find(letter)).map_or_else(
            || if detents < 0 { last - 1 } else { 0 },
            |now| (now as i32 + detents).rem_euclid(last),
        );
        let letter = |at: i32| set.chars().nth(at as usize);
        if letter(at).is_some_and(elsewhere) {
            at = (at + detents.signum()).rem_euclid(last);
        }
        if let Some(letter) = letter(at) {
            self.put(letter);
        }
    }

    /// Moves the cursor with the knob's outer ring, as far as the place after the last
    /// character.
    pub(crate) fn step(&mut self, detents: i32) {
        if matches!(self.entry, Entry::Place(_)) {
            self.press_place(KeyCap::Cursor(detents));
            return;
        }
        if self.tune(false, detents) {
            return;
        }
        let end = self.typed.chars().count().min(self.last());
        if self.fresh {
            self.fresh = false;
            self.cursor = if detents > 0 { self.first() } else { end };
            return;
        }
        let to = self.cursor as i32 + detents;
        self.cursor = usize::try_from(to).unwrap_or(0).clamp(self.first(), end);
    }

    fn clear(&mut self) {
        self.typed.clear();
        self.cursor = 0;
    }

    /// The first place the cursor can stand: after the sign.
    fn first(&self) -> usize {
        usize::from(self.typed.starts_with('-'))
    }

    /// The last place a character can stand.
    fn last(&self) -> usize {
        self.first() + self.entry.longest().saturating_sub(1)
    }

    /// Puts a character under the cursor. False when there is no room for it.
    fn put(&mut self, letter: char) -> bool {
        if self.cursor > self.last() {
            return false;
        }
        let before = self.typed.chars().take(self.cursor);
        let after = self.typed.chars().skip(self.cursor.wrapping_add(1));
        self.typed = before.chain([letter]).chain(after).collect();
        true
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

/// `text` without its character `at`.
fn without(text: &str, at: usize) -> String {
    let others = text.chars().enumerate().filter(|(index, _)| *index != at);
    others.map(|(_, letter)| letter).collect()
}
