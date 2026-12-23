//! Which features the map draws, and up to what range.

use serde::{Deserialize, Serialize};

use super::super::shown::Shown;
use crate::navdata::{AirspaceClass, AirwayLevel, NavaidKind};

/// How much the map draws at a range: each step from normal shows what comes and goes by
/// itself up to a range one longer, or one shorter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DetailLevel {
    /// Two ranges shorter.
    Least,
    /// One range shorter.
    Less,
    /// As designed.
    #[default]
    Normal,
    /// One range longer.
    More,
    /// Two ranges longer.
    Most,
}

impl DetailLevel {
    /// What the widest range of a feature is multiplied by. One range is about 1.6 times
    /// the one below it.
    #[must_use]
    pub const fn stretch(self) -> f64 {
        match self {
            Self::Least => 0.4,
            Self::Less => 0.625,
            Self::Normal => 1.0,
            Self::More => 1.67,
            Self::Most => 2.5,
        }
    }
}

/// The size of the letters beside a symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextSize {
    /// Small.
    Small,
    /// Medium.
    #[default]
    Medium,
    /// Large.
    Large,
}

impl TextSize {
    /// How large the letters are beside medium ones.
    #[must_use]
    pub const fn factor(self) -> f32 {
        match self {
            Self::Small => 0.84,
            Self::Medium => 1.0,
            Self::Large => 1.3,
        }
    }
}

/// The ground, the weather and the traffic on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapLayers {
    /// Shaded terrain heights.
    pub topography: bool,
    /// Terrain near the aircraft's altitude in yellow and red.
    pub terrain: bool,
    /// Obstacles.
    pub obstacles: bool,
    /// Traffic.
    pub traffic: bool,
    /// The weather received over the data link.
    pub weather: bool,
    /// Roads.
    pub roads: bool,
    /// Cities.
    pub cities: bool,
}

impl Default for MapLayers {
    fn default() -> Self {
        Self {
            topography: true,
            terrain: false,
            obstacles: true,
            traffic: true,
            weather: true,
            roads: true,
            cities: true,
        }
    }
}

/// The airports on the map and what belongs to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirportFeatures {
    /// Airports with a runway a transport can use.
    pub large: Shown,
    /// Airports with a control tower or a runway of middle length.
    pub medium: Shown,
    /// All others, heliports and seaplane bases among them.
    pub small: Shown,
    /// The letters beside them.
    pub text: TextSize,
    /// Extended centre lines of their runways.
    pub runway_extensions: Shown,
    /// The numbers at the ends of their runways.
    pub runway_numbers: Shown,
    /// Visual reporting points.
    pub visual_points: Shown,
    /// Their taxiways, aprons and buildings at close ranges.
    pub diagrams: bool,
}

impl Default for AirportFeatures {
    fn default() -> Self {
        Self {
            large: Shown::Auto,
            medium: Shown::Auto,
            small: Shown::Auto,
            text: TextSize::Medium,
            runway_extensions: Shown::Auto,
            runway_numbers: Shown::Auto,
            visual_points: Shown::Auto,
            diagrams: true,
        }
    }
}

/// Which airways the map draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Airways {
    /// None.
    #[default]
    Off,
    /// Those below 18 000 feet.
    Low,
    /// Those from 18 000 feet up.
    High,
    /// All.
    Both,
}

impl Airways {
    /// Whether the airways of `level` are drawn.
    #[must_use]
    pub const fn show(self, level: AirwayLevel) -> bool {
        match self {
            Self::Off => false,
            Self::Low => matches!(level, AirwayLevel::Low),
            Self::High => matches!(level, AirwayLevel::High),
            Self::Both => true,
        }
    }
}

/// The navaids, fixes and airways on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NavaidFeatures {
    /// Ranges and distance measuring stations.
    pub vors: Shown,
    /// Beacons.
    pub ndbs: Shown,
    /// Intersections.
    pub fixes: Shown,
    /// Waypoints the pilot stored.
    pub user_points: Shown,
    /// The letters beside them.
    pub text: TextSize,
    /// Airways.
    pub airways: Airways,
}

impl NavaidFeatures {
    /// When navaids of `kind` are drawn.
    #[must_use]
    pub const fn of(&self, kind: NavaidKind) -> Shown {
        match kind {
            NavaidKind::Ndb => self.ndbs,
            _ => self.vors,
        }
    }
}

/// The airspaces on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirspaceFeatures {
    /// Class B and terminal manoeuvring areas.
    pub class_b: Shown,
    /// Class C and terminal control areas.
    pub class_c: Shown,
    /// Class D.
    pub class_d: Shown,
    /// Restricted and prohibited areas.
    pub restricted: Shown,
    /// Military operations areas.
    pub military: Shown,
    /// Warning areas.
    pub warning: Shown,
    /// Alert areas.
    pub alert: Shown,
    /// All others, identification zones among them.
    pub other: Shown,
    /// Airspaces near the aircraft's altitude stand out and the others are faint.
    pub by_altitude: bool,
    /// Their floors and ceilings.
    pub labels: Shown,
}

impl AirspaceFeatures {
    /// When airspaces of `class` are drawn.
    #[must_use]
    pub const fn of(&self, class: AirspaceClass) -> Shown {
        match class {
            AirspaceClass::B => self.class_b,
            AirspaceClass::C => self.class_c,
            AirspaceClass::D => self.class_d,
            AirspaceClass::Restricted | AirspaceClass::Prohibited => self.restricted,
            AirspaceClass::Military => self.military,
            AirspaceClass::Warning => self.warning,
            AirspaceClass::Alert => self.alert,
            AirspaceClass::Other | AirspaceClass::EuroAirway => self.other,
        }
    }
}

impl Default for AirspaceFeatures {
    fn default() -> Self {
        Self {
            class_b: Shown::Auto,
            class_c: Shown::Auto,
            class_d: Shown::Auto,
            restricted: Shown::Auto,
            military: Shown::Auto,
            warning: Shown::Auto,
            alert: Shown::Auto,
            other: Shown::Auto,
            by_altitude: true,
            labels: Shown::Auto,
        }
    }
}
