//! What a chart tells of an airport, a navaid and an airway beyond their names and places.

use alloc::string::String;
use serde::{Deserialize, Serialize};

use super::{Airport, NavPoint, PointKind, RunwaySurface, Site, Usage};

/// What the runways of an airport are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surface {
    /// At least one is paved.
    Hard,
    /// Grass, gravel, earth or water.
    Soft,
    /// The database does not say.
    Unknown,
}

impl Surface {
    /// What a chart makes of a runway of `surface`.
    #[must_use]
    pub const fn of(surface: RunwaySurface) -> Self {
        match surface {
            RunwaySurface::Unknown => Self::Unknown,
            surface if surface.is_hard() => Self::Hard,
            _ => Self::Soft,
        }
    }
}

/// An airport as a chart marks it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AirportMark {
    /// The airport as a point.
    pub point: NavPoint,
    /// What lands there.
    pub site: Site,
    /// What its runways are made of.
    pub surface: Surface,
    /// Fuel is sold there.
    pub serviced: bool,
    /// Who may use it.
    pub usage: Usage,
    /// It has an instrument approach.
    pub instrument: bool,
}

/// How much an airport matters on a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AirportSize {
    /// It has a runway longer than 8100 feet.
    Large,
    /// It has a control tower, or a runway of 5000 feet or more.
    Medium,
    /// Any other.
    Small,
}

impl AirportMark {
    /// What the database's page on `airport` tells a chart.
    #[must_use]
    pub fn of(airport: &Airport, instrument: bool) -> Self {
        let surfaces = airport.runways.iter().map(|r| Surface::of(r.surface));
        let surface = surfaces.reduce(|best, next| match (best, next) {
            (Surface::Hard, _) | (_, Surface::Hard) => Surface::Hard,
            (Surface::Soft, _) | (_, Surface::Soft) => Surface::Soft,
            _ => Surface::Unknown,
        });
        Self {
            point: airport.point.clone(),
            site: airport.site,
            surface: surface.unwrap_or(Surface::Unknown),
            serviced: airport.fuel == Some(true),
            usage: airport.usage,
            instrument,
        }
    }

    /// How much it matters on a map.
    #[must_use]
    pub fn size(&self) -> AirportSize {
        let runway_ft = self.point.longest_runway_ft.unwrap_or(0.0);
        if runway_ft > 8_100.0 {
            AirportSize::Large
        } else if self.point.towered || runway_ft >= 5_000.0 {
            AirportSize::Medium
        } else {
            AirportSize::Small
        }
    }
}

/// What a navaid sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavaidKind {
    /// Radials alone.
    Vor,
    /// Radials and distance.
    VorDme,
    /// Distance alone.
    Dme,
    /// Radials, and distance and bearing for the military.
    Vortac,
    /// Distance and bearing for the military.
    Tacan,
    /// A signal to home on.
    Ndb,
}

/// A navaid as a chart marks it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavaidMark {
    /// The navaid as a point.
    pub point: NavPoint,
    /// What it sends.
    pub kind: NavaidKind,
}

impl NavaidMark {
    /// The mark of a navaid of which only its point is known.
    #[must_use]
    pub fn of(point: NavPoint) -> Self {
        let kind = match point.kind {
            PointKind::Ndb => NavaidKind::Ndb,
            _ => NavaidKind::Vor,
        };
        Self { point, kind }
    }
}

/// The part of the sky an airway is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AirwayLevel {
    /// Below 18 000 feet.
    Low,
    /// From 18 000 feet up.
    High,
}

/// A leg of an airway.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AirwayLeg {
    /// The airway, `V16`.
    pub route: String,
    /// The part of the sky it is in.
    pub level: AirwayLevel,
    /// Its two ends.
    pub ends: [NavPoint; 2],
    /// The lowest altitude to fly it at, feet above mean sea level, where one is published.
    pub minimum_ft: Option<f64>,
}
