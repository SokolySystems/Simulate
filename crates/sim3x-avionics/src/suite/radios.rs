//! The communication and navigation radios, the audio panel and the transponder.

mod command;
mod mix;
mod panel;
mod transponder;
mod tuner;

#[cfg(test)]
mod tests;

use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

pub use mix::{AudioMix, AudioSource, Headset, Heard, MutedBy, Seat};
pub use panel::{AudioPanel, Isolation};
pub use transponder::{Broadcast, Operation, Reply, Transponder, TransponderMode, VFR_CODE};
pub use tuner::{
    Band, Tuner, USER_FREQUENCIES, USER_NAME, UserFrequency, UserFrequencyCommand, written,
};

use crate::sensed::units::{ComFault, NavFault};
use crate::sensed::{NavGuidance, Sensed};

/// Emergency frequency, kilohertz.
pub const GUARD_KHZ: u32 = 121_500;

/// Every radio in the aircraft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Radios {
    /// The communication radios.
    pub com: [Tuner; 2],
    /// The navigation receivers.
    pub nav: [Tuner; 2],
    /// The audio panel.
    pub audio: AudioPanel,
    /// The transponder.
    pub transponder: Transponder,
    /// The crew's own frequencies.
    pub user: Vec<UserFrequency>,
}

impl Radios {
    /// The radios as they come up in the aircraft `registration`.
    #[must_use]
    pub fn new(registration: &str) -> Self {
        Self {
            com: [
                Tuner::new(Band::Com, 122_800, GUARD_KHZ),
                Tuner::new(Band::Com, GUARD_KHZ, 122_750),
            ],
            nav: [
                Tuner::new(Band::Nav, 110_300, 113_000),
                Tuner::new(Band::Nav, 113_000, 110_300),
            ],
            audio: AudioPanel::default(),
            transponder: Transponder::new(registration),
            user: Vec::new(),
        }
    }

    /// Follows the units, and takes away what one that has failed cannot give.
    pub(super) fn step(&mut self, sensed: &mut Sensed, dt_s: f64) {
        let units = sensed.units;
        for (sending, fault) in sensed.com_transmitting.iter_mut().zip(units.com) {
            *sending &= !fault.is_some_and(ComFault::silences);
        }
        for (signal, fault) in sensed.nav.iter_mut().zip(units.nav) {
            match fault {
                Some(NavFault::Failed) => *signal = None,
                Some(NavFault::GlideslopeFailed) => {
                    if let Some(NavGuidance::Localizer { up_deg, .. }) =
                        signal.as_mut().map(|signal| &mut signal.guidance)
                    {
                        *up_deg = None;
                    }
                }
                _ => {}
            }
        }
        let faint = units.faint_marker.filter(|_| self.audio.marker_high);
        sensed.marker = sensed.marker.or(faint);
        self.transponder.step(sensed, dt_s);
    }
}
