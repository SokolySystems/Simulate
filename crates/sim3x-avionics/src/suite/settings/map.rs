//! How the moving map is set up.

mod features;

pub use features::{
    AirportFeatures, AirspaceFeatures, Airways, DetailLevel, MapLayers, NavaidFeatures, TextSize,
};

use serde::{Deserialize, Serialize};

use super::shown::{TrafficOnMap, WeatherOnMap};

/// Which way is up on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MapOrientation {
    /// True north.
    #[default]
    NorthUp,
    /// The ground track.
    TrackUp,
    /// The course of the leg being flown.
    CourseUp,
}

/// The kind of chart the map looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MapType {
    /// For flight by sight: coloured ground.
    #[default]
    Vfr,
    /// For flight by instruments: a white ground with dark airways and symbols.
    Ifr,
}

/// The least and the most fuel reserve the rings can be set to, minutes.
const RESERVE_MIN: [u16; 2] = [0, 23 * 60 + 59];

/// How the moving map is set up.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MapSetup {
    /// Which way is up.
    pub orientation: MapOrientation,
    /// Above this range north is up, nautical miles.
    pub north_up_above_nm: Option<f64>,
    /// North is up while the aircraft is on the ground.
    pub north_up_on_ground: bool,
    /// The range follows the next waypoint.
    pub auto_zoom: bool,
    /// How much is drawn at a range.
    pub detail: DetailLevel,
    /// The compass arc is drawn.
    pub compass_arc: bool,
    /// The leg being flown is named on the map and on the charts.
    pub plan_info: bool,
    /// The kind of chart it looks like.
    pub map_type: MapType,
    /// The fuel range rings are drawn.
    pub fuel_range: bool,
    /// The reserve they keep, minutes.
    pub fuel_reserve_min: u16,
    /// The glide range ring is drawn.
    pub glide_ring: bool,
    /// The arc on which the selected altitude is reached is drawn.
    pub altitude_arc: bool,
    /// Length of the vector ahead of the aircraft, seconds of flight.
    pub track_vector_s: Option<u16>,
    /// The flown track is drawn.
    pub track_log: bool,
    /// The line to the best airport is drawn.
    pub best_airport_line: bool,
    /// The ground, the weather and the traffic.
    pub layers: MapLayers,
    /// The airports and what belongs to them.
    pub airports: AirportFeatures,
    /// The navaids, fixes and airways.
    pub navaids: NavaidFeatures,
    /// The airspaces.
    pub airspaces: AirspaceFeatures,
    /// What of the traffic is drawn, while it is.
    pub traffic: TrafficOnMap,
    /// What of the weather is drawn, while it is.
    pub weather: WeatherOnMap,
}

impl MapSetup {
    /// Changes the reserve of the fuel range rings by some minutes.
    pub fn change_reserve(&mut self, minutes: i16) {
        let [least, most] = RESERVE_MIN;
        let changed = self.fuel_reserve_min.saturating_add_signed(minutes);
        self.fuel_reserve_min = changed.clamp(least, most);
    }

    /// Whether airspaces far from the aircraft's altitude are drawn faintly: the setting
    /// has no meaning on a map for flight by instruments.
    #[must_use]
    pub fn sorts_airspace_by_altitude(&self) -> bool {
        self.airspaces.by_altitude && self.map_type == MapType::Vfr
    }
}

impl Default for MapSetup {
    fn default() -> Self {
        Self {
            orientation: MapOrientation::NorthUp,
            north_up_above_nm: None,
            north_up_on_ground: false,
            auto_zoom: false,
            detail: DetailLevel::Normal,
            compass_arc: true,
            plan_info: false,
            map_type: MapType::Vfr,
            fuel_range: true,
            fuel_reserve_min: 45,
            glide_ring: false,
            altitude_arc: true,
            track_vector_s: Some(60),
            track_log: true,
            best_airport_line: false,
            layers: MapLayers::default(),
            airports: AirportFeatures::default(),
            navaids: NavaidFeatures::default(),
            airspaces: AirspaceFeatures::default(),
            traffic: TrafficOnMap::default(),
            weather: WeatherOnMap::default(),
        }
    }
}
