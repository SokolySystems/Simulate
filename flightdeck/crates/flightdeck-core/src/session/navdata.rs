//! Cycle-gated aeronautical navdata queries, viewport decluttering, and tap-to-inspect methods
//! for [`super::FlightDeckSession`].

use super::FlightDeckSession;
use flightdeck_map::navdata::symbology::AeroChartStyle;
use flightdeck_map::navdata::{AeroViewportQuery, NavdataCycleWindow};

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
        self.navdata.viewport_geojson(
            &self.planet,
            AeroViewportQuery {
                bbox,
                zoom,
                category_mask,
                chart_style: AeroChartStyle::from_code(chart_style_code),
                opaque_paper_chart,
                now_utc_s,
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
}
