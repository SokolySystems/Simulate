//! The credits the map data asks for.

use sim_maplibre::{AWS_TERRARIUM_DEM_URL_TEMPLATE, OPENFREEMAP_PLANET_TILEJSON_URL};
use sim_navdata::TileSource;

use crate::MapSources;

/// Credit of the vector tiles and of the people who mapped what they hold.
const VECTOR_CREDIT: &str = "OpenFreeMap, OpenMapTiles, OpenStreetMap contributors";

/// Credits of the public servers `sources` names.
pub(crate) fn credits(sources: &MapSources) -> Vec<&'static str> {
    let terrain = (sources.endpoints.dem_tiles == AWS_TERRARIUM_DEM_URL_TEMPLATE)
        .then_some(TileSource::MAPZEN_TERRARIUM.attribution);
    let vectors = (sources.endpoints.vector_tilejson.as_deref()
        == Some(OPENFREEMAP_PLANET_TILEJSON_URL))
    .then_some(VECTOR_CREDIT);
    terrain.into_iter().chain(vectors).collect()
}
