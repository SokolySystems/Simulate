//! Georeferenced instrument approach plates for the EFB map and future XR 3D cockpit overlays:
//! published charts placed by their Flightbag (e.g. FAA d-TPP) or external georeferenced bounds.

use std::sync::Arc;

use crate::MapAdapterError;

/// Georeferenced instrument approach plate raster overlay.
///
/// Carries its geographic corners `[lon_deg, lat_deg]` (`[NW, NE, SE, SW]`), optional
/// `elevation_datum_m` for 3D cockpit/terrain draping, and provenance `source_label`.
#[derive(Clone, Debug)]
pub struct ApproachPlateOverlay {
    /// Stable chart identifier (`kewr-ils-22l`).
    pub chart_id: String,
    /// Human-readable procedure title (`ILS OR LOC RWY 22L`).
    pub title: String,
    /// Origin catalog or provider label (`"Flightbag d-TPP"`, `"Custom"`, etc.).
    pub source_label: String,
    /// Four geographic corners `[lon_deg, lat_deg]` ordered `[NW, NE, SE, SW]`.
    pub corners_lon_lat: [[f64; 2]; 4],
    /// Optional vertical datum (metres MSL/ellipsoid) for future 3D XR cockpit projection.
    pub elevation_datum_m: Option<f64>,
    /// Encoded RGBA PNG image bytes.
    pub png_bytes: Arc<[u8]>,
}

impl ApproachPlateOverlay {
    /// A published chart placed by its Flightbag footprint, north-up over its bounds.
    #[must_use]
    pub fn from_flightbag_georef(chart: &flightbag::GeorefChartRef, png_bytes: Arc<[u8]>) -> Self {
        let b = &chart.bounds;
        Self {
            chart_id: chart.chart_id.clone(),
            title: chart.title.clone(),
            source_label: "Flightbag d-TPP".to_owned(),
            corners_lon_lat: [
                [b.west_lon_deg, b.north_lat_deg],
                [b.east_lon_deg, b.north_lat_deg],
                [b.east_lon_deg, b.south_lat_deg],
                [b.west_lon_deg, b.south_lat_deg],
            ],
            elevation_datum_m: None,
            png_bytes,
        }
    }

    /// Constructs a georeferenced plate overlay from arbitrary verified `[NW, NE, SE, SW]` corners.
    ///
    /// # Errors
    ///
    /// Returns [`MapAdapterError::ChartRaster`] when corners are non-finite, out of WGS-84 range,
    /// or `png_bytes` is empty.
    pub fn from_georef_corners(
        chart_id: impl Into<String>,
        title: impl Into<String>,
        source_label: impl Into<String>,
        corners_lon_lat: [[f64; 2]; 4],
        elevation_datum_m: Option<f64>,
        png_bytes: Arc<[u8]>,
    ) -> Result<Self, MapAdapterError> {
        let chart_id = chart_id.into();
        for [lon, lat] in corners_lon_lat {
            if !lon.is_finite()
                || !lat.is_finite()
                || !(-180.0..=180.0).contains(&lon)
                || !(-90.0..=90.0).contains(&lat)
            {
                return Err(MapAdapterError::ChartRaster {
                    chart_id,
                    detail: "georeferenced plate corner out of WGS-84 bounds".to_owned(),
                });
            }
        }
        if png_bytes.is_empty() {
            return Err(MapAdapterError::ChartRaster {
                chart_id,
                detail: "georeferenced plate image bytes are empty".to_owned(),
            });
        }
        Ok(Self {
            chart_id,
            title: title.into(),
            source_label: source_label.into(),
            corners_lon_lat,
            elevation_datum_m: elevation_datum_m.filter(|v| v.is_finite()),
            png_bytes,
        })
    }
}
