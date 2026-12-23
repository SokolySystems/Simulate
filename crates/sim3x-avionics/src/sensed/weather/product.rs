//! The products of the broadcast, how often they are sent and how long they are good for.

use serde::{Deserialize, Serialize};

/// A product of the broadcast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WeatherProduct {
    /// The radar picture of the region.
    RegionalRadar,
    /// The radar picture of the country.
    NationalRadar,
    /// The forecast heights of the clouds.
    CloudTops,
    /// Winds and temperatures aloft.
    Aloft,
    /// Lightning strikes.
    Lightning,
    /// Airport reports.
    Metar,
    /// Airport forecasts.
    Taf,
    /// Advisories of the centres.
    CentreAdvisory,
    /// Weather significant for light aircraft.
    Airmet,
    /// Weather significant for all aircraft.
    Sigmet,
    /// Pilots' reports.
    PilotReport,
    /// Notices about airports.
    Notam,
    /// Temporary flight restrictions, sent with the notices.
    FlightRestriction,
    /// The turbulence forecast.
    Turbulence,
    /// The icing forecast.
    Icing,
}

impl WeatherProduct {
    /// All of them.
    pub const ALL: [Self; 15] = [
        Self::RegionalRadar,
        Self::NationalRadar,
        Self::CloudTops,
        Self::Aloft,
        Self::Lightning,
        Self::Metar,
        Self::Taf,
        Self::CentreAdvisory,
        Self::Airmet,
        Self::Sigmet,
        Self::PilotReport,
        Self::Notam,
        Self::FlightRestriction,
        Self::Turbulence,
        Self::Icing,
    ];

    /// What the displays call it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::RegionalRadar => "NEXRAD Radar (Regional)",
            Self::NationalRadar => "NEXRAD Radar (CONUS)",
            Self::CloudTops => "Cloud Tops Forecast",
            Self::Aloft => "Winds & Temps Aloft",
            Self::Lightning => "Lightning",
            Self::Metar => "METAR",
            Self::Taf => "TAF",
            Self::CentreAdvisory => "Center WX Advisory",
            Self::Airmet => "G-AIRMET",
            Self::Sigmet => "SIGMET",
            Self::PilotReport => "Pilot Reports",
            Self::Notam => "NOTAM",
            Self::FlightRestriction => "TFR",
            Self::Turbulence => "Turbulence Forecast",
            Self::Icing => "Icing Forecast",
        }
    }

    /// Minutes after which it is no longer shown.
    #[must_use]
    pub const fn expires_min(self) -> f64 {
        match self {
            Self::RegionalRadar | Self::NationalRadar | Self::Lightning => 75.0,
            Self::CloudTops | Self::Turbulence | Self::Icing => 105.0,
            Self::CentreAdvisory => 120.0,
            Self::PilotReport => 240.0,
            Self::Metar => 480.0,
            Self::Aloft
            | Self::Taf
            | Self::Airmet
            | Self::Sigmet
            | Self::Notam
            | Self::FlightRestriction => 720.0,
        }
    }

    /// Minutes between two times the ground stations send it.
    #[must_use]
    pub const fn sent_every_min(self) -> f64 {
        match self {
            Self::RegionalRadar => 2.5,
            Self::Lightning | Self::Metar | Self::Airmet | Self::Sigmet => 5.0,
            Self::Aloft
            | Self::Taf
            | Self::CentreAdvisory
            | Self::PilotReport
            | Self::Notam
            | Self::FlightRestriction => 10.0,
            Self::NationalRadar | Self::CloudTops | Self::Turbulence | Self::Icing => 15.0,
        }
    }

    /// More than half of the time it is good for is over at the age of `minutes`.
    #[must_use]
    pub fn is_old(self, minutes: f64) -> bool {
        minutes > self.expires_min() / 2.0
    }
}
