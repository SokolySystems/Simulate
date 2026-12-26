//! What a set of avionics asks of its aircraft by name.

use crate::{Signal, Untold, Wanted};

/// What a set of avionics asks of its aircraft, each thing found once among those the
/// aircraft takes.
///
/// A set builds one when it is switched on, from [`PowerOn::takes`](crate::PowerOn), sets
/// what it asks by number, and gives it with
/// [`InstalledAvionics::asks`](crate::InstalledAvionics::asks). What it asks stands until
/// it asks for something else: a test is asked for as long as it is to run, and a height
/// once set stands until another is. So nothing is lost between a step of the avionics and
/// one of the aircraft.
///
/// What the aircraft does not take as the set gives it, under that name, in that unit and
/// with those states, is never asked; [`untaken`](Self::untaken) names it and says why.
#[derive(Debug, Clone, PartialEq)]
pub struct Asks {
    wanted: Wanted,
    values: Vec<Option<f64>>,
}

impl Asks {
    /// Finds each of `wanted` among `takes`, what an aircraft takes. Nothing is asked yet.
    #[must_use]
    pub fn among(takes: &[Signal], wanted: Vec<Signal>) -> Self {
        Self {
            wanted: Wanted::among(takes, wanted),
            values: vec![None; takes.len()],
        }
    }

    /// Asks for `value` of what is number `nth` of those wanted, counted from zero, from
    /// now on; `None` asks for nothing. `false`, and nothing changed, for what the
    /// aircraft does not take as it is wanted and for a number past the last.
    pub fn set(&mut self, nth: usize, value: Option<f64>) -> bool {
        let place = self.wanted.place(nth);
        match place.and_then(|place| self.values.get_mut(place)) {
            Some(asked) => {
                *asked = value;
                true
            }
            None => false,
        }
    }

    /// What is asked now, in the order of [`PowerOn::takes`](crate::PowerOn::takes).
    #[must_use]
    pub fn values(&self) -> &[Option<f64>] {
        &self.values
    }

    /// What the set can ask for, in the order it is set by.
    #[must_use]
    pub fn signals(&self) -> &[Signal] {
        self.wanted.signals()
    }

    /// What the aircraft does not take as it is wanted, in the same order, each with what
    /// the aircraft takes under that name.
    #[must_use]
    pub fn untaken(&self) -> &[Untold] {
        self.wanted.untold()
    }
}

#[cfg(test)]
mod tests;
