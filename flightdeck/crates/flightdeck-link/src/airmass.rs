//! Unified Airmass weather coordinator (`airmass-core` + `airmass-awc` + `airmass-geojson`),
//! fusing AWC live feeds, Leidos Briefing weather, and future FIS-B 978 UAT records under one
//! deterministic single-writer store shared with 2D map overlays and vertical route profiles.

use std::collections::BTreeMap;

use airmass_awc::{
    AwcAirmet, AwcMetar, AwcSigmet, airmet_to_ingress, metar_to_ingress, parse_airmets_json,
    parse_metars_json, parse_sigmets_json, parse_tafs_json, sigmet_to_ingress, taf_to_ingress,
};
use airmass_core::{
    EvaluationTime, MonotonicTime, ProducerInstanceId, SourceEpoch, SourceId, SourcePriority,
    StoreConfig, UtcTime, WeatherSnapshotHandle, WeatherStationId, WeatherStore,
};
use airmass_geojson::{
    FeatureDelta, Wgs84Position, encode_feature_delta, map_snapshot_transition,
};

use crate::error::FlightDeckError;

const SOURCE_FISB_ID: &str = "fisb-uat";
const SOURCE_AWC_ID: &str = "awc-live";
const SOURCE_BRIEFING_ID: &str = "leidos-briefing";

/// Concise source & freshness telemetry for the `Weather (Airmass)` layer row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AirmassSummary {
    /// Number of active weather products held by `WeatherStore`.
    pub product_count: u32,
    /// Number of decoded station METAR/TAF text reports.
    pub station_report_count: u32,
    /// Number of decoded AIRMET/SIGMET advisories.
    pub advisory_count: u32,
    /// Most recent ingestion Unix timestamp (seconds), when available.
    pub last_updated_utc_s: i64,
    /// Active primary source tag (`FIS-B`, `AWC`, `Briefing`, or `Planned`).
    pub primary_source: String,
}

/// Single-writer EFB meteorological coordinator backed by `airmass_core::WeatherStore`.
pub struct AirmassCoordinator {
    store: Option<WeatherStore>,
    station_positions: BTreeMap<String, Wgs84Position>,
    awc_epoch: SourceEpoch,
    briefing_epoch: SourceEpoch,
    last_updated_utc_s: i64,
    has_awc_live: bool,
    has_briefing: bool,
}

impl Default for AirmassCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl AirmassCoordinator {
    /// Creates an empty Airmass coordinator with deterministic source priorities
    /// (`FIS-B` < `AWC live` < `Leidos Briefing`).
    #[must_use]
    pub fn new() -> Self {
        let config = StoreConfig {
            max_products: 2_048,
            max_sources_per_product: 4,
            max_payload_bytes: 262_144,
            source_priorities: vec![
                SourcePriority::new(SourceId::new(SOURCE_FISB_ID), 0),
                SourcePriority::new(SourceId::new(SOURCE_AWC_ID), 1),
                SourcePriority::new(SourceId::new(SOURCE_BRIEFING_ID), 2),
            ],
        };
        let store = WeatherStore::new(config, ProducerInstanceId::new(1)).ok();
        Self {
            store,
            station_positions: BTreeMap::new(),
            awc_epoch: SourceEpoch::new(1),
            briefing_epoch: SourceEpoch::new(1),
            last_updated_utc_s: 0,
            has_awc_live: false,
            has_briefing: false,
        }
    }

    /// Registers a known station coordinate (from NASR or payload metadata) for map features.
    pub fn upsert_station_position(&mut self, ident: &str, lat_deg: f64, lon_deg: f64) {
        if let Some(pos) = Wgs84Position::new(lat_deg, lon_deg) {
            self.station_positions
                .insert(ident.trim().to_ascii_uppercase(), pos);
        }
    }

    /// Ingests an AWC METAR JSON array (`https://aviationweather.gov/api/data/metar?format=json`).
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Airmass`] when JSON decoding fails.
    pub fn ingest_awc_metars_json(
        &mut self,
        data: &[u8],
        now_utc_s: i64,
        now_ms: u64,
    ) -> Result<u32, FlightDeckError> {
        let metars = parse_metars_json(data).map_err(|e| FlightDeckError::Airmass {
            reason: format!("AWC METAR JSON: {e}"),
        })?;
        self.ingest_awc_metar_slice(&metars, SOURCE_AWC_ID, now_utc_s, now_ms)
    }

    /// Ingests an AWC TAF JSON array (`https://aviationweather.gov/api/data/taf?format=json`).
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Airmass`] when JSON decoding fails.
    pub fn ingest_awc_tafs_json(
        &mut self,
        data: &[u8],
        now_utc_s: i64,
        now_ms: u64,
    ) -> Result<u32, FlightDeckError> {
        let tafs = parse_tafs_json(data).map_err(|e| FlightDeckError::Airmass {
            reason: format!("AWC TAF JSON: {e}"),
        })?;
        let now = eval_time(now_utc_s, now_ms);
        let source = airmass_core::SourceRef::new(SourceId::new(SOURCE_AWC_ID), self.awc_epoch);
        let mut accepted = 0_u32;
        for taf in &tafs {
            self.upsert_station_position(&taf.icao_id, taf.lat, taf.lon);
            if let Ok(ing) = taf_to_ingress(taf, &source, "https-awc", now)
                && self
                    .store
                    .as_mut()
                    .is_some_and(|store| store.accept(ing, now).is_ok())
            {
                accepted = accepted.wrapping_add(1);
                self.has_awc_live = true;
                self.last_updated_utc_s = self.last_updated_utc_s.max(now_utc_s);
            }
        }
        Ok(accepted)
    }

    /// Ingests AWC SIGMET JSON records.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Airmass`] when JSON decoding fails.
    pub fn ingest_awc_sigmets_json(
        &mut self,
        data: &[u8],
        now_utc_s: i64,
        now_ms: u64,
    ) -> Result<u32, FlightDeckError> {
        let rows = parse_sigmets_json(data).map_err(|e| FlightDeckError::Airmass {
            reason: format!("AWC SIGMET JSON: {e}"),
        })?;
        self.ingest_sigmets(&rows, SOURCE_AWC_ID, now_utc_s, now_ms)
    }

    /// Ingests AWC G-AIRMET JSON records.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Airmass`] when JSON decoding fails.
    pub fn ingest_awc_airmets_json(
        &mut self,
        data: &[u8],
        now_utc_s: i64,
        now_ms: u64,
    ) -> Result<u32, FlightDeckError> {
        let rows = parse_airmets_json(data).map_err(|e| FlightDeckError::Airmass {
            reason: format!("AWC G-AIRMET JSON: {e}"),
        })?;
        self.ingest_airmets(&rows, SOURCE_AWC_ID, now_utc_s, now_ms)
    }

    /// Ingests decoded briefing METAR records at `leidos-briefing` fallback priority.
    pub fn ingest_briefing_metars(
        &mut self,
        metars: &[AwcMetar],
        now_utc_s: i64,
        now_ms: u64,
    ) -> u32 {
        let count = self
            .ingest_awc_metar_slice(metars, SOURCE_BRIEFING_ID, now_utc_s, now_ms)
            .unwrap_or(0);
        if count > 0 {
            self.has_briefing = true;
        }
        count
    }

    /// Advances Airmass expiry clocks without ingesting new reports.
    pub fn advance_time(&mut self, now_utc_s: i64, now_ms: u64) {
        if let Some(store) = self.store.as_mut() {
            let _ = store.advance_time(eval_time(now_utc_s, now_ms));
        }
    }

    /// Captures an immutable Airmass snapshot handle for `world-weather` route/profile queries.
    #[must_use]
    pub fn snapshot(&self) -> Option<WeatherSnapshotHandle> {
        self.store.as_ref().map(WeatherStore::capture)
    }

    /// Encodes all active weather products into a unified RFC 7946 GeoJSON FeatureCollection.
    #[must_use]
    pub fn geojson_snapshot(&self) -> String {
        let Some(handle) = self.snapshot() else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned();
        };
        let resolver = |station: &WeatherStationId| {
            self.station_positions
                .get(&station.as_str().to_ascii_uppercase())
                .copied()
        };
        let deltas = map_snapshot_transition(None, handle.envelope(), &resolver);
        let mut features = Vec::new();
        for delta in &deltas {
            if matches!(delta, FeatureDelta::Upsert(_))
                && let Ok(encoded) = encode_feature_delta(delta)
            {
                features.push(encoded);
            }
        }
        format!(
            "{{\"type\":\"FeatureCollection\",\"features\":[{}]}}",
            features.join(",")
        )
    }

    /// Summarizes current active Airmass products and provenance.
    #[must_use]
    pub fn summary(&self) -> AirmassSummary {
        let Some(handle) = self.snapshot() else {
            return AirmassSummary {
                primary_source: "Planned".to_owned(),
                ..AirmassSummary::default()
            };
        };
        let products = handle.envelope().snapshot().products();
        let mut station_report_count = 0_u32;
        let mut advisory_count = 0_u32;
        for prod in products {
            if let Some(avail) = prod.state().available()
                && let Some(val) = avail.typed_value().as_present()
            {
                if let Some(rpts) = val.value.text_reports() {
                    station_report_count = station_report_count.wrapping_add(rpts.len() as u32);
                }
                if let Some(advs) = val.value.advisories() {
                    advisory_count = advisory_count.wrapping_add(advs.len() as u32);
                }
            }
        }
        let primary_source = if self.has_awc_live {
            "AWC"
        } else if self.has_briefing {
            "Briefing"
        } else {
            "Planned"
        };
        AirmassSummary {
            product_count: products.len() as u32,
            station_report_count,
            advisory_count,
            last_updated_utc_s: self.last_updated_utc_s,
            primary_source: primary_source.to_owned(),
        }
    }

    fn ingest_awc_metar_slice(
        &mut self,
        metars: &[AwcMetar],
        source_id: &str,
        now_utc_s: i64,
        now_ms: u64,
    ) -> Result<u32, FlightDeckError> {
        let now = eval_time(now_utc_s, now_ms);
        let epoch = if source_id == SOURCE_BRIEFING_ID {
            self.briefing_epoch
        } else {
            self.awc_epoch
        };
        let source = airmass_core::SourceRef::new(SourceId::new(source_id), epoch);
        let mut accepted = 0_u32;
        for metar in metars {
            self.upsert_station_position(&metar.icao_id, metar.lat, metar.lon);
            if let Ok(ing) = metar_to_ingress(metar, &source, source_id, now)
                && self
                    .store
                    .as_mut()
                    .is_some_and(|store| store.accept(ing, now).is_ok())
            {
                accepted = accepted.wrapping_add(1);
                if source_id == SOURCE_AWC_ID {
                    self.has_awc_live = true;
                }
                self.last_updated_utc_s = self.last_updated_utc_s.max(now_utc_s);
            }
        }
        Ok(accepted)
    }

    fn ingest_sigmets(
        &mut self,
        rows: &[AwcSigmet],
        source_id: &str,
        now_utc_s: i64,
        now_ms: u64,
    ) -> Result<u32, FlightDeckError> {
        let Some(store) = self.store.as_mut() else {
            return Ok(0);
        };
        let now = eval_time(now_utc_s, now_ms);
        let source = airmass_core::SourceRef::new(SourceId::new(source_id), self.awc_epoch);
        let mut accepted = 0_u32;
        for row in rows {
            if let Ok(ing) = sigmet_to_ingress(row, &source, "https-awc", now)
                && store.accept(ing, now).is_ok()
            {
                accepted = accepted.wrapping_add(1);
                self.has_awc_live = true;
                self.last_updated_utc_s = self.last_updated_utc_s.max(now_utc_s);
            }
        }
        Ok(accepted)
    }

    fn ingest_airmets(
        &mut self,
        rows: &[AwcAirmet],
        source_id: &str,
        now_utc_s: i64,
        now_ms: u64,
    ) -> Result<u32, FlightDeckError> {
        let Some(store) = self.store.as_mut() else {
            return Ok(0);
        };
        let now = eval_time(now_utc_s, now_ms);
        let source = airmass_core::SourceRef::new(SourceId::new(source_id), self.awc_epoch);
        let mut accepted = 0_u32;
        for row in rows {
            if let Ok(ing) = airmet_to_ingress(row, &source, "https-awc", now)
                && store.accept(ing, now).is_ok()
            {
                accepted = accepted.wrapping_add(1);
                self.has_awc_live = true;
                self.last_updated_utc_s = self.last_updated_utc_s.max(now_utc_s);
            }
        }
        Ok(accepted)
    }
}

fn eval_time(now_utc_s: i64, now_ms: u64) -> EvaluationTime {
    EvaluationTime::new(
        UtcTime::from_unix_millis(now_utc_s.saturating_mul(1_000)),
        MonotonicTime::from_micros(now_ms.saturating_mul(1_000)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW_S: i64 = 1_765_000_000;
    const NOW_MS: u64 = 5_000;

    #[test]
    fn awc_and_briefing_fuse_into_geojson_snapshot() {
        let mut coord = AirmassCoordinator::new();
        let metar_json = br#"[{
            "icaoId": "KEWR",
            "obsTime": 1764999600,
            "lat": 40.6925,
            "lon": -74.1687,
            "temp": 14.0,
            "dewp": 6.0,
            "wdir": 270,
            "wspd": 12,
            "visib": "10+",
            "fltCat": "VFR",
            "rawOb": "KEWR 061051Z 27012KT 10SM FEW040 14/06 A3012"
        }]"#;
        let count = coord.ingest_awc_metars_json(metar_json, NOW_S, NOW_MS);
        assert_eq!(count.ok(), Some(1));

        let fallback = parse_metars_json(
            br#"[{"icaoId":"KEWR","obsTime":1764999600,"lat":40.6925,"lon":-74.1687,"fltCat":"IFR","rawOb":"KEWR OLD"}]"#,
        )
        .unwrap_or_default();
        let _ = coord.ingest_briefing_metars(&fallback, NOW_S, NOW_MS + 100);

        let sum = coord.summary();
        assert_eq!(sum.primary_source, "AWC");
        assert!(sum.station_report_count >= 1);

        let geojson: serde_json::Value =
            serde_json::from_str(&coord.geojson_snapshot()).unwrap_or_default();
        assert_eq!(geojson["type"], "FeatureCollection");
        let features = geojson["features"].as_array().map_or(0, Vec::len);
        assert_eq!(features, 1);
        assert_eq!(geojson["features"][0]["type"], "Feature");
        assert_eq!(geojson["features"][0]["properties"]["flight_category"], "vfr");
    }
}
