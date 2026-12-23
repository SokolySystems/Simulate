//! The display's own satellite receiver: how far its search has come.

use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::refusal::Refusal;
use crate::sensed::Sensed;

/// Satellites a position with a height is worked out from.
const FOR_HEIGHT: usize = 4;

/// Something the pilot tells the receiver about where the aircraft is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GpsCommand {
    /// To search the whole sky anew.
    Automatic,
    /// To search anew for the satellites over a place.
    Location(LatLon),
}

/// How far the receiver has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GpsState {
    /// It looks for any satellite, without knowing where it is.
    #[default]
    Autolocate,
    /// It looks for the satellites that should be over its last place.
    Searching,
    /// It listens to satellites, too few or too short a time yet.
    Acquiring,
    /// It has a position without a height.
    Flat {
        /// Corrections are in use.
        corrected: bool,
    },
    /// It has a position and a height.
    Full {
        /// Corrections are in use.
        corrected: bool,
    },
    /// It had a position and has lost it.
    Lost,
}

impl GpsState {
    /// The words of the information page.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Autolocate => "Autolocate",
            Self::Searching => "Searching the Sky",
            Self::Acquiring => "Acquiring Satellites",
            Self::Flat { corrected: false } => "2D GPS Location",
            Self::Flat { corrected: true } => "2D Differential",
            Self::Full { corrected: false } => "3D GPS Location",
            Self::Full { corrected: true } => "3D Differential",
            Self::Lost => "Lost Satellite Reception",
        }
    }
}

/// The receiver.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Receiver {
    /// How far it has come.
    pub state: GpsState,
    /// Where it last was, or where the pilot said it is.
    pub last_at: Option<LatLon>,
}

impl Receiver {
    pub(super) fn step(&mut self, sensed: &Sensed) {
        let used = sensed.satellites.iter().filter(|seen| seen.used).count();
        let had = matches!(
            self.state,
            GpsState::Flat { .. } | GpsState::Full { .. } | GpsState::Lost
        );
        self.state = match sensed.gps {
            Some(fix) => {
                self.last_at = Some(fix.at);
                let corrected = fix.augmented;
                // A host that lists no satellites still says that it has a position.
                if (1..FOR_HEIGHT).contains(&used) {
                    GpsState::Flat { corrected }
                } else {
                    GpsState::Full { corrected }
                }
            }
            None if had => GpsState::Lost,
            None if sensed.satellites.iter().any(|seen| seen.signal > 0.0) => GpsState::Acquiring,
            None if self.last_at.is_some() => GpsState::Searching,
            None => GpsState::Autolocate,
        };
    }

    /// The receiver searches: the pilot can help it with a place.
    #[must_use]
    pub const fn searches(&self) -> bool {
        !matches!(self.state, GpsState::Flat { .. } | GpsState::Full { .. })
    }

    pub(super) fn command(&mut self, command: GpsCommand) -> Result<(), Refusal> {
        self.last_at = match command {
            GpsCommand::Automatic => None,
            GpsCommand::Location(at) if at.is_on_earth() => Some(at),
            GpsCommand::Location(_) => return Err(Refusal::ValueOutOfRange),
        };
        self.state = match command {
            GpsCommand::Automatic => GpsState::Autolocate,
            GpsCommand::Location(_) => GpsState::Searching,
        };
        Ok(())
    }
}
