//! Layer configuration, Airmass weather ingestion/snapshot, FlightStore persistence,
//! viewport sync, and vertical weather profile queries on [`super::FlightDeckSession`].

use super::FlightDeckSession;
use crate::flight::{FlightRecord, FlightStore};
use crate::layers::LayerConfiguration;
use crate::profile::evaluate_profile_slice;
use flightdeck_link::error::FlightDeckError;
use flightdeck_link::traffic::{RunwayEnvelope, TrafficContext};
use flightdeck_map::terrain::runways::ApproachRunwaySelection;

impl FlightDeckSession {
    /// Serializes the active [`LayerConfiguration`] as compact JSON.
    #[must_use]
    pub fn layer_config_json(&self) -> String {
        self.layers.to_json()
    }

    /// Replaces the active [`LayerConfiguration`] from UTF-8 JSON.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Airmass`] when JSON parsing fails.
    pub fn set_layer_config_json(&mut self, json: &str) -> Result<(), FlightDeckError> {
        let parsed = LayerConfiguration::from_json(json).map_err(|e| FlightDeckError::Airmass {
            reason: format!("layer config JSON: {e}"),
        })?;
        self.layers = parsed;
        Ok(())
    }

    /// Updates map viewport fallback anchor and zoom level from the 2D globe controller.
    pub fn set_map_viewport(&mut self, lat_deg: f64, lon_deg: f64, _span_nm: f64, zoom: f32) {
        if lat_deg.is_finite()
            && lon_deg.is_finite()
            && (-90.0..=90.0).contains(&lat_deg)
            && (-180.0..=180.0).contains(&lon_deg)
        {
            let alt = self
                .fallback_earth_anchor
                .map_or(0.0, |(_, _, existing_alt)| existing_alt);
            self.fallback_earth_anchor = Some((lat_deg, lon_deg, alt));
        }
        if zoom.is_finite() && zoom > 0.0 {
            self.map_viewport_zoom = zoom;
        }
    }

    /// Ingests an AviationWeather.gov JSON payload (`"metar"`, `"taf"`, `"sigmet"`, `"airmet"`)
    /// into the session's unified [`flightdeck_link::AirmassCoordinator`].
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Airmass`] on unknown product `kind` or malformed JSON.
    pub fn ingest_awc_json(
        &mut self,
        kind: &str,
        bytes: &[u8],
        now_utc_s: i64,
        now_ms: u64,
    ) -> Result<u32, FlightDeckError> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "metar" => self.airmass.ingest_awc_metars_json(bytes, now_utc_s, now_ms),
            "taf" => self.airmass.ingest_awc_tafs_json(bytes, now_utc_s, now_ms),
            "sigmet" => self.airmass.ingest_awc_sigmets_json(bytes, now_utc_s, now_ms),
            "airmet" => self.airmass.ingest_awc_airmets_json(bytes, now_utc_s, now_ms),
            other => Err(FlightDeckError::Airmass {
                reason: format!("unsupported AWC kind '{other}'"),
            }),
        }
    }

    /// Encodes all active Airmass weather products into an RFC 7946 GeoJSON `FeatureCollection`.
    #[must_use]
    pub fn airmass_geojson(&self) -> String {
        self.airmass.geojson_snapshot()
    }

    /// Serializes [`flightdeck_link::AirmassSummary`] provenance & counts as compact JSON.
    #[must_use]
    pub fn airmass_summary_json(&self) -> String {
        let sum = self.airmass.summary();
        format!(
            "{{\"product_count\":{},\"station_report_count\":{},\"advisory_count\":{},\"last_updated_utc_s\":{},\"primary_source\":\"{}\"}}",
            sum.product_count,
            sum.station_report_count,
            sum.advisory_count,
            sum.last_updated_utc_s,
            sum.primary_source,
        )
    }

    /// Serializes the persistent [`FlightStore`] as compact JSON.
    #[must_use]
    pub fn flight_store_json(&self) -> String {
        self.flights.to_json()
    }

    /// Replaces the entire [`FlightStore`] from serialized JSON, or upserts one [`FlightRecord`].
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Airmass`] when JSON parsing fails.
    pub fn upsert_flight_json(&mut self, json: &str) -> Result<String, FlightDeckError> {
        let record: FlightRecord =
            serde_json::from_str(json).map_err(|e| FlightDeckError::Airmass {
                reason: format!("flight record JSON: {e}"),
            })?;
        self.flights.upsert_flight(record);
        Ok(self.flights.to_json())
    }

    /// Restores a previously saved [`FlightStore`] JSON snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Airmass`] when JSON parsing fails.
    pub fn restore_flight_store_json(&mut self, json: &str) -> Result<(), FlightDeckError> {
        let store = FlightStore::from_json(json).map_err(|e| FlightDeckError::Airmass {
            reason: format!("flight store JSON: {e}"),
        })?;
        self.flights = store;
        Ok(())
    }

    /// Enforces `1:1 Flight ↔ Briefing` binding inside [`FlightStore`].
    pub fn bind_flight_briefing(&mut self, flight_id: &str, briefing_id: &str) -> bool {
        self.flights.bind_briefing(flight_id, briefing_id)
    }

    /// Evaluates along-track vertical weather hazards along the active route via `world-weather`.
    #[must_use]
    pub fn profile_slice_json(&self, cruise_alt_ft: i32, now_utc_s: i64) -> String {
        let coords: Vec<(f64, f64)> = self
            .ownship
            .route
            .waypoints
            .iter()
            .filter(|w| w.has_coords)
            .map(|w| (w.latitude_deg, w.longitude_deg))
            .collect();
        let snap = self.airmass.snapshot();
        let slice = evaluate_profile_slice(&coords, cruise_alt_ft, now_utc_s, snap.as_ref());
        serde_json::to_string(&slice).unwrap_or_else(|_| "{}".to_owned())
    }

    pub(super) fn build_traffic_context(
        &self,
        approach_sel: Option<&ApproachRunwaySelection>,
    ) -> TrafficContext {
        let destination_runway = approach_sel.map(|sel| {
            let landing = &sel.landing;
            RunwayEnvelope {
                ident: format!("{} RWY {}", sel.airport_code, sel.designator),
                threshold_lat_deg: landing.threshold.latitude_deg,
                threshold_lon_deg: landing.threshold.longitude_deg,
                opposite_lat_deg: landing.far_end.latitude_deg,
                opposite_lon_deg: landing.far_end.longitude_deg,
                width_m: landing.width_m,
                elevation_msl_m: landing.threshold_elevation_msl_m,
            }
        });
        TrafficContext {
            filter_mode: self.layers.to_traffic_filter_mode(),
            viewport_zoom: self.map_viewport_zoom,
            vertical_band_ft: 3_500,
            destination_runway,
        }
    }
}
