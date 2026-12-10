//! Polygon-with-holes triangulation, `[0, extent]` box clipping, globe subdivision, and `64×64` mask.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use maplibre::projection::body::Body;
use sim_geo::Geodetic;

use crate::pose::{sphere_enu_basis, unit_sphere_from_geodetic};

use super::mask::{clear_bridge_mask_64x64, rasterize_mask_64x64};
use super::mvt::{MvtBridgeSegment, WaterPolygon, signed_area};

mod bridges;
mod shore;

use shore::{build_shore_segments, clip_triangle_to_unit_box, min_shore_dist_m};

/// Maximum midpoint subdivision depth on clipped water triangles (`<= 4` sub-triangles/edge -> `< 1 mm` Earth curvature error at z13).
pub(super) const MAX_SUBDIV_DEPTH: u8 = 3;

/// Single GPU vertex for water cutout and surface passes (tile-local ENU metres + shoreline distance).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct WaterVertex {
    pub(crate) position: [f32; 3],
    pub(crate) shore_dist_m: f32,
}

/// Decoded, triangulated, clipped tile mesh + bridge deck exclusion mesh + CPU `64×64` bitmask.
#[derive(Clone, Debug)]
pub(crate) struct DecodedWaterTile {
    pub(crate) anchor_geo: Geodetic,
    pub(crate) sample_geo: Geodetic,
    pub(crate) vertices: Vec<WaterVertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) bridge_vertices: Vec<WaterVertex>,
    pub(crate) bridge_indices: Vec<u32>,
    pub(crate) mask_64: [u64; 64],
}

/// Converts Web Mercator tile `(zoom, x, y)` + normalized `(u, v) ∈ [0, 1]^2` into `Geodetic` at `0 m` MSL.
pub(crate) fn tile_uv_to_geodetic(zoom: u8, x: u32, y: u32, u: f64, v: f64) -> Geodetic {
    let n = f64::from(1_u32 << zoom.min(30));
    let lon_deg = ((f64::from(x) + u) / n) * 360.0 - 180.0;
    let y_norm = ((f64::from(y) + v) / n).clamp(1e-7, 1.0 - 1e-7);
    let lat_rad = (std::f64::consts::PI * (1.0 - 2.0 * y_norm)).sinh().atan();
    Geodetic {
        lat_rad,
        lon_rad: lon_deg.to_radians(),
        height_m: 0.0,
    }
}

/// Triangulates `polygons` & `bridges`, clips strictly to `[0, 1]^2`, subdivides for Earth
/// curvature, projects to tile-local ENU (`WaterVertex`), and builds the `64×64` water bitmask.
pub(crate) fn build_water_tile_mesh(
    zoom: u8,
    x: u32,
    y: u32,
    polygons: &[WaterPolygon],
    bridges: &[MvtBridgeSegment],
    radius_meters: f64,
) -> Option<DecodedWaterTile> {
    let mut clipped_tris_uv: Vec<[[f64; 2]; 3]> = Vec::new();
    for poly in polygons {
        triangulate_and_clip_polygon(poly, &mut clipped_tris_uv);
    }
    let mut subdivided_uv: Vec<[[f64; 2]; 3]> = Vec::with_capacity(clipped_tris_uv.len());
    for tri in clipped_tris_uv {
        subdivide_tri_uv(tri, 0.25, MAX_SUBDIV_DEPTH, &mut subdivided_uv);
    }
    let mut mask_64 = rasterize_mask_64x64(&subdivided_uv);
    if subdivided_uv.is_empty() {
        return None;
    }

    let anchor_geo = tile_uv_to_geodetic(zoom, x, y, 0.5, 0.5);
    let sample_geo = sample_interior_geo(zoom, x, y, &subdivided_uv).unwrap_or(anchor_geo);
    let shore_segs = build_shore_segments(zoom, x, y, anchor_geo, polygons, radius_meters);
    let (vertices, indices) = project_subdivided_triangles(
        zoom,
        x,
        y,
        anchor_geo,
        &subdivided_uv,
        &shore_segs,
        radius_meters,
    );
    if indices.is_empty() {
        return None;
    }

    let (bridge_uv, bridge_vertices, bridge_indices) =
        bridges::build_bridge_mesh(zoom, x, y, anchor_geo, bridges, radius_meters);
    clear_bridge_mask_64x64(&mut mask_64, &bridge_uv);

    Some(DecodedWaterTile {
        anchor_geo,
        sample_geo,
        vertices,
        indices,
        bridge_vertices,
        bridge_indices,
        mask_64,
    })
}

fn sample_interior_geo(
    zoom: u8,
    x: u32,
    y: u32,
    subdivided_uv: &[[[f64; 2]; 3]],
) -> Option<Geodetic> {
    let &[a, b, c] = subdivided_uv
        .iter()
        .max_by(|&[a0, b0, c0], &[a1, b1, c1]| {
            let area0 = cross2(*a0, *b0, *c0).abs();
            let area1 = cross2(*a1, *b1, *c1).abs();
            area0.total_cmp(&area1)
        })?;
    let cu = (a[0] + b[0] + c[0]) / 3.0;
    let cv = (a[1] + b[1] + c[1]) / 3.0;
    Some(tile_uv_to_geodetic(zoom, x, y, cu, cv))
}

#[allow(clippy::too_many_arguments)]
fn project_subdivided_triangles(
    zoom: u8,
    x: u32,
    y: u32,
    anchor_geo: Geodetic,
    subdivided_uv: &[[[f64; 2]; 3]],
    shore_segs: &[[f32; 4]],
    radius_meters: f64,
) -> (Vec<WaterVertex>, Vec<u32>) {
    let anchor_u = unit_sphere_from_geodetic(&anchor_geo);
    let [east, north, up] = sphere_enu_basis(anchor_geo.lat_deg(), anchor_geo.lon_deg());
    let anchor_globe = anchor_u * radius_meters;
    let mut vertices = Vec::with_capacity(subdivided_uv.len().saturating_mul(3));
    let mut indices = Vec::with_capacity(subdivided_uv.len().saturating_mul(3));
    for &[a, b, c] in subdivided_uv {
        let p0 = project_uv(
            zoom,
            x,
            y,
            a,
            radius_meters,
            anchor_globe,
            [east, north, up],
        );
        let mut p1 = project_uv(
            zoom,
            x,
            y,
            b,
            radius_meters,
            anchor_globe,
            [east, north, up],
        );
        let mut p2 = project_uv(
            zoom,
            x,
            y,
            c,
            radius_meters,
            anchor_globe,
            [east, north, up],
        );
        let normal = (DVec3::from_array(p1.map(f64::from)) - DVec3::from_array(p0.map(f64::from)))
            .cross(DVec3::from_array(p2.map(f64::from)) - DVec3::from_array(p0.map(f64::from)));
        if normal.z < 0.0 {
            std::mem::swap(&mut p1, &mut p2);
        }
        let Ok(base) = u32::try_from(vertices.len()) else {
            break;
        };
        vertices.push(WaterVertex {
            position: p0,
            shore_dist_m: min_shore_dist_m(p0[0], p0[1], shore_segs),
        });
        vertices.push(WaterVertex {
            position: p1,
            shore_dist_m: min_shore_dist_m(p1[0], p1[1], shore_segs),
        });
        vertices.push(WaterVertex {
            position: p2,
            shore_dist_m: min_shore_dist_m(p2[0], p2[1], shore_segs),
        });
        indices.push(base);
        indices.push(base.wrapping_add(1));
        indices.push(base.wrapping_add(2));
    }
    (vertices, indices)
}

pub(super) fn project_uv(
    zoom: u8,
    x: u32,
    y: u32,
    uv: [f64; 2],
    radius_meters: f64,
    anchor_globe: DVec3,
    basis: [DVec3; 3],
) -> [f32; 3] {
    let geo = tile_uv_to_geodetic(zoom, x, y, uv[0], uv[1]);
    let globe = unit_sphere_from_geodetic(&geo) * radius_meters;
    let delta = globe - anchor_globe;
    [
        delta.dot(basis[0]) as f32,
        delta.dot(basis[1]) as f32,
        delta.dot(basis[2]) as f32,
    ]
}

/// Default Earth globe radius helper matching `Body::EARTH`.
pub(crate) const fn earth_radius_m() -> f64 {
    Body::EARTH.radius_meters
}

fn triangulate_and_clip_polygon(poly: &WaterPolygon, out_tris_uv: &mut Vec<[[f64; 2]; 3]>) {
    let extent = poly.extent.max(1.0);
    let mut ring = clean_ring(&poly.exterior);
    if ring.len() < 3 {
        return;
    }
    if signed_area(&ring) < 0.0 {
        ring.reverse();
    }

    let mut holes: Vec<(f64, Vec<[f64; 2]>)> = poly
        .holes
        .iter()
        .filter_map(|raw| {
            let mut h = clean_ring(raw);
            if h.len() < 3 {
                return None;
            }
            if signed_area(&h) > 0.0 {
                h.reverse();
            }
            let max_x = h.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
            Some((max_x, h))
        })
        .collect();
    holes.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, hole) in holes {
        bridge_hole_into_outer(&mut ring, &hole);
    }

    let raw_tris = ear_clip_polygon(&ring);
    let inv = 1.0 / extent;
    for [a, b, c] in raw_tris {
        let clipped = clip_triangle_to_unit_box([
            [a[0] * inv, a[1] * inv],
            [b[0] * inv, b[1] * inv],
            [c[0] * inv, c[1] * inv],
        ]);
        if clipped.len() >= 3 {
            let Some(&v0) = clipped.first() else {
                continue;
            };
            for idx in 1..clipped.len().saturating_sub(1) {
                if let (Some(&v1), Some(&v2)) = (clipped.get(idx), clipped.get(idx.wrapping_add(1)))
                    && cross2(v0, v1, v2).abs() > 1e-11
                {
                    out_tris_uv.push([v0, v1, v2]);
                }
            }
        }
    }
}

pub(super) fn clean_ring(raw: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(raw.len());
    for &p in raw {
        if let Some(prev) = out.last()
            && (prev[0] - p[0]).abs() < 1e-6
            && (prev[1] - p[1]).abs() < 1e-6
        {
            continue;
        }
        out.push(p);
    }
    if out.len() >= 2
        && let (Some(first), Some(last)) = (out.first(), out.last())
        && (first[0] - last[0]).abs() < 1e-6
        && (first[1] - last[1]).abs() < 1e-6
    {
        out.pop();
    }
    out
}

fn bridge_hole_into_outer(outer: &mut Vec<[f64; 2]>, hole: &[[f64; 2]]) {
    let Some((hole_idx, &m_pt)) = hole
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]))
    else {
        return;
    };
    let n = outer.len();
    let mut best_x = f64::INFINITY;
    let mut best_edge_end: Option<[f64; 2]> = None;
    let mut best_p_idx: Option<usize> = None;

    for i in 0..n {
        let j = i.wrapping_add(1) % n;
        let (Some(&a), Some(&b)) = (outer.get(i), outer.get(j)) else {
            continue;
        };
        let crosses = (a[1] <= m_pt[1] && b[1] > m_pt[1]) || (b[1] <= m_pt[1] && a[1] > m_pt[1]);
        if !crosses {
            continue;
        }
        let t = (m_pt[1] - a[1]) / (b[1] - a[1]);
        let ix = a[0] + t * (b[0] - a[0]);
        if ix >= m_pt[0] && ix < best_x {
            best_x = ix;
            let cand_idx = if a[0] >= b[0] { i } else { j };
            best_p_idx = Some(cand_idx);
            best_edge_end = outer.get(cand_idx).copied();
        }
    }
    let Some(mut p_idx) = best_p_idx else {
        return;
    };
    let Some(p_pt) = best_edge_end else {
        return;
    };
    let i_pt = [best_x, m_pt[1]];

    let mut min_cos = f64::NEG_INFINITY;
    let mut reflex_pick = p_idx;
    for (idx, &v) in outer.iter().enumerate() {
        if idx == p_idx {
            continue;
        }
        if point_in_tri(v, m_pt, i_pt, p_pt) {
            let d = [v[0] - m_pt[0], v[1] - m_pt[1]];
            let len = d[0].hypot(d[1]);
            if len > 1e-9 && d[0] / len > min_cos {
                min_cos = d[0] / len;
                reflex_pick = idx;
            }
        }
    }
    if min_cos.is_finite() {
        p_idx = reflex_pick;
    }

    let mut merged = Vec::with_capacity(outer.len() + hole.len() + 2);
    for (idx, &pt) in outer.iter().enumerate() {
        merged.push(pt);
        if idx == p_idx {
            for k in 0..hole.len() {
                if let Some(&hpt) = hole.get(hole_idx.wrapping_add(k) % hole.len()) {
                    merged.push(hpt);
                }
            }
            merged.push(m_pt);
            merged.push(pt);
        }
    }
    *outer = merged;
}

pub(super) fn ear_clip_polygon(ring: &[[f64; 2]]) -> Vec<[[f64; 2]; 3]> {
    if ring.len() < 3 {
        return Vec::new();
    }
    let mut active: Vec<usize> = (0..ring.len()).collect();
    let mut tris = Vec::with_capacity(ring.len().saturating_sub(2));
    let mut cursor = 0_usize;
    let mut no_progress = 0_usize;

    while active.len() > 3 {
        let len = active.len();
        cursor %= len;
        let prev_pos = if cursor == 0 {
            len.wrapping_sub(1)
        } else {
            cursor.wrapping_sub(1)
        };
        let next_pos = cursor.wrapping_add(1) % len;
        let (Some(&i0), Some(&i1), Some(&i2)) = (
            active.get(prev_pos),
            active.get(cursor),
            active.get(next_pos),
        ) else {
            break;
        };
        let (Some(&a), Some(&b), Some(&c)) = (ring.get(i0), ring.get(i1), ring.get(i2)) else {
            break;
        };

        let is_convex = cross2(a, b, c) > 1e-9;
        let empty = is_convex
            && !active.iter().any(|&k| {
                k != i0
                    && k != i1
                    && k != i2
                    && ring.get(k).is_some_and(|&p| point_in_tri(p, a, b, c))
            });

        if empty || no_progress >= len {
            if cross2(a, b, c).abs() > 1e-6 {
                tris.push([a, b, c]);
            }
            active.remove(cursor);
            no_progress = 0;
        } else {
            cursor = cursor.wrapping_add(1);
            no_progress = no_progress.wrapping_add(1);
        }
    }
    if active.len() == 3
        && let (Some(&i0), Some(&i1), Some(&i2)) = (active.first(), active.get(1), active.get(2))
        && let (Some(&a), Some(&b), Some(&c)) = (ring.get(i0), ring.get(i1), ring.get(i2))
        && cross2(a, b, c).abs() > 1e-6
    {
        tris.push([a, b, c]);
    }
    tris
}

pub(super) fn subdivide_tri_uv(
    tri: [[f64; 2]; 3],
    max_edge: f64,
    depth: u8,
    out: &mut Vec<[[f64; 2]; 3]>,
) {
    let [a, b, c] = tri;
    let d0 = (a[0] - b[0]).hypot(a[1] - b[1]);
    let d1 = (b[0] - c[0]).hypot(b[1] - c[1]);
    let d2 = (c[0] - a[0]).hypot(c[1] - a[1]);
    if depth == 0 || d0.max(d1).max(d2) <= max_edge {
        out.push(tri);
        return;
    }
    let mab = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let mbc = [0.5 * (b[0] + c[0]), 0.5 * (b[1] + c[1])];
    let mca = [0.5 * (c[0] + a[0]), 0.5 * (c[1] + a[1])];
    let next = depth.saturating_sub(1);
    subdivide_tri_uv([a, mab, mca], max_edge, next, out);
    subdivide_tri_uv([mab, b, mbc], max_edge, next, out);
    subdivide_tri_uv([mca, mbc, c], max_edge, next, out);
    subdivide_tri_uv([mab, mbc, mca], max_edge, next, out);
}

#[inline]
fn cross2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

#[inline]
pub(super) fn point_in_tri(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let e0 = cross2(a, b, p);
    let e1 = cross2(b, c, p);
    let e2 = cross2(c, a, p);
    let has_pos = e0 > -1e-9 && e1 > -1e-9 && e2 > -1e-9;
    let has_neg = e0 < 1e-9 && e1 < 1e-9 && e2 < 1e-9;
    has_pos || has_neg
}
