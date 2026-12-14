//! Multi-source meteorological aggregation over `world::airmass` (`Airmass` [`WeatherStore`])
//! and `world::weather` queries, producing stage- and altitude-aware GeoJSON for 2D/3D maps.

pub mod geojson;
pub mod ingest;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use world::airmass::{
    EvaluationTime, MonotonicTime, ProducerInstanceId, SourceId, SourcePriority, StoreConfig,
    UtcTime, WeatherSnapshotHandle, WeatherStore,
};

/// Flight stage controlling weather portrayal, altitude filtering, and plate decluttering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlightStage {
    /// On the ground, preflight route/area planning.
    #[default]
    PreflightPlanning = 0,
    /// On the ground, taxi or immediate departure (`zoom >= 12` or active panel/GDL-90).
    TaxiDeparture = 1,
    /// Airborne enroute (`ground_speed > 40 kt`).
    EnrouteInflight = 2,
    /// Airborne terminal arrival / approach (`<= 20 NM` from destination or pinned approach plate).
    TerminalApproach = 3,
}

impl FlightStage {
    /// Decodes a compact `u8` stage selector (`0..=3`), defaulting to [`Self::PreflightPlanning`].
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::TaxiDeparture,
            2 => Self::EnrouteInflight,
            3 => Self::TerminalApproach,
            _ => Self::PreflightPlanning,
        }
    }
}

/// Parameters controlling stage- and altitude-aware GeoJSON rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherRenderParams {
    /// Active flight stage.
    pub stage: FlightStage,
    /// Ownship MSL altitude in feet when known.
    pub ownship_msl_ft: Option<f64>,
    /// Ownship pressure altitude in feet when known (used for FL advisories).
    pub ownship_pressure_ft: Option<f64>,
    /// Ownship AGL height in feet when known.
    pub ownship_agl_ft: Option<f64>,
    /// Current evaluation civil UTC timestamp in Unix milliseconds.
    pub now_utc_ms: i64,
    /// Current map zoom level.
    pub zoom: f64,
    /// Whether a georeferenced approach plate or airport diagram is pinned over the map.
    pub has_pinned_plate: bool,
    /// Show advisories at all altitudes even when in flight (`true`) vs emphasize in-band (`false`).
    pub all_altitudes: bool,
    /// Vertical buffer in feet around ownship altitude (`4_000 ft` default).
    pub altitude_buffer_ft: f64,
}

impl Default for WeatherRenderParams {
    fn default() -> Self {
        Self {
            stage: FlightStage::PreflightPlanning,
            ownship_msl_ft: None,
            ownship_pressure_ft: None,
            ownship_agl_ft: None,
            now_utc_ms: 0,
            zoom: 6.0,
            has_pinned_plate: false,
            all_altitudes: false,
            altitude_buffer_ft: 4_000.0,
        }
    }
}

/// Multi-source Airmass weather aggregator owned by `FlightDeckSession`.
#[derive(Debug)]
pub struct WeatherAggregator {
    store: Option<WeatherStore>,
    source_revisions: BTreeMap<String, u64>,
    station_coords: BTreeMap<String, (f64, f64)>,
    last_utc_ms: i64,
    last_mono_micros: u64,
    fisb_reports_accepted: u64,
    awc_reports_accepted: u64,
    leidos_reports_accepted: u64,
    radar_blocks_seen: u64,
}

impl Default for WeatherAggregator {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherAggregator {
    /// Creates a new [`WeatherAggregator`] configured with deterministic source priorities:
    /// `internet_awc` (rank 0) & `fisb_uat978` (rank 0, newest observation wins),
    /// `leidos_briefing` (rank 1, preflight fallback), `replay_sim` (rank 2).
    #[must_use]
    pub fn new() -> Self {
        let cfg = StoreConfig {
            max_products: 2_048,
            max_sources_per_product: 8,
            max_payload_bytes: 262_144,
            source_priorities: vec![
                SourcePriority::new(SourceId::new("internet_awc"), 0),
                SourcePriority::new(SourceId::new("fisb_uat978"), 0),
                SourcePriority::new(SourceId::new("leidos_briefing"), 1),
                SourcePriority::new(SourceId::new("replay_sim"), 2),
            ],
        };
        let store = WeatherStore::new(cfg, ProducerInstanceId::new(1))
            .or_else(|_| WeatherStore::new(StoreConfig::default(), ProducerInstanceId::new(1)))
            .ok();
        Self {
            store,
            source_revisions: BTreeMap::new(),
            station_coords: BTreeMap::new(),
            last_utc_ms: 0,
            last_mono_micros: 0,
            fisb_reports_accepted: 0,
            awc_reports_accepted: 0,
            leidos_reports_accepted: 0,
            radar_blocks_seen: 0,
        }
    }

    /// Captures the current immutable `Airmass` weather snapshot handle.
    #[must_use]
    pub fn snapshot(&self) -> Option<WeatherSnapshotHandle> {
        self.store.as_ref().map(WeatherStore::capture)
    }

    /// Monotonic Airmass snapshot revision (`0` when empty).
    #[must_use]
    pub fn snapshot_revision(&self) -> u64 {
        self.store
            .as_ref()
            .map_or(0, |s| s.capture().snapshot_revision().get())
    }

    /// Advances civil UTC and monotonic clocks so expired products transition out.
    pub fn advance_time(&mut self, now_utc_ms: i64, now_mono_ms: u64) {
        let eval = self.clamp_eval_time(now_utc_ms, now_mono_ms);
        if let Some(store) = self.store.as_mut()
            && store.advance_time(eval).is_err()
        {
            // Clamped monotonic + UTC time cannot regress under normal operation.
        }
    }

    /// Returns a compact JSON telemetry summary of active weather counts and sources.
    #[must_use]
    pub fn status_json(&self) -> String {
        let (rev, available) = self.store.as_ref().map_or((0_u64, 0_usize), |store| {
            let snap = store.capture();
            let avail = snap
                .snapshot()
                .products()
                .iter()
                .filter(|p| p.state().available().is_some())
                .count();
            (snap.snapshot_revision().get(), avail)
        });
        format!(
            "{{\"snapshot_revision\":{},\"available_products\":{},\"fisb_accepted\":{},\"awc_accepted\":{},\"leidos_accepted\":{},\"radar_blocks_seen\":{}}}",
            rev,
            available,
            self.fisb_reports_accepted,
            self.awc_reports_accepted,
            self.leidos_reports_accepted,
            self.radar_blocks_seen
        )
    }

    fn clamp_eval_time(&mut self, now_utc_ms: i64, now_mono_ms: u64) -> EvaluationTime {
        let utc_ms = now_utc_ms.max(self.last_utc_ms);
        let mono_micros = now_mono_ms.saturating_mul(1_000).max(self.last_mono_micros);
        self.last_utc_ms = utc_ms;
        self.last_mono_micros = mono_micros;
        EvaluationTime::new(
            UtcTime::from_unix_millis(utc_ms),
            MonotonicTime::from_micros(mono_micros),
        )
    }

    fn next_source_rev(&mut self, source_id: &str) -> u64 {
        let entry = self
            .source_revisions
            .entry(source_id.to_owned())
            .or_insert(0);
        *entry = entry.wrapping_add(1).max(1);
        *entry
    }
}
