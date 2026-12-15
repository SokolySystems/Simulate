//! Unified Rust aeronautical navigation store, strict AIRAC cycle enforcement,
//! spatial picking, and FAA vector symbology pipeline.

/// Built-in & supplemental airport viewport GeoJSON and nearest picking.
pub mod builtin_airports;
/// Strict UTC effective window validation for loaded navdata packs.
pub mod cycle;
/// Zero-dependency GeoJSON and detail/search JSON serializers.
pub mod geojson;
/// Cross-screen constant-visual-angle avionics map symbology scaling engine.
pub mod scale;
/// Binary `SIMWPT01`/`SIMWPT02` (`nasr_waypoints.bin`) parser and spatial bucket index.
pub mod simwpt;
/// Pure-Rust analytical SDF RGBA vector sprite rasterizer.
pub mod sprites;
/// Shared MapLibre aeronautical vector/symbol style layer definitions.
pub mod style_layers;
/// Centralized map symbology presets (`VFR`, `IFR`, `Briefing`) and bounded overrides.
pub mod style_preset;
/// FAA Chart Users' Guide / IAC 1 / ForeFlight symbol taxonomy, zoom admission, and declutter.
pub mod symbology;

use std::time::{SystemTime, UNIX_EPOCH};

pub use cycle::NavdataCycleWindow;
use geojson::{
    EMPTY_FEATURE_COLLECTION, build_aero_points_geojson, build_picked_point_json,
    build_search_results_json,
};
pub use scale::{DisplayMetrics, MapSymbologyScale, compute_map_symbology_scale};
use simwpt::{CATEGORY_BIT_ALL, NavPointKind, SimWptIndex};
pub use sprites::{RenderedAeroSprite, render_aero_sprite_rgba};
pub use style_preset::{
    AirportSymbologyStyle, MapStyleOverrides, MapStylePresetId, ResolvedMapStyleConfig,
};
use symbology::{
    AeroChartStyle, ClassifiedNavFeature, classify_record, planetary_sites,
    select_viewport_features,
};

use flightdeck_link::planet::PlanetaryReference;

/// Viewport rendering query parameters bundled cleanly for FFI & callers.
#[derive(Clone, Copy, Debug)]
pub struct AeroViewportQuery {
    /// Visible bounding box `(min_lat, min_lon, max_lat, max_lon)`.
    pub bbox: (f64, f64, f64, f64),
    /// Current camera zoom level.
    pub zoom: f64,
    /// Bitmask of enabled `CATEGORY_BIT_*` layers.
    pub category_mask: u32,
    /// Chart portrayal context (`0=base, 1=vfr_paper, 2=ifr_low, 3=ifr_high`).
    pub chart_style: AeroChartStyle,
    /// Whether an opaque raster chart covers the terrain surface.
    pub opaque_paper_chart: bool,
    /// UTC evaluation timestamp in Unix seconds.
    pub now_utc_s: f64,
}

/// Stateful navigation-data store owned by `FlightDeckSession`, executing across the Rust FFI boundary.
#[derive(Clone, Debug, Default)]
pub struct NavdataStore {
    index: Option<SimWptIndex>,
    cycle: Option<NavdataCycleWindow>,
    clock_override_utc_s: Option<f64>,
}

impl NavdataStore {
    /// Parses and installs a `SIMWPT01`/`SIMWPT02` binary buffer under `cycle`.
    pub fn load_simwpt(&mut self, bytes: &[u8], cycle: NavdataCycleWindow) -> bool {
        let Some(parsed) = SimWptIndex::from_bytes(bytes) else {
            self.index = None;
            self.cycle = None;
            return false;
        };
        self.index = Some(parsed);
        self.cycle = Some(cycle);
        true
    }

    /// Supplements an active `SIMWPT01` pack with `SIMWPT02` airport/beacon/fuel metadata.
    pub fn supplement_simwpt_v2(&mut self, v2_bytes: &[u8]) -> usize {
        self.index
            .as_mut()
            .map_or(0, |idx| idx.supplement_v2_metadata_from_bytes(v2_bytes))
    }

    /// Unloads any active Earth navdata index (fail-closed when offloaded or missing).
    pub fn clear(&mut self) {
        self.index = None;
        self.cycle = None;
    }

    /// Overrides the UTC wall clock (`None` restores system UTC time).
    pub const fn set_clock_override(&mut self, utc_s: Option<f64>) {
        self.clock_override_utc_s = utc_s;
    }

    /// Returns whether loaded navdata is valid for `now_utc_s` (or the active override clock).
    #[must_use]
    pub fn is_valid_at(&self, now_utc_s: f64) -> bool {
        let effective_utc = self.effective_utc(now_utc_s);
        self.index.is_some()
            && self
                .cycle
                .as_ref()
                .is_some_and(|c| c.is_valid_at(effective_utc))
    }

    /// Returns the number of loaded records, or `0` when unloaded.
    #[must_use]
    pub fn record_count(&self) -> usize {
        self.index.as_ref().map_or(0, SimWptIndex::record_count)
    }

    /// Builds a zoom-decluttered MapLibre GeoJSON `FeatureCollection` of airports, navaids, and fixes.
    ///
    /// Fails closed (returns empty `FeatureCollection`) on Earth whenever no valid cycle is loaded or expired.
    #[must_use]
    pub fn viewport_geojson(
        &self,
        planet: &PlanetaryReference,
        query: AeroViewportQuery,
    ) -> String {
        if !planet.is_earth_wgs84() {
            let sites = planetary_sites(planet);
            return build_aero_points_geojson(&sites, None, None);
        }
        let effective_utc = self.effective_utc(query.now_utc_s);
        let (Some(index), Some(cycle)) = (&self.index, &self.cycle) else {
            return EMPTY_FEATURE_COLLECTION.to_owned();
        };
        if !cycle.is_valid_at(effective_utc) {
            return EMPTY_FEATURE_COLLECTION.to_owned();
        }
        let (min_lat, min_lon, max_lat, max_lon) = query.bbox;
        let candidates = index.query_bbox(min_lat, min_lon, max_lat, max_lon, query.category_mask);
        let airport_db = flightbag_airports::builtin();
        let kept = select_viewport_features(
            &candidates,
            query.zoom,
            query.opaque_paper_chart,
            query.chart_style,
            airport_db,
        );
        build_aero_points_geojson(&kept, Some(cycle), Some(airport_db))
    }

    /// Picks the nearest visible nav point within `max_radius_m` of `point = (lat_deg, lon_deg)`.
    #[must_use]
    pub fn pick_nearest_json(
        &self,
        planet: &PlanetaryReference,
        point: (f64, f64),
        max_radius_m: f64,
        zoom: f64,
        category_mask: u32,
        now_utc_s: f64,
    ) -> Option<String> {
        let (lat_deg, lon_deg) = point;
        if !planet.is_earth_wgs84() {
            return pick_nearest_planetary(planet, lat_deg, lon_deg, max_radius_m);
        }
        let effective_utc = self.effective_utc(now_utc_s);
        let (Some(index), Some(cycle)) = (&self.index, &self.cycle) else {
            return None;
        };
        if !cycle.is_valid_at(effective_utc) || max_radius_m <= 0.0 {
            return None;
        }
        let d_lat = (max_radius_m / 110_540.0).clamp(0.01, 4.0);
        let cos_lat = lat_deg.to_radians().cos().abs().max(0.15);
        let d_lon = (max_radius_m / (111_320.0 * cos_lat)).clamp(0.01, 8.0);
        let raw = index.query_bbox(
            lat_deg - d_lat,
            lon_deg - d_lon,
            lat_deg + d_lat,
            lon_deg + d_lon,
            category_mask,
        );
        let db = flightbag_airports::builtin();
        let mut best: Option<(ClassifiedNavFeature, f64, f64)> = None;

        for rec in raw {
            if symbology::is_legacy_vot_record(rec) {
                continue;
            }
            let feat = classify_record(rec, db, AeroChartStyle::Base);
            if !is_kind_visible_at_zoom(
                feat.kind,
                feat.is_private && !feat.is_military && !feat.towered,
                feat.is_cnf,
                zoom,
            ) {
                continue;
            }
            let dist_m = great_circle_distance_m(
                planet.render_radius_m,
                lat_deg,
                lon_deg,
                feat.lat_deg,
                feat.lon_deg,
            );
            if dist_m > max_radius_m {
                continue;
            }
            let score = dist_m + f64::from(feat.priority) * 18.0;
            let replace = best
                .as_ref()
                .is_none_or(|&(_, _, best_score)| score < best_score);
            if replace {
                best = Some((feat, dist_m, score));
            }
        }
        best.map(|(feat, dist_m, _)| build_picked_point_json(&feat, dist_m, Some(cycle)))
    }

    /// Searches `SIMWPT01`/`SIMWPT02` identifiers by prefix on Earth (empty `"[]"` when expired).
    #[must_use]
    pub fn search_json(
        &self,
        planet: &PlanetaryReference,
        raw_query: &str,
        near: Option<(f64, f64)>,
        limit: usize,
        now_utc_s: f64,
    ) -> String {
        let query = raw_query.trim().to_ascii_uppercase();
        if query.is_empty() || limit == 0 {
            return "[]".to_owned();
        }
        if !planet.is_earth_wgs84() {
            let matches: Vec<ClassifiedNavFeature> = planetary_sites(planet)
                .into_iter()
                .filter(|s| {
                    s.ident.starts_with(&query) || s.name.to_ascii_uppercase().contains(&query)
                })
                .take(limit)
                .collect();
            return build_search_results_json(&matches);
        }
        let effective_utc = self.effective_utc(now_utc_s);
        let (Some(index), Some(cycle)) = (&self.index, &self.cycle) else {
            return "[]".to_owned();
        };
        if !cycle.is_valid_at(effective_utc) {
            return "[]".to_owned();
        }
        let db = flightbag_airports::builtin();
        let mut results: Vec<ClassifiedNavFeature> = index
            .search_prefix(&query, 180)
            .into_iter()
            .filter(|r| !symbology::is_legacy_vot_record(r))
            .map(|r| classify_record(r, db, AeroChartStyle::Base))
            .collect();
        if query.len() == 3 {
            let k_pref = format!("K{query}");
            for rec in index.search_prefix(&k_pref, 12) {
                if symbology::is_legacy_vot_record(rec) {
                    continue;
                }
                let feat = classify_record(rec, db, AeroChartStyle::Base);
                if !results
                    .iter()
                    .any(|r| r.ident == feat.ident && r.kind == feat.kind)
                {
                    results.push(feat);
                }
            }
        }
        sort_search_results(&mut results, &query, planet, near);
        results.truncate(limit);
        build_search_results_json(&results)
    }

    /// Resolves `(lat_deg, lon_deg)` for a METAR/TAF/PIREP station identifier from loaded NASR
    /// records or the built-in airport database.
    #[must_use]
    pub fn station_position(&self, raw_ident: &str) -> Option<(f64, f64)> {
        let code = raw_ident.trim().to_ascii_uppercase();
        if code.is_empty() {
            return None;
        }
        if let Some(index) = &self.index {
            for candidate in [code.as_str(), code.strip_prefix('K').unwrap_or("")] {
                if candidate.is_empty() {
                    continue;
                }
                if let Some(rec) = index.search_prefix(candidate, 16).into_iter().find(|r| {
                    r.ident.eq_ignore_ascii_case(candidate)
                        && matches!(
                            r.kind,
                            NavPointKind::Airport
                                | NavPointKind::SeaplaneBase
                                | NavPointKind::Heliport
                        )
                }) {
                    return Some((rec.lat_deg, rec.lon_deg));
                }
            }
        }
        let db = flightbag_airports::builtin();
        db.by_code(&code)
            .or_else(|| (code.len() == 3).then(|| format!("K{code}")).as_deref().and_then(|k| db.by_code(k)))
            .map(|(_, apt)| (apt.lat_deg, apt.lon_deg))
    }

    fn effective_utc(&self, caller_now_utc_s: f64) -> f64 {
        if let Some(override_s) = self.clock_override_utc_s {
            return override_s;
        }
        if caller_now_utc_s.is_finite() && caller_now_utc_s > 0.0 {
            return caller_now_utc_s;
        }
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64())
    }
}

fn pick_nearest_planetary(
    planet: &PlanetaryReference,
    lat_deg: f64,
    lon_deg: f64,
    max_radius_m: f64,
) -> Option<String> {
    let mut best: Option<(ClassifiedNavFeature, f64)> = None;
    for site in planetary_sites(planet) {
        let dist_m = great_circle_distance_m(
            planet.render_radius_m,
            lat_deg,
            lon_deg,
            site.lat_deg,
            site.lon_deg,
        );
        if dist_m <= max_radius_m && best.as_ref().is_none_or(|&(_, d)| dist_m < d) {
            best = Some((site, dist_m));
        }
    }
    best.map(|(feat, dist_m)| build_picked_point_json(&feat, dist_m, None))
}

fn is_kind_visible_at_zoom(
    kind: NavPointKind,
    is_minor_private: bool,
    is_cnf: bool,
    zoom: f64,
) -> bool {
    let _ = CATEGORY_BIT_ALL;
    match kind {
        NavPointKind::Airport => !is_minor_private || zoom >= 9.5,
        NavPointKind::Heliport | NavPointKind::SeaplaneBase => zoom >= 9.5,
        NavPointKind::PlanetarySite => true,
        NavPointKind::Vortac | NavPointKind::VorDme | NavPointKind::Vor => zoom >= 5.0,
        NavPointKind::Tacan | NavPointKind::Dme | NavPointKind::Ndb | NavPointKind::NdbDme => {
            zoom >= 7.0
        }
        NavPointKind::VfrWaypoint => zoom >= 9.0,
        NavPointKind::Fix => zoom >= if is_cnf { 11.5 } else { 10.5 },
    }
}

fn search_match_tier(feat: &ClassifiedNavFeature, query: &str, k_query: Option<&str>) -> u8 {
    if feat.ident == query {
        return 0;
    }
    if let Some(k_ident) = k_query
        && matches!(feat.kind, NavPointKind::Airport)
        && feat.ident == k_ident
    {
        return 1;
    }
    if feat.ident.starts_with(query) {
        return 2;
    }
    3
}

fn sort_search_results(
    results: &mut [ClassifiedNavFeature],
    query: &str,
    planet: &PlanetaryReference,
    near: Option<(f64, f64)>,
) {
    let k_query = (query.len() == 3).then(|| format!("K{query}"));
    results.sort_by(|a, b| {
        let tier_a = search_match_tier(a, query, k_query.as_deref());
        let tier_b = search_match_tier(b, query, k_query.as_deref());
        tier_a.cmp(&tier_b).then_with(|| {
            if let Some((ref_lat, ref_lon)) = near {
                let da = great_circle_distance_m(
                    planet.render_radius_m,
                    ref_lat,
                    ref_lon,
                    a.lat_deg,
                    a.lon_deg,
                );
                let db = great_circle_distance_m(
                    planet.render_radius_m,
                    ref_lat,
                    ref_lon,
                    b.lat_deg,
                    b.lon_deg,
                );
                if tier_a <= 1 && (da - db).abs() > 1_852.0 {
                    return da.total_cmp(&db);
                }
                if tier_a > 1 && a.kind.prominence_rank() != b.kind.prominence_rank() {
                    return a.kind.prominence_rank().cmp(&b.kind.prominence_rank());
                }
                if (da - db).abs() > 500.0 {
                    return da.total_cmp(&db);
                }
            }
            a.kind
                .prominence_rank()
                .cmp(&b.kind.prominence_rank())
                .then_with(|| a.ident.cmp(&b.ident))
        })
    });
}

fn great_circle_distance_m(
    radius_m: f64,
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
) -> f64 {
    let lat1 = lat1_deg.to_radians();
    let lat2 = lat2_deg.to_radians();
    let dlat = lat2 - lat1;
    let dlon = (lon2_deg - lon1_deg).to_radians();
    let sin_dlat = (dlat * 0.5).sin();
    let sin_dlon = (dlon * 0.5).sin();
    let h = sin_dlat * sin_dlat + lat1.cos() * lat2.cos() * sin_dlon * sin_dlon;
    2.0 * radius_m.max(1_000.0) * h.clamp(0.0, 1.0).sqrt().asin()
}

#[cfg(test)]
mod tests;
