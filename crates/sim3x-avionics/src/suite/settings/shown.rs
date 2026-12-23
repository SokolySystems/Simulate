//! What the moving map shows up to which range.

use serde::{Deserialize, Serialize};

/// The ranges of the map at which something is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Shown {
    /// At none.
    Off,
    /// At those at which it does not crowd the map and can be read.
    #[default]
    Auto,
    /// At all.
    On,
    /// Up to this range, nautical miles.
    UpTo(u16),
}

impl Shown {
    /// The ranges a pilot can choose as the widest, nautical miles.
    pub const RANGES_NM: [u16; 13] = [2, 3, 5, 8, 12, 20, 30, 50, 80, 120, 200, 300, 500];

    /// Whether it is shown on a map of `range_nm`, when it can be read up to `auto_nm`.
    #[must_use]
    pub fn at(self, range_nm: f64, auto_nm: f64) -> bool {
        match self {
            Self::Off => false,
            Self::On => true,
            Self::Auto => range_nm <= auto_nm,
            Self::UpTo(limit_nm) => range_nm <= f64::from(limit_nm),
        }
    }
}

/// What the map shows of the traffic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
