//! The signals a set of avionics reads, found once among those its aircraft tells.

use crate::{Signal, Untold};

/// The signals a set of avionics wants of its aircraft, each found once among those the
/// aircraft tells.
///
/// A set builds one when it is switched on, from [`PowerOn::signals`](crate::PowerOn), and
/// reads by place at every step, so no name is compared in flight. A signal the aircraft
/// does not tell reads as nothing for ever, as a sensor without power does, and so does
/// one it tells in another way than the set wants it: in another unit, or with other
/// states, whose places in the list would stand for something else. So a set can never
/// take a wrong state for a right one. [`untold`](Self::untold) names those signals and
/// says why, so that a misspelt name does not hide: the set gives itself to be asked with
/// [`InstalledAvionics::wanted`](crate::InstalledAvionics::wanted).
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    signals: Vec<Signal>,
    /// Where each stands among the signals the aircraft tells, if it is told as wanted.
    places: Vec<Option<usize>>,
    untold: Vec<Untold>,
}

impl Wanted {
    /// Finds each of `wanted` among `told`, the signals an aircraft tells.
    #[must_use]
    pub fn among(told: &[Signal], wanted: Vec<Signal>) -> Self {
        let place = |want: &Signal| told.iter().position(|signal| signal == want);
        let places: Vec<Option<usize>> = wanted.iter().map(place).collect();
        let missed = wanted.iter().zip(&places);
        let untold = missed
            .filter(|(_, place)| place.is_none())
            .map(|(want, _)| Untold {
                wanted: want.clone(),
                told: told.iter().find(|signal| signal.name == want.name).cloned(),
            })
            .collect();
        Self {
            signals: wanted,
            places,
            untold,
        }
    }

    /// What the aircraft tells of the signal that is number `nth` of those wanted, counted
    /// from zero, in `values`: [`Readings::signals`](crate::Readings) of this step. `None`
    /// where there is nothing to tell, for a signal that is not told as it is wanted, and
    /// for a number past the last.
    #[must_use]
    pub fn read(&self, values: &[Option<f64>], nth: usize) -> Option<f64> {
        let place = self.place(nth)?;
        values.get(place).copied().flatten()
    }

    /// Where number `nth` of those wanted stands among the signals the aircraft tells, if
    /// it is told as wanted.
    pub(crate) fn place(&self, nth: usize) -> Option<usize> {
        self.places.get(nth).copied().flatten()
    }

    /// The signals wanted, in the order they are read by.
    #[must_use]
    pub fn signals(&self) -> &[Signal] {
        &self.signals
    }

    /// Those the aircraft does not tell as they are wanted, in the same order, each with
    /// what the aircraft tells under that name.
    #[must_use]
    pub fn untold(&self) -> &[Untold] {
        &self.untold
    }
}

#[cfg(test)]
mod tests;
