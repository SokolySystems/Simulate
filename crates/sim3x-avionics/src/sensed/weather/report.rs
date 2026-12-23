//! Reports, forecasts, notices and advisories.

use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use super::WeatherProduct;
use crate::earth::LatLon;

/// A weather report of an airport.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metar {
    /// The station.
    pub ident: String,
    /// Where it is.
    pub at: LatLon,
    /// The report as sent.
    pub text: String,
    /// Ceiling above the ground, feet, when there is one.
    pub ceiling_ft: Option<f64>,
    /// Visibility, statute miles.
    pub visibility_sm: Option<f64>,
    /// Wind direction, true degrees, absent when variable.
    pub wind_deg: Option<f64>,
    /// Wind speed, knots.
    pub wind_kt: f64,
    /// Gust speed, knots.
    pub gust_kt: Option<f64>,
    /// Altimeter setting, inches of mercury.
    pub altimeter_inhg: Option<f64>,
    /// Temperature, Celsius.
    pub temperature_c: Option<f64>,
    /// Dew point, Celsius.
    pub dewpoint_c: Option<f64>,
    /// Age of the observation, minutes.
    pub age_min: f64,
}

/// A weather forecast for an airport.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Forecast {
    /// The airport.
    pub ident: String,
    /// The forecast as sent.
    pub text: String,
    /// Age of the forecast, minutes.
    pub age_min: f64,
}

/// A notice about an airport.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Notam {
    /// The airport.
    pub ident: String,
    /// The notice as sent.
    pub text: String,
    /// Age of the notice, minutes.
    pub age_min: f64,
}

/// A weather advisory or a temporary flight restriction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Advisory {
    /// What it is.
    pub kind: AdvisoryKind,
    /// Its text.
    pub text: String,
    /// The area it covers.
    pub outline: Vec<LatLon>,
    /// Age of the advisory, minutes.
    pub age_min: f64,
}

/// What an advisory warns of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdvisoryKind {
    /// Significant weather for all aircraft.
    Sigmet,
    /// Weather significant for light aircraft.
    Airmet(AirmetKind),
    /// A centre's own advisory, until one of the others is issued.
    CentreAdvisory,
    /// A temporary flight restriction.
    FlightRestriction {
        /// It is in force now.
        active: bool,
    },
}

impl AdvisoryKind {
    /// The product it is sent as.
    #[must_use]
    pub const fn product(self) -> WeatherProduct {
        match self {
            Self::Sigmet => WeatherProduct::Sigmet,
            Self::Airmet(_) => WeatherProduct::Airmet,
            Self::CentreAdvisory => WeatherProduct::CentreAdvisory,
            Self::FlightRestriction { .. } => WeatherProduct::FlightRestriction,
        }
    }
}

/// What makes weather significant for light aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirmetKind {
    /// Low ceilings and poor visibility.
    LowVisibility,
    /// Mountains in cloud.
    MountainObscuration,
    /// Turbulence.
    Turbulence,
    /// Icing.
    Icing,
    /// Strong winds at the surface.
    SurfaceWinds,
    /// Wind shear near the ground.
    WindShear,
}

impl AirmetKind {
    /// All of them.
    pub const ALL: [Self; 6] = [
        Self::LowVisibility,
        Self::MountainObscuration,
        Self::Turbulence,
        Self::Icing,
        Self::SurfaceWinds,
        Self::WindShear,
    ];

    /// What the displays call it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::LowVisibility => "IFR",
            Self::MountainObscuration => "Mtn Obscuration",
            Self::Turbulence => "Turbulence",
            Self::Icing => "Icing",
            Self::SurfaceWinds => "Surface Winds",
            Self::WindShear => "Low Level Shear",
        }
    }
}

/// How severe icing or turbulence is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Intensity {
    /// None to speak of.
    Negligible,
    /// Hardly any.
    Trace,
    /// Between trace and light.
    TraceToLight,
    /// Light.
    Light,
    /// Between light and moderate.
    LightToModerate,
    /// Moderate.
    Moderate,
    /// Between moderate and severe.
    ModerateToSevere,
    /// Severe.
    Severe,
    /// Extreme.
    Extreme,
}

impl Intensity {
    /// The number a forecast grid gives it. Zero is nothing.
    #[must_use]
    pub const fn level(self) -> u8 {
        match self {
            Self::Negligible => 0,
            Self::Trace | Self::TraceToLight => 1,
            Self::Light | Self::LightToModerate => 2,
            Self::Moderate | Self::ModerateToSevere => 3,
            Self::Severe => 4,
            Self::Extreme => 5,
        }
    }

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Negligible => "Negligible",
            Self::Trace => "Trace",
            Self::TraceToLight => "Trace to Light",
            Self::Light => "Light",
            Self::LightToModerate => "Light to Moderate",
            Self::Moderate => "Moderate",
            Self::ModerateToSevere => "Moderate to Severe",
            Self::Severe => "Severe",
            Self::Extreme => "Extreme",
        }
    }
}

/// How much of the sky is covered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkyCover {
    /// It was not told.
    Unknown,
    /// None.
    Clear,
    /// A little.
    Few,
    /// Up to half.
    Scattered,
    /// More than half.
    Broken,
    /// All.
    Overcast,
    /// The pilot was in cloud.
    InCloud,
}

/// What a pilot reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reported {
    /// Ice on the aircraft.
    Icing(Intensity),
    /// The sky.
    Sky(SkyCover),
    /// Turbulence.
    Turbulence(Intensity),
}

/// A pilot's report of the weather met.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PilotReport {
    /// Where it was met.
    pub at: LatLon,
    /// What was met.
    pub of: Reported,
    /// The report as sent.
    pub text: String,
    /// Age of the report, minutes.
    pub age_min: f64,
}
