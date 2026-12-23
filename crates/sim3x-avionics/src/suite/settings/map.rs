//! How the moving map is set up.

use serde::{Deserialize, Serialize};

use super::shown::{TrafficOnMap, WeatherOnMap};

/// Which way is up on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MapOrientation {
    /// True north.
    NorthUp,
    /// The ground track.
    #[default]
    TrackUp,
    /// The course of the leg being flown.
    CourseUp,
}

/// What is drawn on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapLayers {
    /// Shaded terrain heights.
    pub topography: bool,
    /// Terrain near the aircraft's altitude in yellow and red.
    pub terrain: bool,
    /// Airports.
    pub airports: bool,
    /// Navaids.
    pub navaids: bool,
    /// Intersections and visual points.
    pub fixes: bool,
    /// Stored waypoints.
    pub user_points: bool,
    /// Airspaces.
    pub airspace: bool,
    /// Low-altitude airways.
    pub airways: bool,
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
            airports: true,
            navaids: true,
            fixes: false,
            user_points: true,
            airspace: true,
            airways: false,
            obstacles: true,
            traffic: true,
            weather: true,
            roads: true,
            cities: true,
        }
    }
}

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
    /// The compass arc is drawn.
    pub compass_arc: bool,
    /// The plan's next points are listed beside the map.
    pub plan_info: bool,
    /// Extended centre lines of the plan's runways are drawn.
    pub runway_extensions: bool,
    /// Length of the vector ahead of the aircraft, seconds of flight.
    pub track_vector_s: Option<u16>,
    /// The arc on which the selected altitude is reached is drawn.
    pub altitude_arc: bool,
    /// The reserve of the fuel range rings, minutes; none hides them.
    pub fuel_reserve_min: Option<u16>,
    /// The glide range ring is drawn.
    pub glide_ring: bool,
    /// The line to the best airport is drawn.
    pub best_airport_line: bool,
    /// The flown track is drawn.
    pub track_log: bool,
    /// The wind arrow is drawn.
    pub wind_arrow: bool,
    /// What is drawn.
    pub layers: MapLayers,
    /// What of the traffic is drawn, while it is.
    pub traffic: TrafficOnMap,
    /// What of the weather is drawn, while it is.
    pub weather: WeatherOnMap,
}

impl Default for MapSetup {
    fn default() -> Self {
        Self {
            orientation: MapOrientation::TrackUp,
            north_up_above_nm: None,
            north_up_on_ground: false,
            auto_zoom: false,
            compass_arc: true,
            plan_info: false,
            runway_extensions: true,
            track_vector_s: Some(60),
            altitude_arc: true,
            fuel_reserve_min: Some(45),
            glide_ring: false,
            best_airport_line: false,
            track_log: true,
            wind_arrow: false,
            layers: MapLayers::default(),
            traffic: TrafficOnMap::default(),
            weather: WeatherOnMap::default(),
        }
    }
}
