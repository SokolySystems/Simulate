//! Canonical global airport integration from `Flightbag`, extended with
//! `sim-scenery`'s built-in OpenStreetMap diagrams, portrayal GeoJSON, and
//! simulator coordinate helpers.

pub(crate) mod portrayal;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use flightbag::{AirportSurfaceGraph, VerticalDatum};
use sim_geo::Geodetic;
use world_core::GeodeticPosition;

pub(crate) use flightbag::airport::geometry::{bearing_and_distance, offset_deg};
pub use flightbag::{
    AerodromeTier, AirportDatabase, AirportFrequency, AirportIds, AirportIdx, AirportRecord,
    CELL_DEG, CompactCode, FrequencyRole, LAT_CELLS, LON_CELLS, LandingRunwayGeometry,
    RunwayEndRecord, RunwayRecord, RunwaySurfaceKind, facility_code_of, globe_visible_radius_deg,
    magnetic_heading_deg,
};

use crate::{AerodromeId, CatalogVerticalDatum, OsmAerodromeDiagram, RunwayStrip, SceneryError};

impl From<CatalogVerticalDatum> for VerticalDatum {
    fn from(value: CatalogVerticalDatum) -> Self {
        match value {
            CatalogVerticalDatum::OrthometricMslEgm96 => Self::OrthometricMslEgm96,
            CatalogVerticalDatum::EllipsoidWgs84 => Self::EllipsoidWgs84,
        }
    }
}

impl From<VerticalDatum> for CatalogVerticalDatum {
    fn from(value: VerticalDatum) -> Self {
        match value {
            VerticalDatum::OrthometricMslEgm96 => Self::OrthometricMslEgm96,
            VerticalDatum::EllipsoidWgs84 => Self::EllipsoidWgs84,
        }
    }
}

/// Converts a `world-core` [`GeodeticPosition`] to [`sim_geo::Geodetic`].
#[must_use]
pub fn position_to_geodetic(pos: GeodeticPosition) -> Geodetic {
    Geodetic::from_degrees(
        pos.latitude_deg,
        pos.longitude_deg,
        pos.ellipsoidal_height_m,
    )
}

/// Process-wide built-in global `SIMAPT01` airport database (`SIMULATE_AIRPORT_PACK` ->
/// `FLIGHTBAG_AIRPORT_PACK` -> embedded `flightbag-airports` pack).
#[must_use]
pub fn builtin_airport_database() -> &'static Arc<AirportDatabase> {
    static BUILTIN: OnceLock<Arc<AirportDatabase>> = OnceLock::new();
    BUILTIN.get_or_init(|| flightbag_airports::load_from_env_or_builtin("SIMULATE_AIRPORT_PACK"))
}

/// Decodes the embedded global airport database afresh.
pub fn decode_builtin_airport_database() -> Result<AirportDatabase, SceneryError> {
    flightbag_airports::decode_builtin().map_err(|err| SceneryError::InvalidCatalog {
        detail: err.to_string(),
    })
}

/// Reads and indexes an external `SIMAPT01` pack file from disk.
pub fn airport_database_from_pack_file(path: &Path) -> Result<AirportDatabase, SceneryError> {
    flightbag_airports::from_pack_file(path).map_err(|err| SceneryError::Read {
        path: path.display().to_string(),
        detail: err.to_string(),
    })
}

/// Simulator scenery extensions for [`RunwayEndRecord`].
pub trait RunwayEndSceneryExt {
    /// Surveyed runway end at its WGS84 ellipsoidal height in `datum`.
    fn threshold_geodetic(&self, datum: CatalogVerticalDatum) -> Geodetic;
}

impl RunwayEndSceneryExt for RunwayEndRecord {
    fn threshold_geodetic(&self, datum: CatalogVerticalDatum) -> Geodetic {
        position_to_geodetic(self.threshold_position(datum.into()))
    }
}

/// Simulator scenery and OpenStreetMap integration extensions for [`AirportRecord`].
pub trait AirportSceneryExt {
    /// The built-in OpenStreetMap aerodrome this airport is, if any.
    fn osm_aerodrome(&self) -> Option<AerodromeId>;

    /// The built-in OpenStreetMap diagram of this airport, if it is one.
    fn osm_diagram(&self) -> Option<OsmAerodromeDiagram>;

    /// Aerodrome reference point at field elevation in `datum`.
    fn arp_geodetic(&self, datum: CatalogVerticalDatum) -> Geodetic;

    /// Control-tower or airfield camera viewpoint in `datum`, preferring mapped
    /// OpenStreetMap towers when available.
    fn tower_viewpoint(&self, datum: CatalogVerticalDatum) -> Geodetic;

    /// `Flightbag` surface graph in `datum`, merging OpenStreetMap taxiways,
    /// hold-shorts, and parking stands when available.
    fn to_flightbag_graph(&self, datum: CatalogVerticalDatum) -> AirportSurfaceGraph;

    /// GeoJSON `FeatureCollection` portrayal of the airport surface.
    fn to_surface_geojson(&self) -> String;

    /// Runway strips for `AuthoritativeWorldSurface::set_extra_runways` in `datum`.
    fn runway_strips(&self, datum: CatalogVerticalDatum) -> Vec<RunwayStrip>;
}

impl AirportSceneryExt for AirportRecord {
    fn osm_aerodrome(&self) -> Option<AerodromeId> {
        AerodromeId::ALL
            .into_iter()
            .find(|id| self.ids.codes().any(|code| code.as_str() == id.code()))
    }

    fn osm_diagram(&self) -> Option<OsmAerodromeDiagram> {
        OsmAerodromeDiagram::builtin(self.osm_aerodrome()?).ok()
    }

    fn arp_geodetic(&self, datum: CatalogVerticalDatum) -> Geodetic {
        position_to_geodetic(self.arp_position(datum.into()))
    }

    fn tower_viewpoint(&self, datum: CatalogVerticalDatum) -> Geodetic {
        if let Some(diagram) = self.osm_diagram() {
            return diagram.tower_viewpoint_for_datum(datum);
        }
        position_to_geodetic(self.field_tower_viewpoint(datum.into()))
    }

    fn to_flightbag_graph(&self, datum: CatalogVerticalDatum) -> AirportSurfaceGraph {
        let base = self.to_surface_graph(datum.into());
        match self.osm_diagram() {
            Some(diagram) => AirportSurfaceGraph {
                reference_point: base.reference_point,
                runway_ends: base.runway_ends,
                ..diagram.to_flightbag_graph_for_datum(datum)
            },
            None => base,
        }
    }

    fn to_surface_geojson(&self) -> String {
        portrayal::airport_surface_geojson(self)
    }

    fn runway_strips(&self, _datum: CatalogVerticalDatum) -> Vec<RunwayStrip> {
        crate::runway_datum::strips::airport_runway_strips(self)
    }
}
