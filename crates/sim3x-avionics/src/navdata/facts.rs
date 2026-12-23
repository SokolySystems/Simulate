//! What a database says of an airport beyond its name and its place, and which airports a
//! pilot wants to be offered.

use serde::{Deserialize, Serialize};

use super::Airport;

/// Who may use an airport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Usage {
    /// Anyone.
    Public,
    /// Those its owner lets.
    Private,
    /// The armed forces.
    Military,
    /// The database does not say.
    #[default]
    Unknown,
}

impl Usage {
    /// Not everyone may land there.
    #[must_use]
    pub const fn is_restricted(self) -> bool {
        matches!(self, Self::Private | Self::Military)
    }
}

/// What lands at an airport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Site {
    /// Aeroplanes on wheels.
    #[default]
    Land,
    /// Helicopters.
    Heliport,
    /// Aeroplanes on floats.
    Water,
}

/// What a runway is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RunwaySurface {
    /// Asphalt, concrete or another pavement.
    Hard,
    /// Grass.
    Turf,
    /// Ground sealed against water and dust.
    Sealed,
    /// Gravel.
    Gravel,
    /// Earth or sand.
    Dirt,
    /// Unpaved, or paved in part.
    Soft,
    /// Water.
    Water,
    /// The database does not say.
    #[default]
    Unknown,
}

impl RunwaySurface {
    /// The word the pilot reads.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Hard => "Hard",
            Self::Turf => "Turf",
            Self::Sealed => "Sealed",
            Self::Gravel => "Gravel",
            Self::Dirt => "Dirt",
            Self::Soft => "Soft",
            Self::Water => "Water",
            Self::Unknown => "Unknown",
        }
    }

    /// Paved, or as good as paved.
    #[must_use]
    pub const fn is_hard(self) -> bool {
        matches!(self, Self::Hard | Self::Sealed)
    }
}

/// When the lights of a runway burn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RunwayLights {
    /// It has none.
    None,
    /// For part of the night, or on request.
    PartTime,
    /// All night.
    FullTime,
    /// When a pilot keys the microphone on this frequency, kilohertz.
    Piloted(u32),
    /// The database does not say.
    #[default]
    Unknown,
}

/// The surfaces a pilot wants to land on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WantedSurface {
    /// Any, water too.
    #[default]
    Any,
    /// Paved.
    HardOnly,
    /// Any but water.
    HardOrSoft,
    /// Water.
    WaterOnly,
}

/// Which airports a pilot wants among the nearest.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AirportCriteria {
    /// What a runway must be made of.
    pub surface: WantedSurface,
    /// The shortest runway wanted, feet.
    pub runway_ft: f64,
    /// Private airports too.
    pub private: bool,
    /// Heliports too.
    pub heliports: bool,
}

impl AirportCriteria {
    /// Whether `airport` is wanted. A heliport has no runway to be measured by.
    #[must_use]
    pub fn admit(&self, airport: &Airport) -> bool {
        if airport.usage == Usage::Private && !self.private {
            return false;
        }
        if airport.site == Site::Heliport {
            return self.heliports;
        }
        let afloat = airport.site == Site::Water;
        let wanted = |surface: RunwaySurface| {
            let water = afloat || surface == RunwaySurface::Water;
            match self.surface {
                WantedSurface::Any => true,
                WantedSurface::HardOnly => surface.is_hard(),
                WantedSurface::HardOrSoft => !water,
                WantedSurface::WaterOnly => water,
            }
        };
        if airport.runways.is_empty() {
            // Its longest runway may be known where its runways are not.
            let longest_ft = airport.point.longest_runway_ft.unwrap_or(0.0);
            return wanted(RunwaySurface::Unknown) && longest_ft >= self.runway_ft;
        }
        let runways = airport.runways.iter();
        runways
            .filter(|runway| wanted(runway.surface))
            .any(|runway| runway.length_ft >= self.runway_ft)
    }
}

/// The symbol a pilot gave a stored waypoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UserSymbol {
    /// What a waypoint has until the pilot chooses another.
    #[default]
    Waypoint,
    /// A flag.
    Flag,
    /// A landing strip.
    Airport,
    /// A place for helicopters.
    Heliport,
    /// Fuel.
    Fuel,
    /// A mast or a tower.
    Tower,
    /// Houses.
    Town,
}

impl UserSymbol {
    /// Every one there is.
    pub const ALL: [Self; 7] = [
        Self::Waypoint,
        Self::Flag,
        Self::Airport,
        Self::Heliport,
        Self::Fuel,
        Self::Tower,
        Self::Town,
    ];

    /// What it is called.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Waypoint => "Waypoint",
            Self::Flag => "Flag",
            Self::Airport => "Airport",
            Self::Heliport => "Heliport",
            Self::Fuel => "Fuel",
            Self::Tower => "Tower",
            Self::Town => "Town",
        }
    }
}
