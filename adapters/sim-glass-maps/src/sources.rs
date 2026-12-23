//! Where the maps' ground comes from, and how often they are drawn.

use std::time::Duration;

use sim_maplibre::SceneryEndpoints;

use crate::Charts;

/// Letter shapes of the town names.
const GLYPHS_URL: &str = "https://tiles.openfreemap.org/fonts/{fontstack}/{range}.pbf";

/// The tile servers and archives the maps draw from. The engine fetches through the loader its runtime
/// was built with, so a catalogue in memory or a cache on disk answers for them offline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapSources {
    /// Terrain heights, and the vector tiles of water, roads, borders, towns and airports.
    pub endpoints: SceneryEndpoints,
    /// Address of the letter shapes names are drawn with, with `{fontstack}` and `{range}`;
    /// without one no names are drawn.
    pub glyphs: Option<String>,
    /// The published charts at hand.
    pub charts: Charts,
}

impl MapSources {
    /// The public tile servers.
    #[must_use]
    pub fn real_world() -> Self {
        Self {
            endpoints: SceneryEndpoints::real_world(),
            glyphs: Some(GLYPHS_URL.to_owned()),
            charts: Charts::default(),
        }
    }

    /// Terrain alone, from the catalogue the runtime's loader holds in memory.
    #[must_use]
    pub fn catalog(dem_maxzoom: u8) -> Self {
        Self {
            endpoints: SceneryEndpoints::catalog(dem_maxzoom, 0),
            glyphs: None,
            charts: Charts::default(),
        }
    }

    /// The same sources, with the published `charts`.
    #[must_use]
    pub fn with_charts(mut self, charts: Charts) -> Self {
        self.charts = charts;
        self
    }
}

/// How often the maps are drawn, and for how long they are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacing {
    /// Shortest time between two drawings of a map or chart from above. Its symbols move with every
    /// frame of the unit, so a long one lets them slide on a turning map.
    pub top_down: Duration,
    /// Shortest time between two drawings of the terrain ahead, for the same reason short.
    pub conformal: Duration,
    /// Time one [`crate::GlassMaps::draw`] may take before the maps left over keep their
    /// last picture and go first the next time. One map is always drawn.
    pub budget: Duration,
    /// How long a map no frame asks for keeps its tiles, so that turning a page and back
    /// shows it at once.
    pub keep: Duration,
}

impl Default for Pacing {
    fn default() -> Self {
        Self {
            top_down: Duration::ZERO,
            conformal: Duration::ZERO,
            budget: Duration::from_millis(8),
            keep: Duration::from_secs(30),
        }
    }
}
