//! Cycle-gated aeronautical navdata queries, viewport decluttering, and tap-to-inspect methods
//! for [`super::FlightDeckSession`].

use super::FlightDeckSession;
use flightdeck_map::navdata::symbology::AeroChartStyle;
use flightdeck_map::navdata::{
    AeroViewportQuery, MapStylePresetId, NavdataCycleWindow, ResolvedMapStyleConfig,
};

impl FlightDeckSession {
    /// Installs and parses a `SIMWPT01`/`SIMWPT02` binary buffer under strict UTC AIRAC cycle bounds.
    pub fn load_navdata_simwpt(&mut self, bytes: &[u8], cycle: NavdataCycleWindow) -> bool {
        self.navdata.load_simwpt(bytes, cycle)
    }

    /// Supplements a loaded `SIMWPT01` navdata index with structured `SIMWPT02` airport flags.
    pub fn supplement_navdata_simwpt_v2(&mut self, bytes: &[u8]) -> usize {
        self.navdata.supplement_simwpt_v2(bytes)
    }

    /// Clears any installed Earth navdata index so viewport/search fail closed.
    pub fn clear_navdata(&mut self) {
        self.navdata.clear();
    }

    /// Overrides the UTC wall clock used to enforce AIRAC cycle validity (`None` resets to system UTC).
    pub const fn set_navdata_clock(&mut self, utc_s: Option<f64>) {
        self.navdata.set_clock_override(utc_s);
    }

    /// Returns whether the installed navdata index is currently valid at `now_utc_s`.
    #[must_use]
    pub fn is_navdata_valid_at(&self, now_utc_s: f64) -> bool {
        self.navdata.is_valid_at(now_utc_s)
    }

    /// Generates a zoom-decluttered MapLibre GeoJSON `FeatureCollection` of airports, navaids,
    /// fixes, or planetary sites (`empty` if Earth navdata is unloaded or expired).
    #[must_use]
    pub fn aero_points_geojson(
        &self,
        bbox: (f64, f64, f64, f64),
        zoom: f64,
        category_mask: u32,
        chart_style_code: u8,
        opaque_paper_chart: bool,
        now_utc_s: f64,
    ) -> String {
        let chart_style = AeroChartStyle::from_code(chart_style_code);
        let preset = MapStylePresetId::from_name(&self.layers.style_preset)
            .unwrap_or_else(|| MapStylePresetId::from_chart_style(chart_style));
        let resolved = ResolvedMapStyleConfig::resolve(preset, &self.layers.style_overrides);
        self.navdata.viewport_geojson(
            &self.planet,
            AeroViewportQuery {
                bbox,
                zoom,
                category_mask,
                chart_style,
                opaque_paper_chart,
                now_utc_s,
                navdata_filter: Some(resolved.navdata),
            },
        )
    }

    /// Picks the nearest visible nav point within `max_radius_m` of `(lat_deg, lon_deg)`.
    #[must_use]
    pub fn pick_nav_point_json(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        max_radius_m: f64,
        zoom: f64,
        category_mask: u32,
        now_utc_s: f64,
    ) -> Option<String> {
        self.navdata.pick_nearest_json(
            &self.planet,
            (lat_deg, lon_deg),
            max_radius_m,
            zoom,
            category_mask,
            now_utc_s,
        )
    }

    /// Searches `SIMWPT01`/`SIMWPT02` or planetary landmarks by identifier prefix (empty `"[]"` when expired).
    #[must_use]
    pub fn search_nav_points_json(
        &self,
        query: &str,
        near: Option<(f64, f64)>,
        limit: usize,
        now_utc_s: f64,
    ) -> String {
        self.navdata
            .search_json(&self.planet, query, near, limit, now_utc_s)
    }

    /// Searches nav points with active map viewport bias, multi-format coords, PBD, and names.
    #[must_use]
    pub fn search_nav_points_with_viewport_json(
        &self,
        query: &str,
        near: Option<(f64, f64)>,
        viewport_bbox: Option<(f64, f64, f64, f64)>,
        limit: usize,
        now_utc_s: f64,
    ) -> String {
        self.navdata.search_json_with_viewport(
            &self.planet,
            query,
            near,
            viewport_bbox,
            limit,
            now_utc_s,
        )
    }

    /// Opens or clears the offline `airspace.pmtiles` inspector archive backing point and catalog queries.
    #[must_use]
    pub fn set_airspace_pmtiles_path(&self, path: Option<&str>) -> bool {
        let Ok(mut guard) = self.airspace_index.lock() else {
            return false;
        };
        let clean = path.map(str::trim).filter(|s| !s.is_empty());
        let Some(p) = clean else {
            *guard = None;
            return true;
        };
        if guard
            .as_ref()
            .is_some_and(|idx| idx.path() == std::path::Path::new(p))
        {
            return true;
        }
        match flightdeck_map::airspace::query::AirspacePmTilesIndex::open(std::path::Path::new(p)) {
            Ok(idx) => {
                *guard = Some(idx);
                true
            }
            Err(_) => {
                *guard = None;
                false
            }
        }
    }

    /// Returns JSON array of all airspaces enclosing `(lat_deg, lon_deg)`, low-to-high with frequencies.
    #[must_use]
    pub fn airspaces_at_point_json(&self, lat_deg: f64, lon_deg: f64) -> String {
        let Ok(mut guard) = self.airspace_index.lock() else {
            return String::from("[]");
        };
        let Some(ref mut idx) = *guard else {
            return String::from("[]");
        };
        let hits = idx.airspaces_at_point(lat_deg, lon_deg, self.navdata.comms());
        serde_json::to_string(&hits).unwrap_or_else(|_| String::from("[]"))
    }

    /// Searches offline `airspace.pmtiles` volumes by identifier or name (`"[]"` when closed).
    #[must_use]
    pub fn search_airspaces_json(
        &self,
        query: &str,
        near: Option<(f64, f64)>,
        limit: usize,
    ) -> String {
        let Ok(mut guard) = self.airspace_index.lock() else {
            return String::from("[]");
        };
        let Some(ref mut idx) = *guard else {
            return String::from("[]");
        };
        let hits = idx.search_airspaces(query, near, self.navdata.comms(), limit);
        serde_json::to_string(&hits).unwrap_or_else(|_| String::from("[]"))
    }
}
