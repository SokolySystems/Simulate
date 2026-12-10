//! Shoreline segment extraction and point-to-shoreline distance field (metres).

use glam::DVec3;
use sim_geo::Geodetic;

use super::super::mvt::WaterPolygon;
use super::tile_uv_to_geodetic;
use crate::pose::{sphere_enu_basis, unit_sphere_from_geodetic};

const CLIP_EPS: f64 = 1.5e-3;
const MAX_SHORE_SEGS: usize = 512;
pub(super) const OPEN_WATER_DIST_M: f32 = 500.0;

/// Extracts true shoreline edges (excluding tile clip boundaries) projected to local 2D metres.
pub(super) fn build_shore_segments(
    zoom: u8,
    x: u32,
    y: u32,
    anchor_geo: Geodetic,
    polygons: &[WaterPolygon],
    radius_meters: f64,
) -> Vec<[f32; 4]> {
    let anchor_globe = unit_sphere_from_geodetic(&anchor_geo) * radius_meters;
    let [east, north, _] = sphere_enu_basis(anchor_geo.lat_deg(), anchor_geo.lon_deg());
    let mut raw_uv: Vec<[[f64; 2]; 2]> = Vec::new();
    for poly in polygons {
        let inv = 1.0 / poly.extent.max(1.0);
        collect_ring_segments(&poly.exterior, inv, &mut raw_uv);
        for hole in &poly.holes {
            collect_ring_segments(hole, inv, &mut raw_uv);
        }
    }
    let step = (raw_uv.len() / MAX_SHORE_SEGS).max(1);
    raw_uv
        .into_iter()
        .step_by(step)
        .map(|[a, b]| {
            let p0 = project_2d(zoom, x, y, a, radius_meters, anchor_globe, east, north);
            let p1 = project_2d(zoom, x, y, b, radius_meters, anchor_globe, east, north);
            [p0[0], p0[1], p1[0], p1[1]]
        })
        .collect()
}

fn collect_ring_segments(ring: &[[f64; 2]], inv: f64, out: &mut Vec<[[f64; 2]; 2]>) {
    let n = ring.len();
    if n < 2 {
        return;
    }
    for i in 0..n {
        let j = i.wrapping_add(1) % n;
        let (Some(&a_raw), Some(&b_raw)) = (ring.get(i), ring.get(j)) else {
            continue;
        };
        let a = [a_raw[0] * inv, a_raw[1] * inv];
        let b = [b_raw[0] * inv, b_raw[1] * inv];
        if let Some([ca, cb]) = clip_segment_to_unit_box(a, b)
            && !is_tile_clip_edge(ca, cb)
            && (ca[0] - cb[0]).hypot(ca[1] - cb[1]) > 1e-6
        {
            out.push([ca, cb]);
        }
    }
}

fn is_tile_clip_edge(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] <= CLIP_EPS && b[0] <= CLIP_EPS)
        || (a[0] >= 1.0 - CLIP_EPS && b[0] >= 1.0 - CLIP_EPS)
        || (a[1] <= CLIP_EPS && b[1] <= CLIP_EPS)
        || (a[1] >= 1.0 - CLIP_EPS && b[1] >= 1.0 - CLIP_EPS)
}

fn clip_segment_to_unit_box(a: [f64; 2], b: [f64; 2]) -> Option<[[f64; 2]; 2]> {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    for (p, q) in [(-dx, a[0]), (dx, 1.0 - a[0]), (-dy, a[1]), (dy, 1.0 - a[1])] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some([
        [a[0] + t0 * dx, a[1] + t0 * dy],
        [a[0] + t1 * dx, a[1] + t1 * dy],
    ])
}

#[allow(clippy::too_many_arguments)]
fn project_2d(
    zoom: u8,
    x: u32,
    y: u32,
    uv: [f64; 2],
    radius_meters: f64,
    anchor_globe: DVec3,
    east: DVec3,
    north: DVec3,
) -> [f32; 2] {
    let geo = tile_uv_to_geodetic(zoom, x, y, uv[0], uv[1]);
    let delta = unit_sphere_from_geodetic(&geo) * radius_meters - anchor_globe;
    [delta.dot(east) as f32, delta.dot(north) as f32]
}

/// Minimum 2D distance (metres) from `(px, py)` to the nearest shoreline edge, clamped to `500 m`.
pub(super) fn min_shore_dist_m(px: f32, py: f32, segs: &[[f32; 4]]) -> f32 {
    if segs.is_empty() {
        return OPEN_WATER_DIST_M;
    }
    let mut best_d2 = OPEN_WATER_DIST_M * OPEN_WATER_DIST_M;
    for &[x0, y0, x1, y1] in segs {
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        let t = if len2 > 1e-6 {
            (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = px - (x0 + vx * t);
        let dy = py - (y0 + vy * t);
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
        }
    }
    best_d2.sqrt().min(OPEN_WATER_DIST_M)
}

pub(super) fn clip_triangle_to_unit_box(tri: [[f64; 2]; 3]) -> Vec<[f64; 2]> {
    let mut poly = tri.to_vec();
    for edge in 0..4_u8 {
        poly = clip_against_box_edge(&poly, edge);
        if poly.is_empty() {
            break;
        }
    }
    poly
}

fn clip_against_box_edge(poly: &[[f64; 2]], edge: u8) -> Vec<[f64; 2]> {
    let inside = |p: [f64; 2]| -> bool {
        match edge {
            0 => p[0] >= 0.0,
            1 => p[0] <= 1.0,
            2 => p[1] >= 0.0,
            _ => p[1] <= 1.0,
        }
    };
    let intersect = |a: [f64; 2], b: [f64; 2]| -> [f64; 2] {
        match edge {
            0 | 1 => {
                let x = if edge == 0 { 0.0 } else { 1.0 };
                let dx = b[0] - a[0];
                let t = if dx.abs() > 1e-12 {
                    (x - a[0]) / dx
                } else {
                    0.0
                };
                [x, a[1] + t * (b[1] - a[1])]
            }
            _ => {
                let y = if edge == 2 { 0.0 } else { 1.0 };
                let dy = b[1] - a[1];
                let t = if dy.abs() > 1e-12 {
                    (y - a[1]) / dy
                } else {
                    0.0
                };
                [a[0] + t * (b[0] - a[0]), y]
            }
        }
    };

    let n = poly.len();
    let mut out = Vec::with_capacity(n.saturating_add(1));
    for i in 0..n {
        let Some(&curr) = poly.get(i) else {
            continue;
        };
        let prev_i = if i == 0 {
            n.wrapping_sub(1)
        } else {
            i.wrapping_sub(1)
        };
        let Some(&prev) = poly.get(prev_i) else {
            continue;
        };
        let curr_in = inside(curr);
        let prev_in = inside(prev);
        if curr_in {
            if !prev_in {
                out.push(intersect(prev, curr));
            }
            out.push(curr);
        } else if prev_in {
            out.push(intersect(prev, curr));
        }
    }
    out
}
