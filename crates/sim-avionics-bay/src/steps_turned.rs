//! A knob that turns without an end, as a set of avionics reads it.

/// How far a knob without ends is turned from one step of a set to the next.
///
/// The aircraft tells how many steps the knob was turned since the flight began, or since the
/// set was switched on for a knob of the set itself
/// ([`Signal::steps_turned`](crate::Signal::steps_turned)). That is a number that stands,
/// and no event, so no step is lost however seldom the set reads it, or read twice. A set
/// keeps one of these for each knob, and it goes with the set's copies.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StepsTurned {
    last: Option<f64>,
}

impl StepsTurned {
    /// The steps turned since the last call, clockwise for a positive number, when the
    /// aircraft tells `told` now.
    ///
    /// None on the first call: where the knob stands then is where it is read from. While
    /// nothing is told, as by a knob without power, no steps are counted, nor are those
    /// that were turned meanwhile once it is told again.
    pub fn since_last(&mut self, told: Option<f64>) -> i32 {
        match (std::mem::replace(&mut self.last, told), told) {
            (Some(before), Some(now)) => (now - before).round() as i32,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests;
