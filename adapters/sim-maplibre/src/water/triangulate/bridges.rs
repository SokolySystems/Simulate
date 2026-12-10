//! Bridge polyline extrusion, polygon triangulation, and projection into ENU exclusion quads.

use glam::DVec3;
use sim_geo::Geodetic;

use crate::pose::{sphere_enu_basis, unit_sphere_from_geodetic};

use super::super::mvt::{MvtBridgeSegment, signed_area};
use super::shore::clip_triangle_to_unit_box;
use super::{
    MAX_SUBDIV_DEPTH, WaterVertex, clean_ring, ear_clip_polygon, project_uv, subdivide_tri_uv,
};

const ABUTMENT_EXTEND_M: f64 = 5.0;

pub(super) fn build_bridge_mesh(
    zoom: u8,
    x: u32,
    y: u32,
    anchor_geo: Geodetic,
    bridges: &[MvtBridgeSegment],
    radius_meters: f64,
) -> (Vec<[[f64; 2]; 3]>, Vec<WaterVertex>, Vec<u32>) {
    if bridges.is_empty() {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let cos_lat = anchor_geo.lat_rad.cos().abs().max(0.15);
    let tiles_n = f64::from(1_u32 << zoom.min(30));
    let tile_m = (2.0 * std::f64::consts::PI * radius_meters * cos_lat) / tiles_n;
    let uv_per_m = 1.0 / tile_m.max(1.0);

    let mut clipped_tris_uv: Vec<[[f64; 2]; 3]> = Vec::new();
    for seg in bridges {
        if seg.is_polygon {
            append_polygon_bridge(seg, &mut clipped_tris_uv);
        } else {
            append_polyline_bridge(seg, uv_per_m, &mut clipped_tris_uv);
        }
    }
    let mut subdivided_uv = Vec::with_capacity(clipped_tris_uv.len());
    for tri in clipped_tris_uv {
        subdivide_tri_uv(tri, 0.25, MAX_SUBDIV_DEPTH, &mut subdivided_uv);
    }
    let (vertices, indices) =
        project_bridge_triangles(zoom, x, y, anchor_geo, &subdivided_uv, radius_meters);
    (subdivided_uv, vertices, indices)
}

fn append_polygon_bridge(seg: &MvtBridgeSegment, out_tris_uv: &mut Vec<[[f64; 2]; 3]>) {
    let mut ring = clean_ring(&seg.points);
    if ring.len() < 3 {
        return;
    }
    if signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let inv = 1.0 / seg.extent.max(1.0);
    for [a, b, c] in ear_clip_polygon(&ring) {
        let clipped = clip_triangle_to_unit_box([
            [a[0] * inv, a[1] * inv],
            [b[0] * inv, b[1] * inv],
            [c[0] * inv, c[1] * inv],
        ]);
        if clipped.len() >= 3
            && let Some(&v0) = clipped.first()
        {
            for idx in 1..clipped.len().saturating_sub(1) {
                if let (Some(&v1), Some(&v2)) = (clipped.get(idx), clipped.get(idx.wrapping_add(1)))
                {
                    out_tris_uv.push([v0, v1, v2]);
                }
            }
        }
    }
}

fn append_polyline_bridge(
    seg: &MvtBridgeSegment,
    uv_per_m: f64,
    out_tris_uv: &mut Vec<[[f64; 2]; 3]>,
) {
    let inv = 1.0 / seg.extent.max(1.0);
    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(seg.points.len());
    for &p in &seg.points {
        let uv = [p[0] * inv, p[1] * inv];
        if pts
            .last()
            .is_some_and(|prev| (prev[0] - uv[0]).hypot(prev[1] - uv[1]) < 1e-7)
        {
            continue;
        }
        pts.push(uv);
    }
    if pts.len() < 2 {
        return;
    }
    extend_ends(&mut pts, ABUTMENT_EXTEND_M * uv_per_m);

    let half_w = seg.half_width_m * uv_per_m;
    let mut tangents = Vec::with_capacity(pts.len().saturating_sub(1));
    for win in pts.windows(2) {
        if let [a, b] = win
            && let Some(dir) = unit_dir(a[0], a[1], b[0], b[1])
        {
            tangents.push(dir);
        }
    }
    if tangents.is_empty() || tangents.len().saturating_add(1) != pts.len() {
        return;
    }

    let (mut left_pts, mut right_pts) =
        (Vec::with_capacity(pts.len()), Vec::with_capacity(pts.len()));
    for (idx, &p) in pts.iter().enumerate() {
        let offset = miter_offset(&tangents, idx, half_w);
        left_pts.push([p[0] - offset[0], p[1] - offset[1]]);
        right_pts.push([p[0] + offset[0], p[1] + offset[1]]);
    }

    for i in 0..pts.len().saturating_sub(1) {
        if let (Some(&l0), Some(&r0), Some(&r1), Some(&l1)) = (
            left_pts.get(i),
            right_pts.get(i),
            right_pts.get(i.wrapping_add(1)),
            left_pts.get(i.wrapping_add(1)),
        ) {
            push_clipped_tri([l0, r0, r1], out_tris_uv);
            push_clipped_tri([l0, r1, l1], out_tris_uv);
        }
    }
}

fn extend_ends(pts: &mut [[f64; 2]], extend_uv: f64) {
    if let (Some(&p0), Some(&p1)) = (pts.first(), pts.get(1))
        && let Some(d) = unit_dir(p1[0], p1[1], p0[0], p0[1])
        && let Some(first) = pts.first_mut()
    {
        *first = [p0[0] + d[0] * extend_uv, p0[1] + d[1] * extend_uv];
    }
    let len = pts.len();
    if len >= 2
        && let (Some(&pa), Some(&pb)) = (
            pts.get(len.saturating_sub(2)),
            pts.get(len.saturating_sub(1)),
        )
        && let Some(d) = unit_dir(pa[0], pa[1], pb[0], pb[1])
        && let Some(last) = pts.last_mut()
    {
        *last = [pb[0] + d[0] * extend_uv, pb[1] + d[1] * extend_uv];
    }
}

fn miter_offset(tangents: &[[f64; 2]], idx: usize, half_w: f64) -> [f64; 2] {
    let n_prev = idx
        .checked_sub(1)
        .and_then(|k| tangents.get(k))
        .map(|t| [-t[1], t[0]]);
    let n_next = tangents.get(idx).map(|t| [-t[1], t[0]]);
    match (n_prev, n_next) {
        (Some(a), Some(b)) => {
            let sx = a[0] + b[0];
            let sy = a[1] + b[1];
            let slen = sx.hypot(sy);
            if slen < 1e-6 {
                [b[0] * half_w, b[1] * half_w]
            } else {
                let m = [sx / slen, sy / slen];
                let scale = (1.0 / (m[0] * b[0] + m[1] * b[1]).max(0.35)).min(2.6);
                [m[0] * half_w * scale, m[1] * half_w * scale]
            }
        }
        (Some(n), None) | (None, Some(n)) => [n[0] * half_w, n[1] * half_w],
        (None, None) => [0.0, 0.0],
    }
}

fn push_clipped_tri(tri: [[f64; 2]; 3], out_tris_uv: &mut Vec<[[f64; 2]; 3]>) {
    let clipped = clip_triangle_to_unit_box(tri);
    if clipped.len() >= 3
        && let Some(&v0) = clipped.first()
    {
        for idx in 1..clipped.len().saturating_sub(1) {
            if let (Some(&v1), Some(&v2)) = (clipped.get(idx), clipped.get(idx.wrapping_add(1))) {
                out_tris_uv.push([v0, v1, v2]);
            }
        }
    }
}

fn unit_dir(ax: f64, ay: f64, bx: f64, by: f64) -> Option<[f64; 2]> {
    let dx = bx - ax;
    let dy = by - ay;
    let len = dx.hypot(dy);
    (len > 1e-12).then_some([dx / len, dy / len])
}

fn project_bridge_triangles(
    zoom: u8,
    x: u32,
    y: u32,
    anchor_geo: Geodetic,
    subdivided_uv: &[[[f64; 2]; 3]],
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
            shore_dist_m: 0.0,
        });
        vertices.push(WaterVertex {
            position: p1,
            shore_dist_m: 0.0,
        });
        vertices.push(WaterVertex {
            position: p2,
            shore_dist_m: 0.0,
        });
        indices.push(base);
        indices.push(base.wrapping_add(1));
        indices.push(base.wrapping_add(2));
    }
    (vertices, indices)
}
