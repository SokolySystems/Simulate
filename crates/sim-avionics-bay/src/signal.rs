//! What an aircraft tells by names of its own.

/// One thing an aircraft tells by a name of its own: a voltage, where a valve stands,
/// whether a pump runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Signal {
    /// Its stable name, lower case with dots, such as `elec.bus.main.voltage`.
    pub name: String,
    /// How its value is read.
    pub kind: SignalKind,
}

/// How the value of a signal is read.
#[derive(Debug, Clone, PartialEq)]
pub enum SignalKind {
    /// A quantity in the unit named, SI throughout; percent for the speed of a spool.
    Quantity {
        /// The unit, such as `V`, `Pa` or `%`.
        unit: String,
    },
    /// One of the states named; the value is the place in the list, counted from zero.
    State {
        /// The states, in the order of their values.
        names: Vec<String>,
    },
}

impl Signal {
    /// A quantity called `name` in `unit`.
    #[must_use]
    pub fn quantity(name: &str, unit: &str) -> Self {
        Self {
            name: name.to_owned(),
            kind: SignalKind::Quantity {
                unit: unit.to_owned(),
            },
        }
    }

    /// How many steps a knob without ends was turned since the flight began, or since the
    /// set was switched on for a knob of its own, clockwise for a positive number, called `name`. [`StepsTurned`](crate::StepsTurned) reads it.
    #[must_use]
    pub fn steps_turned(name: &str) -> Self {
        Self::quantity(name, "steps")
    }

    /// A state called `name` that is one of `names`.
    #[must_use]
    pub fn state(name: &str, names: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            kind: SignalKind::State {
                names: names.iter().map(|&state| state.to_owned()).collect(),
            },
        }
    }
}

impl SignalKind {
    /// Whether the signal can have `value`: a finite one for a quantity, a place in the
    /// list for a state.
    #[must_use]
    pub fn can_be(&self, value: f64) -> bool {
        match self {
            Self::Quantity { .. } => value.is_finite(),
            Self::State { .. } => self.state_of(value).is_some(),
        }
    }

    /// The value that stands for the state called `state`; `None` for a quantity and for
    /// a state the signal does not have.
    #[must_use]
    pub fn value_of(&self, state: &str) -> Option<f64> {
        match self {
            Self::Quantity { .. } => None,
            Self::State { names } => names
                .iter()
                .zip(0_u32..=u32::MAX)
                .find(|(name, _)| name.as_str() == state)
                .map(|(_, place)| f64::from(place)),
        }
    }

    /// The name of the state that `value` stands for; `None` for a quantity and for a
    /// value that is no place in the list.
    #[must_use]
    pub fn state_of(&self, value: f64) -> Option<&str> {
        match self {
            Self::Quantity { .. } => None,
            Self::State { names } => names
                .iter()
                .zip(0_u32..=u32::MAX)
                .find(|(_, place)| f64::from(*place) == value)
                .map(|(name, _)| name.as_str()),
        }
    }
}

#[cfg(test)]
mod tests;
