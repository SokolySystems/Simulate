//! Offline `PMTiles` v3 point-in-polygon inspector and catalog search for FAA NASR airspaces.

mod along;
mod bounds;
pub(in crate::airspace) mod geom;
pub(in crate::airspace) mod limit_words;
mod merge;
mod notes;
mod outlines;
mod point;
pub(in crate::airspace) mod types;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

#[cfg(test)]
use flightbag_core::AltitudeDatum;
use flightbag_core::{AirspacePolygon, CommIndex, VerticalLimit};
use flightdeck_ownship::error::FlightDeckError;
use great_circle::{LatLon, Sphere};

pub use along::{
    AirspaceCrossing, RouteAirspaceReader, RouteSample, is_restriction, trace_crossings,
};
pub use bounds::GeoBounds;
use geom::{
    DirEntry, OutlineGeoJsonProps, binary_search_dir, maybe_gunzip, parse_directory,
    polygons_centroid, polygons_to_outline_geojson, read_slice_at, zxy_to_tile_id,
};
use limit_words::charted_limits_in_words;
pub use limit_words::limits_in_words;
use notes::enrich_operational_notes;
pub use outlines::AirspaceOutlineTiles;
pub use point::AirspacePoint;
use types::{is_background_class_e, resolve_freqs};

pub use types::{
    CommFrequencyJson, CruiseTableBandJson, CruiseTableJson, InspectedAirspaceHit,
    comm_records_to_json,
};

use super::pmtiles::{
    CeilingSource, DecodedAirspaceFeature, PmTilesHeader, TerrainLimits,
    decode_mvt_airspace_features, parse_pmtiles_header,
};
use super::pmtiles_wire::pm_err;

const MAX_CACHED_TILES: usize = 16;

#[derive(Clone, Debug)]
struct CatalogEntry {
    airspace_key: String,
    ident: String,
    name: String,
    class_code: String,
    local_type: String,
    lower: VerticalLimit,
    upper: VerticalLimit,
    ceiling_source: CeilingSource,
    terrain_limits: TerrainLimits,
    part: String,
    agency: String,
    hours: String,
    freqs_raw: String,
    notes_raw: String,
    is_enroute_blanket: bool,
    center_lat: f64,
    center_lon: f64,
    tile_z: u8,
    tile_x: u32,
    tile_y: u32,
}

/// Persistent lazy reader for offline `airspace.pmtiles` point queries and catalog search.
#[derive(Debug)]
pub struct AirspacePmTilesIndex {
    path: PathBuf,
    file: File,
    header: PmTilesHeader,
    root_dir: Vec<DirEntry>,
    cached_leaf: Option<(u64, Vec<DirEntry>)>,
    tile_cache: Vec<((u8, u32, u32), Vec<DecodedAirspaceFeature>)>,
    catalog: Option<Vec<CatalogEntry>>,
}

impl AirspacePmTilesIndex {
    /// Opens `path`, validates its 127-byte `PMTiles` v3 header, and loads the root directory.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::PmTiles`] on I/O, compression, or header format errors.
    pub fn open(path: &Path) -> Result<Self, FlightDeckError> {
        let mut file = File::open(path).map_err(|e| pm_err(e.to_string()))?;
        let mut hdr_buf = [0_u8; 127];
        file.read_exact(&mut hdr_buf)
            .map_err(|e| pm_err(e.to_string()))?;
        let header = parse_pmtiles_header(&hdr_buf)?;
        let raw_root = read_slice_at(&mut file, header.root_dir_offset, header.root_dir_bytes)?;
        let dir_bytes = maybe_gunzip(&raw_root, header.internal_compression)?;
        let root_dir = parse_directory(&dir_bytes)?;
        Ok(Self {
            path: path.to_path_buf(),
            file,
            header,
            root_dir,
            cached_leaf: None,
            tile_cache: Vec::with_capacity(MAX_CACHED_TILES),
            catalog: None,
        })
    }

    /// Filesystem path backing this open archive.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Queries all airspaces containing `(lat_deg, lon_deg)`, sorted non-blanket low-to-high first.
    #[must_use]
    pub fn airspaces_at_point(
        &mut self,
        lat_deg: f64,
        lon_deg: f64,
        comms: Option<&CommIndex>,
    ) -> Vec<InspectedAirspaceHit> {
        let Some(point) = AirspacePoint::new(lat_deg, lon_deg) else {
            return Vec::new();
        };
        let features = point
            .tiles(self.header.min_zoom, self.header.max_zoom)
            .find_map(|tile @ (z, x, y)| {
                self.read_tile(z, x, y)
                    .ok()
                    .filter(|t| !t.is_empty())
                    .map(|features| point.outline_tiles(tile, features))
            })
            .map(|tiles| self.complete_outlines(tiles))
            .unwrap_or_default();
        let regions = super::fir_adiz::query_fir_uir_adiz(lat_deg, lon_deg, comms);
        point.merged_hits(&features, comms, regions)
    }

    fn complete_outlines(
        &mut self,
        mut tiles: AirspaceOutlineTiles,
    ) -> Vec<DecodedAirspaceFeature> {
        while let Some(tile @ (z, x, y)) = tiles.next_tile() {
            tiles.extend(tile, self.read_tile(z, x, y).unwrap_or_default());
        }
        tiles.finish()
    }

    /// Searches airspaces by `ident` or `name` across the cached overview catalog.
    #[must_use]
    pub fn search_airspaces(
        &mut self,
        raw_query: &str,
        near: Option<(f64, f64)>,
        comms: Option<&CommIndex>,
        limit: usize,
    ) -> Vec<InspectedAirspaceHit> {
        let query = raw_query.trim().to_ascii_uppercase();
        if query.len() < 2 || limit == 0 {
            return Vec::new();
        }
        self.ensure_catalog();
        let Some(ref catalog) = self.catalog else {
            return Vec::new();
        };

        let mut ranked = rank_catalog_matches(catalog, &query, near);
        ranked.truncate(limit);
        let mut out: Vec<InspectedAirspaceHit> = ranked
            .into_iter()
            .map(|(_, _, entry)| self.hit_from_catalog_entry(entry, comms))
            .collect();
        for extra in super::fir_adiz::search_fir_uir_adiz(&query, near, comms, limit) {
            if !out.iter().any(|h| h.airspace_key == extra.airspace_key) {
                out.push(extra);
            }
        }
        if out.len() > limit {
            out.truncate(limit);
        }
        out
    }

    fn hit_from_catalog_entry(
        &mut self,
        entry: CatalogEntry,
        comms: Option<&CommIndex>,
    ) -> InspectedAirspaceHit {
        let outline = self.lookup_outline_geojson(&entry);
        let freqs = resolve_freqs(
            &entry.freqs_raw,
            &entry.agency,
            &entry.ident,
            entry.center_lat,
            entry.center_lon,
            entry.lower.value_ft,
            entry.upper.value_ft,
            comms,
        );
        let mut hours = entry.hours;
        let mut remarks = String::new();
        let mvt_notes: Vec<String> = entry
            .notes_raw
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        enrich_operational_notes(
            &entry.class_code,
            &entry.ident,
            &mut hours,
            None,
            &mvt_notes,
            &mut remarks,
            comms,
        );
        InspectedAirspaceHit {
            airspace_key: entry.airspace_key,
            ident: entry.ident,
            name: entry.name,
            class_code: entry.class_code,
            local_type: entry.local_type,
            lower_ft: entry.lower.value_ft,
            upper_ft: entry.upper.value_ft,
            lower_datum: entry.lower.datum.tag().to_owned(),
            upper_datum: entry.ceiling_source.tag(entry.upper.datum).to_owned(),
            lower_exclusive: entry.lower.exclusive,
            upper_exclusive: entry.upper.exclusive,
            lower_min_agl_ft: entry.terrain_limits.lower_min_agl_ft,
            upper_min_agl_ft: entry.terrain_limits.upper_min_agl_ft,
            altitude_summary: charted_limits_in_words(
                entry.lower,
                entry.upper,
                entry.terrain_limits,
                entry.ceiling_source,
            ),
            agency: entry.agency,
            hours,
            is_enroute_blanket: entry.is_enroute_blanket,
            center_lat: entry.center_lat,
            center_lon: entry.center_lon,
            frequencies: freqs,
            remarks,
            cruise_table: None,
            outline_geojson: outline,
        }
    }

    fn ensure_catalog(&mut self) {
        if self.catalog.is_some() {
            return;
        }
        // Flightbag first emits Class D and NSAs at z5, E2–4 at z6 and E5 at z7.
        let scan_z = 7_u8
            .max(self.header.min_zoom)
            .min(self.header.max_zoom.max(self.header.min_zoom));
        let Some(grid_n) = 1_u32.checked_shl(u32::from(scan_z)) else {
            return;
        };
        let mut map: BTreeMap<_, CatalogEntry> = BTreeMap::new();
        for tx in 0..grid_n {
            for ty in 0..grid_n {
                let Ok(feats) = self.read_tile(scan_z, tx, ty) else {
                    continue;
                };
                for feat in feats {
                    let Some((clat, clon)) = polygons_centroid(&feat.volume.polygons) else {
                        continue;
                    };
                    // The lowest wall carries the surface core. Floating terraces carry
                    // their own sector ceiling, unrelated to the top of the first slab.
                    if !matches!(feat.part.as_str(), "floor" | "full")
                        && !(feat.part == "walls" && feat.volume.lower.value_ft == 0)
                    {
                        continue;
                    }
                    let upper = feat.sector_ceiling();
                    let key = (
                        feat.raw_airspace_key.clone(),
                        feat.volume.name.clone(),
                        feat.volume.lower,
                        upper,
                        feat.ceiling_source,
                        feat.terrain_limits,
                    );
                    map.entry(key).or_insert_with(|| CatalogEntry {
                        airspace_key: feat.raw_airspace_key.clone(),
                        ident: feat.volume.ident.clone(),
                        name: feat.volume.name.clone(),
                        class_code: feat.volume.classification.class_code().to_owned(),
                        local_type: feat.volume.classification.local_type_tag().to_owned(),
                        lower: feat.volume.lower,
                        upper,
                        ceiling_source: feat.ceiling_source,
                        terrain_limits: feat.terrain_limits,
                        part: feat.part,
                        agency: feat.volume.controlling_agency.clone().unwrap_or_default(),
                        hours: feat.volume.hours_of_use.clone().unwrap_or_default(),
                        freqs_raw: feat.freqs_raw,
                        notes_raw: feat.notes,
                        is_enroute_blanket: feat.is_enroute_blanket
                            || is_background_class_e(feat.volume.classification),
                        center_lat: clat,
                        center_lon: clon,
                        tile_z: scan_z,
                        tile_x: tx,
                        tile_y: ty,
                    });
                }
            }
        }
        self.catalog = Some(map.into_values().collect());
    }

    fn lookup_outline_geojson(&mut self, entry: &CatalogEntry) -> String {
        let Ok(feats) = self.read_tile(entry.tile_z, entry.tile_x, entry.tile_y) else {
            return String::new();
        };
        let matching = feats
            .into_iter()
            .filter(|f| {
                f.raw_airspace_key == entry.airspace_key
                    && f.volume.name == entry.name
                    && f.part == entry.part
                    && f.volume.lower == entry.lower
                    && f.ceiling_source == entry.ceiling_source
                    && f.terrain_limits == entry.terrain_limits
                    && f.sector_ceiling() == entry.upper
            })
            .collect();
        let tile = (entry.tile_z, entry.tile_x, entry.tile_y);
        let features = self.complete_outlines(AirspaceOutlineTiles::new(tile, matching));
        if features.iter().any(|f| f.volume.polygons.is_empty()) {
            return String::new();
        }
        let transition = features.first().and_then(|f| f.transition_ceiling());
        let polygons: Vec<&AirspacePolygon> =
            features.iter().flat_map(|f| &f.volume.polygons).collect();
        if polygons.is_empty() {
            return String::new();
        }
        polygons_to_outline_geojson(
            &polygons,
            OutlineGeoJsonProps {
                class_code: &entry.class_code,
                lower: entry.lower,
                upper: entry.upper,
                terrain_limits: entry.terrain_limits,
                ceiling_source: entry.ceiling_source,
                transition,
            },
        )
    }

    fn read_tile(
        &mut self,
        z: u8,
        x: u32,
        y: u32,
    ) -> Result<Vec<DecodedAirspaceFeature>, FlightDeckError> {
        if let Some(pos) = self.tile_cache.iter().position(|(k, _)| *k == (z, x, y)) {
            let item = self.tile_cache.remove(pos);
            let cloned = item.1.clone();
            self.tile_cache.push(item);
            return Ok(cloned);
        }
        let tile_id = zxy_to_tile_id(z, x, y);
        let Some(entry) = self.find_entry(tile_id)? else {
            return Ok(Vec::new());
        };
        let raw = read_slice_at(
            &mut self.file,
            self.header.tile_data_offset.saturating_add(entry.offset),
            u64::from(entry.length),
        )?;
        let mvt_bytes = maybe_gunzip(&raw, self.header.tile_compression)?;
        let feats = decode_mvt_airspace_features(&mvt_bytes, z, x, y)?;
        if self.tile_cache.len() >= MAX_CACHED_TILES {
            self.tile_cache.remove(0);
        }
        self.tile_cache.push(((z, x, y), feats.clone()));
        Ok(feats)
    }

    fn find_entry(&mut self, tile_id: u64) -> Result<Option<DirEntry>, FlightDeckError> {
        let Some(root_match) = binary_search_dir(&self.root_dir, tile_id) else {
            return Ok(None);
        };
        if root_match.run_length > 0 {
            return Ok(Some(root_match));
        }
        if let Some((offset, entries)) = &self.cached_leaf
            && *offset == root_match.offset
        {
            return Ok(binary_search_dir(entries, tile_id));
        }
        let leaf_raw = read_slice_at(
            &mut self.file,
            self.header
                .leaf_dirs_offset
                .saturating_add(root_match.offset),
            u64::from(root_match.length),
        )?;
        let leaf_bytes = maybe_gunzip(&leaf_raw, self.header.internal_compression)?;
        let leaf_dir = parse_directory(&leaf_bytes)?;
        let entry = binary_search_dir(&leaf_dir, tile_id);
        self.cached_leaf = Some((root_match.offset, leaf_dir));
        Ok(entry)
    }
}

fn rank_catalog_matches(
    catalog: &[CatalogEntry],
    query: &str,
    near: Option<(f64, f64)>,
) -> Vec<(u8, f64, CatalogEntry)> {
    let mut ranked = Vec::new();
    for entry in catalog {
        let ident_up = entry.ident.to_ascii_uppercase();
        let name_up = entry.name.to_ascii_uppercase();
        let tier = if ident_up == query || name_up == query {
            0
        } else if ident_up.starts_with(query) || name_up.starts_with(query) {
            1
        } else if name_up.contains(query) || ident_up.contains(query) {
            2
        } else {
            continue;
        };
        let dist_nm = near.map_or(0.0, |(la, lo)| {
            let centre = LatLon::new(entry.center_lat, entry.center_lon);
            Sphere::EARTH.distance_nm(LatLon::new(la, lo), centre)
        });
        ranked.push((tier, dist_nm, entry.clone()));
    }
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.2.is_enroute_blanket.cmp(&b.2.is_enroute_blanket))
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.lower.value_ft.cmp(&b.2.lower.value_ft))
    });
    ranked
}

#[cfg(test)]
mod tests;
