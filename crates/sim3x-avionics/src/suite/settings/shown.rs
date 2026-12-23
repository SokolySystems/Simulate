//! What of the data link the moving map shows, and up to which range.

use serde::{Deserialize, Serialize};

/// The ranges of the map at which something is shown.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Shown {
    /// At none.
    Off,
    /// At all.
    On,
    /// At those at which it can still be read.
    #[default]
    Auto,
    /// Up to this range, nautical miles.
    UpTo(f64),
}

impl Shown {
    /// It is shown on a map of `range_nm`, when it can be read up to `readable_nm`.
    #[must_use]
    pub fn at(self, range_nm: f64, readable_nm: f64) -> bool {
        match self {
            Self::Off => false,
            Self::On => true,
            Self::Auto => range_nm <= readable_nm,
            Self::UpTo(limit_nm) => range_nm <= limit_nm,
        }
    }
}

/// What the map shows of the traffic.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TrafficOnMap {
    /// The symbols.
    pub symbols: Shown,
    /// Relative altitude, trend and vector.
    pub labels: Shown,
    /// The names.
    pub idents: Shown,
    /// The vectors show how the traffic moves seen from the aircraft, not over the ground.
    pub relative_vectors: bool,
}

/// What the map shows of the weather.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeatherOnMap {
    /// The radar picture.
    pub radar: Shown,
    /// The forecast heights of the clouds: unlike the others, from this range on.
    pub cloud_tops: Shown,
    /// Lightning strikes.
    pub lightning: Shown,
    /// Airport weather flags.
    pub metars: Shown,
    /// Weather significant for light aircraft.
    pub airmets: Shown,
    /// Advisories of the centres.
    pub centre_advisories: Shown,
    /// Weather significant for all aircraft.
    pub sigmets: Shown,
    /// Temporary flight restrictions.
    pub restrictions: Shown,
    /// Pilots' reports.
    pub pilot_reports: Shown,
}

impl Default for WeatherOnMap {
    fn default() -> Self {
        Self {
            radar: Shown::Auto,
            cloud_tops: Shown::Off,
            lightning: Shown::Auto,
            metars: Shown::Auto,
            airmets: Shown::Off,
            centre_advisories: Shown::Auto,
            sigmets: Shown::Auto,
            restrictions: Shown::Auto,
            pilot_reports: Shown::Auto,
        }
    }
}
