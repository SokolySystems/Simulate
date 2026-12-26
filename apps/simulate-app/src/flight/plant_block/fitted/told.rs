//! What the systems of the aircraft flown tell by names of their own.

use std::sync::Arc;

use sim_avionics_bay::Signal;
use sim_core::SimInstant;

use super::{Fitted, SystemsError};

impl Fitted {
    /// Every signal the systems tell, in the order of [`told`](Self::told). It is the same
    /// for the whole flight.
    #[must_use]
    pub fn told_names(&self) -> &Arc<[Signal]> {
        &self.signals
    }

    /// What the systems tell, as their last step left it: one value for each of
    /// [`told_names`](Self::told_names), `None` where there is nothing to tell.
    #[must_use]
    pub fn told(&self) -> &[Option<f64>] {
        self.live.systems.signals()
    }

    /// The instant [`told`](Self::told) is of: that of the systems' last step, or of the
    /// flight's beginning before they made one.
    #[must_use]
    pub const fn told_at(&self) -> SimInstant {
        self.live.stepped_at
    }

    /// What the systems tell under `name`, as their last step left it. `None` for a name
    /// they do not tell, and where there is nothing to tell.
    #[must_use]
    pub fn signal(&self, name: &str) -> Option<f64> {
        let place = self.signals.iter().position(|signal| signal.name == name)?;
        self.told().get(place).copied().flatten()
    }

    /// The refusal of systems that tell a signal as a value that is not finite.
    pub(super) fn told_wrong(&self) -> Option<SystemsError> {
        let place = sim_aircraft_systems::not_finite(self.told())?;
        let name = self.signals.get(place).map(|signal| signal.name.clone());
        Some(SystemsError::Signal {
            name: name.unwrap_or_default(),
        })
    }
}
