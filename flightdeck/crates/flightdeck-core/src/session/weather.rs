//! Multi-source `Airmass` weather aggregation (`Internet AWC` + `FIS-B` UAT 978 +
//! `Leidos` preflight) and stage-aware GeoJSON queries on [`super::FlightDeckSession`].

use super::FlightDeckSession;
use crate::weather::{FlightStage, WeatherRenderParams};
use flightdeck_link::telemetry::FEET_TO_METRES;

impl FlightDeckSession {
    /// Ingests Internet AviationWeather.gov (`AWC`) METAR/AIRSIGMET JSON into `Airmass` at
    /// `(now_utc_ms, now_mono_ms)`.
    pub fn ingest_internet_weather_json(
        &mut self,
        json_str: &str,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> u32 {
        if !self.planet.is_earth_wgs84() {
            return 0;
        }
        self.last_utc_ms = now_utc_ms.max(self.last_utc_ms);
        self.weather
            .ingest_internet_awc_json(json_str, now_utc_ms, now_mono_ms)
    }

    /// Seeds `Airmass` with preflight Leidos NGB weather items (`{"metars":[...],"advisories":[...]}`).
    pub fn ingest_leidos_weather_json(
        &mut self,
        json_str: &str,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> u32 {
        if !self.planet.is_earth_wgs84() {
            return 0;
        }
        self.last_utc_ms = now_utc_ms.max(self.last_utc_ms);
        self.weather
            .ingest_leidos_weather_json(json_str, now_utc_ms, now_mono_ms)
    }

    /// Advances the `Airmass` store clock so expired weather reports/advisories drop cleanly.
    pub fn advance_weather(&mut self, now_utc_ms: i64, now_mono_ms: u64) {
        self.last_utc_ms = now_utc_ms.max(self.last_utc_ms);
        self.weather.advance_time(now_utc_ms, now_mono_ms);
    }

    /// Current monotonic `Airmass` weather snapshot revision.
    #[must_use]
    pub fn weather_snapshot_revision(&self) -> u64 {
        self.weather.snapshot_revision()
    }

    /// Compact JSON weather aggregator status (`snapshot_revision`, counts per source).
    #[must_use]
    pub fn weather_status_json(&self) -> String {
        self.weather.status_json()
    }

    /// Emits stage- and altitude-aware GeoJSON for `Airmass` weather advisories.
    #[must_use]
    pub fn weather_advisories_geojson(
        &self,
        stage_code: u8,
        zoom: f64,
        has_pinned_plate: bool,
        all_altitudes: bool,
        now_utc_ms: i64,
    ) -> String {
        if !self.planet.is_earth_wgs84() {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned();
        }
        let params = self.build_weather_params(
            stage_code,
            zoom,
            has_pinned_plate,
            all_altitudes,
            now_utc_ms,
        );
        self.weather.advisories_geojson(params)
    }

    /// Emits stage-aware GeoJSON for `Airmass` station weather (`METAR` rings + `PIREP` diamonds).
    #[must_use]
    pub fn weather_stations_geojson(
        &self,
        stage_code: u8,
        zoom: f64,
        has_pinned_plate: bool,
        all_altitudes: bool,
        now_utc_ms: i64,
    ) -> String {
        if !self.planet.is_earth_wgs84() {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned();
        }
        let params = self.build_weather_params(
            stage_code,
            zoom,
            has_pinned_plate,
            all_altitudes,
            now_utc_ms,
        );
        self.weather.stations_geojson(&self.navdata, params)
    }

    pub(super) fn effective_weather_utc_ms(&self) -> i64 {
        self.last_utc_ms
    }

    fn build_weather_params(
        &self,
        stage_code: u8,
        zoom: f64,
        has_pinned_plate: bool,
        all_altitudes: bool,
        now_utc_ms: i64,
    ) -> WeatherRenderParams {
        let own = self.last_fused_ownship.as_ref().unwrap_or(&self.ownship);
        let msl_ft = own.best_altitude_m().map(|m| m / FEET_TO_METRES);
        WeatherRenderParams {
            stage: FlightStage::from_code(stage_code),
            ownship_msl_ft: msl_ft,
            ownship_pressure_ft: own.pressure_altitude_ft.or(msl_ft),
            ownship_agl_ft: None,
            now_utc_ms: if now_utc_ms > 0 {
                now_utc_ms
            } else {
                self.last_utc_ms
            },
            zoom,
            has_pinned_plate,
            all_altitudes,
            altitude_buffer_ft: 4_000.0,
        }
    }
}
