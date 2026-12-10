//! CPU spatial OSM water mask and conservative Google 3D Tile open-water pruning.

use std::collections::BTreeMap;

use glam::DVec3;
use sim_geo::{LocalFrame, ecef_to_geodetic};

use crate::google_3dtiles::tileset::BoundingObb;

use super::triangulate::point_in_tri;

/// Rasterizes clipped normalized `[0, 1]^2` triangles into a `64×64` row-major water bitmask.
pub(crate) fn rasterize_mask_64x64(tris_uv: &[[[f64; 2]; 3]]) -> [u64; 64] {
    let mut rows = [0_u64; 64];
    for &[a, b, c] in tris_uv {
        let min_x = a[0].min(b[0]).min(c[0]).clamp(0.0, 1.0);
        let max_x = a[0].max(b[0]).max(c[0]).clamp(0.0, 1.0);
        let min_y = a[1].min(b[1]).min(c[1]).clamp(0.0, 1.0);
        let max_y = a[1].max(b[1]).max(c[1]).clamp(0.0, 1.0);
        let gx0 = ((min_x * 64.0).floor() as i32).clamp(0, 63) as usize;
        let gx1 = ((max_x * 64.0).floor() as i32).clamp(0, 63) as usize;
        let gy0 = ((min_y * 64.0).floor() as i32).clamp(0, 63) as usize;
        let gy1 = ((max_y * 64.0).floor() as i32).clamp(0, 63) as usize;
        for (gy, row) in rows.iter_mut().enumerate().take(gy1 + 1).skip(gy0) {
            let py = (gy as f64 + 0.5) / 64.0;
            for gx in gx0..=gx1 {
                let px = (gx as f64 + 0.5) / 64.0;
                if point_in_tri([px, py], a, b, c) {
                    *row |= 1_u64 << gx;
                }
            }
        }
    }
    rows
}

/// Clears any `64×64` water bitmask cells overlapped by a bridge deck triangle (plus a small
/// conservative safety margin so Google 3D Tiles bridge geometry inside those cells is never pruned).
pub(crate) fn clear_bridge_mask_64x64(rows: &mut [u64; 64], bridge_tris_uv: &[[[f64; 2]; 3]]) {
    const CLEAR_RADIUS_UV: f64 = 1.25 / 64.0;
    let r2 = CLEAR_RADIUS_UV * CLEAR_RADIUS_UV;
    for &[a, b, c] in bridge_tris_uv {
        let min_x = (a[0].min(b[0]).min(c[0]) - CLEAR_RADIUS_UV).clamp(0.0, 1.0);
        let max_x = (a[0].max(b[0]).max(c[0]) + CLEAR_RADIUS_UV).clamp(0.0, 1.0);
        let min_y = (a[1].min(b[1]).min(c[1]) - CLEAR_RADIUS_UV).clamp(0.0, 1.0);
        let max_y = (a[1].max(b[1]).max(c[1]) + CLEAR_RADIUS_UV).clamp(0.0, 1.0);
        let gx0 = ((min_x * 64.0).floor() as i32).clamp(0, 63) as usize;
        let gx1 = ((max_x * 64.0).floor() as i32).clamp(0, 63) as usize;
        let gy0 = ((min_y * 64.0).floor() as i32).clamp(0, 63) as usize;
        let gy1 = ((max_y * 64.0).floor() as i32).clamp(0, 63) as usize;
        for (gy, row) in rows.iter_mut().enumerate().take(gy1 + 1).skip(gy0) {
            let py = (gy as f64 + 0.5) / 64.0;
            for gx in gx0..=gx1 {
                let px = (gx as f64 + 0.5) / 64.0;
                let p = [px, py];
                if point_in_tri(p, a, b, c)
                    || seg_dist_sq(p, a, b) <= r2
                    || seg_dist_sq(p, b, c) <= r2
                    || seg_dist_sq(p, c, a) <= r2
                {
                    *row &= !(1_u64 << gx);
                }
            }
        }
    }
}

fn seg_dist_sq(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let len2 = abx * abx + aby * aby;
    if len2 <= 1e-16 {
        let dx = p[0] - a[0];
        let dy = p[1] - a[1];
        return dx * dx + dy * dy;
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len2).clamp(0.0, 1.0);
    let dx = p[0] - (a[0] + t * abx);
    let dy = p[1] - (a[1] + t * aby);
    dx * dx + dy * dy
}

/// Zoom level of resident OSM water masks (`~4.9 km` tiles at equator, `~58 m` per 64×64 cell at NY).
pub(crate) const WATER_TILE_ZOOM: u8 = 13;

/// Morphological erosion radius in `64×64` cells (`2` cells = `~115 m` shoreline buffer at NY).
const EROSION_CELLS: i64 = 2;

/// Maximum OBB geometric error (metres) eligible for open-water tile pruning.
const MAX_PRUNE_GEOMETRIC_ERROR_M: f64 = 150.0;

/// Conservative OBB top elevation ceiling (metres MSL) so bridges, towers, and ships are never pruned.
const MAX_PRUNE_TOP_MSL_M: f64 = 6.5;

/// Conservative OBB bottom elevation floor (metres MSL) preserving sub-sea tunnels/basins.
const MIN_PRUNE_BOTTOM_MSL_M: f64 = -25.0;

/// Spatial index of `z=13` `64×64` OSM water bitmasks with morphologically eroded open-water masks.
#[derive(Default)]
pub(crate) struct OsmWaterMask {
    raw: BTreeMap<(u32, u32), [u64; 64]>,
    eroded: BTreeMap<(u32, u32), [u64; 64]>,
    version: u64,
}

impl OsmWaterMask {
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    pub(crate) fn insert_tile(&mut self, zoom: u8, x: u32, y: u32, bits: [u64; 64]) {
        if zoom != WATER_TILE_ZOOM {
            return;
        }
        self.raw.insert((x, y), bits);
        let max_tile = (1_i64 << WATER_TILE_ZOOM) - 1;
        for dy in -1_i64..=1 {
            for dx in -1_i64..=1 {
                let nx = i64::from(x) + dx;
                let ny = i64::from(y) + dy;
                if nx >= 0 && nx <= max_tile && ny >= 0 && ny <= max_tile {
                    let key = (nx as u32, ny as u32);
                    if self.raw.contains_key(&key) {
                        let eroded_tile = self.compute_eroded(key.0, key.1);
                        self.eroded.insert(key, eroded_tile);
                    }
                }
            }
        }
        self.version = self.version.wrapping_add(1);
    }

    pub(crate) fn remove_tile(&mut self, zoom: u8, x: u32, y: u32) {
        if zoom != WATER_TILE_ZOOM || self.raw.remove(&(x, y)).is_none() {
            return;
        }
        self.eroded.remove(&(x, y));
        let max_tile = (1_i64 << WATER_TILE_ZOOM) - 1;
        for dy in -1_i64..=1 {
            for dx in -1_i64..=1 {
                let nx = i64::from(x) + dx;
                let ny = i64::from(y) + dy;
                if nx >= 0 && nx <= max_tile && ny >= 0 && ny <= max_tile {
                    let key = (nx as u32, ny as u32);
                    if self.raw.contains_key(&key) {
                        let eroded_tile = self.compute_eroded(key.0, key.1);
                        self.eroded.insert(key, eroded_tile);
                    }
                }
            }
        }
        self.version = self.version.wrapping_add(1);
    }

    /// Returns `true` ONLY when the OBB is fine (`ge <= 60 m`), vertically low (`< 8 m MSL`),
    /// and every cell of its horizontal footprint lies strictly inside the eroded `~115 m` safe
    /// interior of resident OSM water polygons.
    pub(crate) fn is_pure_open_water(
        &self,
        obb: &BoundingObb,
        geometric_error_m: f64,
        geoid_undulation_m: f64,
    ) -> bool {
        if self.eroded.is_empty() || geometric_error_m > MAX_PRUNE_GEOMETRIC_ERROR_M {
            return false;
        }
        let center_geo = ecef_to_geodetic(obb.center_ecef);
        let local = LocalFrame::at(&center_geo);
        let (half_e, half_n, half_u) = obb_extents_enu(obb, &local);
        let max_msl_m = center_geo.height_m + half_u - geoid_undulation_m;
        let min_msl_m = center_geo.height_m - half_u - geoid_undulation_m;
        if max_msl_m >= MAX_PRUNE_TOP_MSL_M || min_msl_m <= MIN_PRUNE_BOTTOM_MSL_M {
            return false;
        }

        let cos_lat = center_geo.lat_rad.cos().abs().max(0.08);
        let r_earth = 6_378_137.0_f64;
        let d_lat_deg = (half_n / r_earth).to_degrees();
        let d_lon_deg = (half_e / (r_earth * cos_lat)).to_degrees();
        let lat_min = (center_geo.lat_deg() - d_lat_deg).clamp(-85.05, 85.05);
        let lat_max = (center_geo.lat_deg() + d_lat_deg).clamp(-85.05, 85.05);
        let lon_min = (center_geo.lon_deg() - d_lon_deg).clamp(-180.0, 180.0);
        let lon_max = (center_geo.lon_deg() + d_lon_deg).clamp(-180.0, 180.0);

        let (gx0, gy1) = global_cell(lat_min, lon_min);
        let (gx1, gy0) = global_cell(lat_max, lon_max);
        let (xmin, xmax) = (gx0.min(gx1), gx0.max(gx1));
        let (ymin, ymax) = (gy0.min(gy1), gy0.max(gy1));
        if xmax - xmin > 64 || ymax - ymin > 64 {
            return false;
        }

        for gy in ymin..=ymax {
            for gx in xmin..=xmax {
                if !self.eroded_bit(gx, gy) {
                    return false;
                }
            }
        }
        true
    }

    fn raw_bit(&self, gx: i64, gy: i64) -> bool {
        let max_cells = 64_i64 << WATER_TILE_ZOOM;
        if gy < 0 || gy >= max_cells {
            return false;
        }
        let wrapped_x = gx.rem_euclid(max_cells);
        let tx = (wrapped_x >> 6) as u32;
        let ty = (gy >> 6) as u32;
        let lx = (wrapped_x & 63) as usize;
        let ly = (gy & 63) as usize;
        self.raw
            .get(&(tx, ty))
            .and_then(|rows| rows.get(ly))
            .is_some_and(|bits| (bits & (1_u64 << lx)) != 0)
    }

    fn eroded_bit(&self, gx: i64, gy: i64) -> bool {
        let max_cells = 64_i64 << WATER_TILE_ZOOM;
        if gy < 0 || gy >= max_cells {
            return false;
        }
        let wrapped_x = gx.rem_euclid(max_cells);
        let tx = (wrapped_x >> 6) as u32;
        let ty = (gy >> 6) as u32;
        let lx = (wrapped_x & 63) as usize;
        let ly = (gy & 63) as usize;
        self.eroded
            .get(&(tx, ty))
            .and_then(|rows| rows.get(ly))
            .is_some_and(|bits| (bits & (1_u64 << lx)) != 0)
    }

    fn compute_eroded(&self, tx: u32, ty: u32) -> [u64; 64] {
        let mut out = [0_u64; 64];
        let base_gx = i64::from(tx) << 6;
        let base_gy = i64::from(ty) << 6;
        for (ly, out_row) in out.iter_mut().enumerate() {
            let gy = base_gy + ly as i64;
            for lx in 0..64_usize {
                let gx = base_gx + lx as i64;
                if self.all_neighbors_water(gx, gy) {
                    *out_row |= 1_u64 << lx;
                }
            }
        }
        out
    }

    fn all_neighbors_water(&self, gx: i64, gy: i64) -> bool {
        for dy in -EROSION_CELLS..=EROSION_CELLS {
            for dx in -EROSION_CELLS..=EROSION_CELLS {
                if !self.raw_bit(gx + dx, gy + dy) {
                    return false;
                }
            }
        }
        true
    }
}

fn obb_extents_enu(obb: &BoundingObb, local: &LocalFrame) -> (f64, f64, f64) {
    let Some([hx, hy, hz]) = obb.half_axes else {
        return (obb.radius_m, obb.radius_m, obb.radius_m);
    };
    let proj = |axis: DVec3| hx.dot(axis).abs() + hy.dot(axis).abs() + hz.dot(axis).abs();
    (proj(local.east()), proj(local.north()), proj(local.up()))
}

fn global_cell(lat_deg: f64, lon_deg: f64) -> (i64, i64) {
    let total = f64::from(64_u32 << WATER_TILE_ZOOM);
    let gx = ((lon_deg + 180.0) / 360.0 * total).floor() as i64;
    let lat = lat_deg.clamp(-85.051_128, 85.051_128).to_radians();
    let y_norm = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) * 0.5;
    let gy = (y_norm * total).floor() as i64;
    let max_c = (64_i64 << WATER_TILE_ZOOM) - 1;
    (gx.clamp(0, max_c), gy.clamp(0, max_c))
}
