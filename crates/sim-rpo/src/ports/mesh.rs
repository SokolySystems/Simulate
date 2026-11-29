//! Procedural triangle mesh accumulator for reusable docking port `.usda` geometry.

use glam::DVec3;

/// Triangle mesh accumulator for `.usda` `UsdGeomMesh` prims.
#[derive(Default)]
pub(super) struct TriMeshBuilder {
    pub(super) points: Vec<DVec3>,
    pub(super) normals: Vec<DVec3>,
    pub(super) indices: Vec<[usize; 3]>,
}

impl TriMeshBuilder {
    pub(super) fn add_tri(&mut self, a: DVec3, b: DVec3, c: DVec3) {
        let n_raw = (b - a).cross(c - a);
        let n_sq = n_raw.length_squared();
        let n = if n_sq > 1.0e-18 {
            n_raw / libm::sqrt(n_sq)
        } else {
            DVec3::Y
        };
        let base = self.points.len();
        self.points.extend_from_slice(&[a, b, c]);
        self.normals.extend_from_slice(&[n, n, n]);
        self.indices
            .push([base, base.wrapping_add(1), base.wrapping_add(2)]);
    }

    pub(super) fn add_quad(&mut self, a: DVec3, b: DVec3, c: DVec3, d: DVec3) {
        self.add_tri(a, b, c);
        self.add_tri(a, c, d);
    }

    /// Revolves a closed `(radius, y)` polyline around `+Y` to create a watertight ring/collar.
    pub(super) fn add_revolved_profile(&mut self, profile: &[(f64, f64)], segments: usize) {
        let n_pts = profile.len();
        if n_pts < 2 || segments < 3 {
            return;
        }
        let tau = core::f64::consts::TAU;
        for seg in 0..segments {
            let a0 = tau * (seg as f64) / (segments as f64);
            let a1 = tau * ((seg.wrapping_add(1)) as f64) / (segments as f64);
            let (s0, c0) = libm::sincos(a0);
            let (s1, c1) = libm::sincos(a1);
            for idx in 0..n_pts {
                let next = (idx.wrapping_add(1)) % n_pts;
                let Some(&(r0, y0)) = profile.get(idx) else {
                    continue;
                };
                let Some(&(r1, y1)) = profile.get(next) else {
                    continue;
                };
                let p00 = DVec3::new(r0 * c0, y0, r0 * s0);
                let p01 = DVec3::new(r0 * c1, y0, r0 * s1);
                let p11 = DVec3::new(r1 * c1, y1, r1 * s1);
                let p10 = DVec3::new(r1 * c0, y1, r1 * s0);
                self.add_quad(p00, p01, p11, p10);
            }
        }
    }

    /// Adds an oriented rectangular box with half-extents `(hx, hy, hz)` along `(ux, uy, uz)`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_oriented_box(
        &mut self,
        center: DVec3,
        ux: DVec3,
        uy: DVec3,
        uz: DVec3,
        hx: f64,
        hy: f64,
        hz: f64,
    ) {
        let vx = ux * hx;
        let vy = uy * hy;
        let vz = uz * hz;
        let c = |sx: f64, sy: f64, sz: f64| center + vx * sx + vy * sy + vz * sz;
        let p000 = c(-1.0, -1.0, -1.0);
        let p100 = c(1.0, -1.0, -1.0);
        let p110 = c(1.0, 1.0, -1.0);
        let p010 = c(-1.0, 1.0, -1.0);
        let p001 = c(-1.0, -1.0, 1.0);
        let p101 = c(1.0, -1.0, 1.0);
        let p111 = c(1.0, 1.0, 1.0);
        let p011 = c(-1.0, 1.0, 1.0);
        self.add_quad(p100, p110, p111, p101);
        self.add_quad(p001, p011, p010, p000);
        self.add_quad(p010, p011, p111, p110);
        self.add_quad(p000, p100, p101, p001);
        self.add_quad(p001, p101, p111, p011);
        self.add_quad(p000, p010, p110, p100);
    }

    /// Adds a capped cylindrical strut connecting `p0` to `p1`.
    pub(super) fn add_tube_between(&mut self, p0: DVec3, p1: DVec3, radius: f64, segments: usize) {
        let axis = p1 - p0;
        let len_sq = axis.length_squared();
        if len_sq <= 1.0e-12 || segments < 3 {
            return;
        }
        let u = axis / libm::sqrt(len_sq);
        let seed = if u.y.abs() < 0.9 { DVec3::Y } else { DVec3::X };
        let t_raw = u.cross(seed);
        let t = t_raw / libm::sqrt(t_raw.length_squared());
        let b = u.cross(t);
        let tau = core::f64::consts::TAU;
        for seg in 0..segments {
            let a0 = tau * (seg as f64) / (segments as f64);
            let a1 = tau * ((seg.wrapping_add(1)) as f64) / (segments as f64);
            let (s0, c0) = libm::sincos(a0);
            let (s1, c1) = libm::sincos(a1);
            let o0 = (t * c0 + b * s0) * radius;
            let o1 = (t * c1 + b * s1) * radius;
            self.add_quad(p0 + o0, p0 + o1, p1 + o1, p1 + o0);
            self.add_tri(p0, p0 + o1, p0 + o0);
            self.add_tri(p1, p1 + o0, p1 + o1);
        }
    }

    /// Adds a sculpted trapezoidal docking guide petal with beveled edges.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_trapezoidal_petal(
        &mut self,
        azimuth_rad: f64,
        r_base_out: f64,
        r_tip_out: f64,
        y_base: f64,
        y_tip: f64,
        half_w_base: f64,
        half_w_tip: f64,
        thickness: f64,
        chamfer: f64,
    ) {
        let (sa, ca) = libm::sincos(azimuth_rad);
        let tan = DVec3::new(-sa, 0.0, ca);
        let pt = |r: f64, y: f64, w: f64| DVec3::new(r * ca + w * tan.x, y, r * sa + w * tan.z);
        let r_base_in = r_base_out - thickness;
        let r_tip_in = r_tip_out - thickness * 0.85;
        let ob0 = pt(r_base_out, y_base, -half_w_base);
        let ob1 = pt(r_base_out, y_base, half_w_base);
        let ot0 = pt(r_tip_out, y_tip, -(half_w_tip - chamfer));
        let ot1 = pt(r_tip_out, y_tip, half_w_tip - chamfer);
        let ib0 = pt(r_base_in, y_base, -half_w_base * 0.90);
        let ib1 = pt(r_base_in, y_base, half_w_base * 0.90);
        let it0 = pt(r_tip_in, y_tip, -(half_w_tip - chamfer) * 0.85);
        let it1 = pt(r_tip_in, y_tip, (half_w_tip - chamfer) * 0.85);
        self.add_quad(ob0, ob1, ot1, ot0);
        self.add_quad(ib0, it0, it1, ib1);
        self.add_quad(ob0, ot0, it0, ib0);
        self.add_quad(ob1, ib1, it1, ot1);
        self.add_quad(ot0, ot1, it1, it0);
        self.add_quad(ob0, ib0, ib1, ob1);
    }
}
