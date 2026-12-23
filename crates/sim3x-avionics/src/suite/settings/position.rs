//! How a position is written.

use serde::{Deserialize, Serialize};

/// How a place is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LocationFormat {
    /// Degrees.
    Degrees,
    /// Degrees and minutes.
    #[default]
    Minutes,
    /// Degrees, minutes and seconds.
    Seconds,
    /// The universal transverse Mercator grid.
    Grid,
}

/// The figure of the earth positions are referred to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MapDatum {
    /// The satellites' own.
    #[default]
    Wgs84,
    /// North America, 1983.
    Nad83,
    /// North America, 1927, mean of the contiguous states.
    Nad27,
    /// Europe, 1950, mean.
    European1950,
    /// Great Britain, 1936, mean.
    Osgb36,
    /// Tokyo, mean.
    Tokyo,
}

/// How positions are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PositionSetup {
    /// The format.
    pub format: LocationFormat,
    /// The datum.
    pub datum: MapDatum,
}
