//! How the flown track is recorded, and what is drawn ahead of and behind the aircraft.

use serde::{Deserialize, Serialize};

/// What happens when the track log is full.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RecordMode {
    /// The newest places take the oldest ones' room.
    #[default]
    Wrap,
    /// The recording ends.
    Fill,
}

/// When a place of the track is recorded.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum TrackInterval {
    /// After this distance, nautical miles.
    Distance(f64),
    /// After this time, seconds.
    Time(u32),
    /// Only when the track cannot be drawn again without it.
    #[default]
    Auto,
}

/// A colour of a track on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TrackColour {
    /// Black.
    Black,
    /// Dark red.
    DarkRed,
    /// Dark green.
    DarkGreen,
    /// Dark yellow.
    DarkYellow,
    /// Dark blue.
    DarkBlue,
    /// Dark magenta.
    DarkMagenta,
    /// Dark cyan.
    DarkCyan,
    /// Light gray.
    LightGray,
    /// Dark gray.
    DarkGray,
    /// Red.
    Red,
    /// Green.
    Green,
    /// Yellow.
    Yellow,
    /// Blue.
    Blue,
    /// Magenta.
    Magenta,
    /// Cyan.
    Cyan,
    /// White.
    #[default]
    White,
}

impl TrackColour {
    /// Every colour, in the order a list shows them.
    pub const ALL: [Self; 16] = [
        Self::Black,
        Self::DarkRed,
        Self::DarkGreen,
        Self::DarkYellow,
        Self::DarkBlue,
        Self::DarkMagenta,
        Self::DarkCyan,
        Self::LightGray,
        Self::DarkGray,
        Self::Red,
        Self::Green,
        Self::Yellow,
        Self::Blue,
        Self::Magenta,
        Self::Cyan,
        Self::White,
    ];

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Black => "Black",
            Self::DarkRed => "Dark Red",
            Self::DarkGreen => "Dark Green",
            Self::DarkYellow => "Dark Yellow",
            Self::DarkBlue => "Dark Blue",
            Self::DarkMagenta => "Dark Magenta",
            Self::DarkCyan => "Dark Cyan",
            Self::LightGray => "Light Gray",
            Self::DarkGray => "Dark Gray",
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Yellow => "Yellow",
            Self::Blue => "Blue",
            Self::Magenta => "Magenta",
            Self::Cyan => "Cyan",
            Self::White => "White",
        }
    }

    /// Its red, green and blue.
    #[must_use]
    pub const fn rgb(self) -> [u8; 3] {
        match self {
            Self::Black => [0, 0, 0],
            Self::DarkRed => [140, 0, 0],
            Self::DarkGreen => [0, 110, 0],
            Self::DarkYellow => [140, 130, 0],
            Self::DarkBlue => [0, 0, 150],
            Self::DarkMagenta => [140, 0, 140],
            Self::DarkCyan => [0, 130, 140],
            Self::LightGray => [200, 200, 200],
            Self::DarkGray => [110, 110, 110],
            Self::Red => [255, 0, 0],
            Self::Green => [0, 230, 0],
            Self::Yellow => [255, 240, 0],
            Self::Blue => [40, 80, 255],
            Self::Magenta => [255, 0, 255],
            Self::Cyan => [0, 255, 255],
            Self::White => [255, 255, 255],
        }
    }
}

/// The line drawn ahead of the aircraft along its track.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TrackVector {
    /// None.
    Off,
    /// As long as this distance, nautical miles.
    Distance(f64),
    /// As long as the aircraft flies in this time, seconds.
    Time(u16),
}

/// How the track is recorded and drawn.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrackSetup {
    /// What happens when the log is full.
    pub record: RecordMode,
    /// When a place is recorded.
    pub interval: TrackInterval,
    /// The active track's colour on the map.
    pub colour: TrackColour,
    /// The line ahead of the aircraft.
    pub vector: TrackVector,
}

impl Default for TrackSetup {
    fn default() -> Self {
        Self {
            record: RecordMode::default(),
            interval: TrackInterval::default(),
            colour: TrackColour::default(),
            vector: TrackVector::Time(60),
        }
    }
}
