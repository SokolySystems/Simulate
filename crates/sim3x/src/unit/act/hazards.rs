//! What pressing something on the pages of the hazards does.

use super::{Popup, Setup};

/// Works what this display shows of the hazards.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum HazardAct {
    /// Shows the traffic nearer, or farther out when negative, by steps.
    ZoomTraffic(i32),
    /// Picks out the aircraft of this name, or none.
    Choose(Option<String>),
    /// Lets the radar pictures of the last hour run, or stops them.
    Animate,
}

/// Something of the weather that is chosen from a few.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WeatherChoice {
    /// The radar pictures.
    Radar,
    /// The altitude of the winds.
    Winds,
    /// The altitude of the temperatures.
    Temperatures,
    /// The altitude of the turbulence.
    Turbulence,
    /// The altitude of the ice.
    Icing,
    /// The kind of advisories for light aircraft.
    Airmets,
    /// The product the legend is of.
    Legend,
}

/// A window about the hazards.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum HazardWindow {
    /// Which of the terrain alerts are given.
    Sensitivity,
    /// What the colours of the weather mean.
    Legend,
    /// The products of the weather and their ages.
    WeatherInfo,
    /// The receiver of the data link.
    DataLink,
    /// The menu of that.
    DataLinkMenu,
    /// The ground stations it hears.
    Stations,
    /// More of the map's menu.
    MapMore,
    /// The menu of the map's setup.
    SetupMenu,
    /// Everything there is to something on a map.
    Told {
        /// What it is.
        title: String,
        /// All of it.
        text: String,
    },
}

impl HazardWindow {
    /// The menu that belongs to the window `open`, where it has one.
    pub(crate) const fn menu_of(open: &Popup) -> Option<Self> {
        match open {
            Popup::Setup(Setup::Map) => Some(Self::SetupMenu),
            Popup::Hazard(Self::DataLink) => Some(Self::DataLinkMenu),
            _ => None,
        }
    }
}
