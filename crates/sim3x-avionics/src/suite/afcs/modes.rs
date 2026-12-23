//! The modes of the flight director.

use libm::round;
use serde::{Deserialize, Serialize};

use super::capture::HOLD_WITHIN_FT;
use super::laws::State;
use super::{Afcs, FLASH_S};

/// A lateral mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lateral {
    /// Holds a bank.
    #[default]
    Roll,
    /// Flies the selected heading.
    Heading,
    /// Flies the selected ground track.
    Track,
    /// Follows the satellite navigator.
    Gps,
    /// Follows a radial.
    Vor,
    /// Follows a localizer's front course.
    Localizer,
    /// Follows a localizer's back course.
    BackCourse,
    /// Wings level.
    Level,
    /// Wings level for the takeoff.
    Takeoff,
    /// Wings level for the go-around.
    GoAround,
}

impl Lateral {
    /// The annunciation.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Roll => "ROL",
            Self::Heading => "HDG",
            Self::Track => "TRK",
            Self::Gps => "GPS",
            Self::Vor => "VOR",
            Self::Localizer => "LOC",
            Self::BackCourse => "BC",
            Self::Level => "LVL",
            Self::Takeoff => "TO",
            Self::GoAround => "GA",
        }
    }

    /// The mode follows a navigation source.
    #[must_use]
    pub const fn navigates(self) -> bool {
        matches!(
            self,
            Self::Gps | Self::Vor | Self::Localizer | Self::BackCourse
        )
    }

    /// The mode follows a localizer, on either course.
    pub(super) const fn follows_localizer(self) -> bool {
        matches!(self, Self::Localizer | Self::BackCourse)
    }
}

/// A vertical mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Vertical {
    /// Holds a pitch.
    #[default]
    Pitch,
    /// Levels off at the selected altitude.
    SelectedCapture,
    /// Levels off at the altitude of the vertical profile.
    ProfileCapture,
    /// Holds an altitude.
    Altitude,
    /// Holds a vertical speed.
    VerticalSpeed,
    /// Holds an airspeed.
    Airspeed,
    /// Follows a descent.
    Profile,
    /// Follows a satellite glidepath.
    Glidepath,
    /// Follows a glide slope.
    Glideslope,
    /// Zero vertical speed.
    Level,
    /// A pitch for the takeoff.
    Takeoff,
    /// A pitch for the go-around.
    GoAround,
}

impl Vertical {
    /// The annunciation.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pitch => "PIT",
            Self::SelectedCapture => "ALTS",
            Self::ProfileCapture => "ALTV",
            Self::Altitude => "ALT",
            Self::VerticalSpeed => "VS",
            Self::Airspeed => "IAS",
            Self::Profile => "VNAV",
            Self::Glidepath => "GP",
            Self::Glideslope => "GS",
            Self::Level => "LVL",
            Self::Takeoff => "TO",
            Self::GoAround => "GA",
        }
    }

    /// The mode follows a path an approach gives, which means nothing off its course.
    #[must_use]
    pub const fn is_approach_path(self) -> bool {
        matches!(self, Self::Glidepath | Self::Glideslope)
    }

    /// The mode levels off at an altitude.
    #[must_use]
    pub const fn captures(self) -> bool {
        matches!(self, Self::SelectedCapture | Self::ProfileCapture)
    }

    /// The mode is computed from the attitude alone; the others need air data.
    pub(super) const fn flies_without_air_data(self) -> bool {
        matches!(self, Self::Pitch | Self::Takeoff | Self::GoAround)
    }

    /// The mode climbs or descends to the selected altitude, so its capture is armed.
    pub(super) const fn seeks_altitude(self) -> bool {
        matches!(
            self,
            Self::Pitch
                | Self::VerticalSpeed
                | Self::Airspeed
                | Self::Takeoff
                | Self::GoAround
                | Self::Profile
        )
    }
}

/// Where an armed descent is captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) enum Rejoin {
    /// Wherever the deviation from it is in scale.
    #[default]
    InScale,
    /// Not yet: another mode took the aircraft off the path, and it is still on it.
    Interrupted,
    /// Where the aircraft meets the path again.
    Crossing,
}

impl Afcs {
    /// Makes `mode` active because the pilot asked for it.
    pub(super) fn select_lateral(&mut self, mode: Lateral, state: &State) {
        self.lateral = mode;
        self.flashing.lateral_s = 0.0;
        self.flashing.lost_lateral = None;
        if mode == Lateral::Roll {
            self.reference.roll_deg = held_bank(state.roll_deg);
        }
    }

    /// Makes `mode` active because the pilot asked for it. Its reference is what the
    /// aircraft does now.
    pub(super) fn select_vertical(&mut self, mode: Vertical, state: &State) {
        self.vertical = mode;
        self.flashing.vertical_s = 0.0;
        self.flashing.lost_vertical = None;
        self.flashing.reference_s = FLASH_S;
        self.altitude_armed = mode.seeks_altitude().then_some(Vertical::SelectedCapture);
        self.began_at_ft = state
            .air
            .filter(|air| (air.altitude_ft - state.selected_ft).abs() <= HOLD_WITHIN_FT)
            .map(|_| state.selected_ft);
        let reference = &mut self.reference;
        if mode == Vertical::Pitch {
            reference.pitch_deg = round(state.pitch_deg * 2.0) / 2.0;
        }
        let Some(air) = &state.air else { return };
        match mode {
            Vertical::Altitude => {
                reference.altitude_ft = round(air.altitude_ft / 10.0) * 10.0;
                reference.altitude_begun_ft = reference.altitude_ft;
            }
            Vertical::VerticalSpeed => {
                reference.vs_fpm = round(air.vs_fpm / 100.0) * 100.0;
            }
            Vertical::Airspeed => reference.ias_kt = round(air.ias_kt),
            _ => {}
        }
    }

    pub(super) fn capture_as_lateral(&mut self, mode: Lateral) {
        self.lateral = mode;
        self.lateral_armed = None;
        self.flashing.lateral_s = FLASH_S;
        self.flashing.lost_lateral = None;
    }

    pub(super) fn capture_as_vertical(&mut self, mode: Vertical) {
        self.vertical = mode;
        self.flashing.vertical_s = FLASH_S;
        self.flashing.reference_s = FLASH_S;
        self.flashing.lost_vertical = None;
    }
}

/// The bank roll hold keeps when it begins at `roll_deg`.
fn held_bank(roll_deg: f64) -> f64 {
    if roll_deg.abs() < 6.0 {
        0.0
    } else {
        roll_deg.clamp(-20.0, 20.0)
    }
}
