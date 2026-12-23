//! What is worked at the radios.

use sim3x_avionics::command::TunerId;

use super::super::level::Level;

/// A frequency and whose it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Channel {
    pub(crate) name: String,
    pub(crate) khz: u32,
}

/// A window of the radios and the audio panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RadioWindow {
    /// What else the audio panel does with the radios.
    MoreRadios,
    /// What else it does with the intercom.
    MoreIntercom,
    /// The slider of a volume.
    Volume(Level),
    /// Finds a frequency for a radio.
    Find(TunerId),
    /// Asks which radio gets a frequency.
    Choose(Channel),
    /// The frequencies of an airport, for a radio.
    Airport(TunerId, String),
    /// The crew's own frequencies, to be changed, for the band of a radio.
    Own(TunerId),
}
