//! High-fidelity NASA STS-125 Soft Capture Mechanism (`SCM`) geometry helpers
//! for the reusable `54"` LIDS Passive docking port `.usda` generator.

use core::f64::consts::TAU;

use glam::DVec3;

use super::mesh::TriMeshBuilder;
use super::spec::LIDS_54_PITCH_DIAMETER_M;
use super::usda_geom::{MAT_DARK_ANODIZED, UsdaMaterialSpec, UsdaWriter};

const R_PITCH_M: f64 = 0.5 * LIDS_54_PITCH_DIAMETER_M;

pub(super) const MAT_SCM_WHITE_THERMAL: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatScmWhiteThermal",
    diffuse_rgb: [0.86, 0.87, 0.89],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.12,
    roughness: 0.38,
};

pub(super) const MAT_SCM_MACHINED_AL: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatScmMachinedAl",
    diffuse_rgb: [0.72, 0.74, 0.77],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.78,
    roughness: 0.32,
};

pub(super) const MAT_SILVER_MLI: UsdaMaterialSpec = UsdaMaterialSpec {
    name: "MatSilverMliFoil",
    diffuse_rgb: [0.82, 0.84, 0.87],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.88,
    roughness: 0.24,
};

pub(super) fn emit_passive_scm_structure(w: &mut UsdaWriter, root: &str) {
    emit_passive_ring_and_bores(w, root);
    emit_passive_strikers(w, root);
    emit_passive_guide_petals(w, root);
    emit_passive_y_truss(w, root);
    emit_passive_berthing_clamps(w, root);
    emit_passive_mli_and_harness(w, root);
}

pub(super) fn add_oriented_tri(
    mesh: &mut TriMeshBuilder,
    p0: DVec3,
    p1: DVec3,
    p2: DVec3,
    exp_n: DVec3,
) {
    if (p1 - p0).cross(p2 - p0).dot(exp_n) >= 0.0 {
        mesh.add_tri(p0, p1, p2);
    } else {
        mesh.add_tri(p0, p2, p1);
    }
}

pub(super) fn add_oriented_quad(
    mesh: &mut TriMeshBuilder,
    p0: DVec3,
    p1: DVec3,
    p2: DVec3,
    p3: DVec3,
    exp_n: DVec3,
) {
    if (p1 - p0).cross(p2 - p0).dot(exp_n) >= 0.0 {
        mesh.add_quad(p0, p1, p2, p3);
    } else {
        mesh.add_quad(p0, p3, p2, p1);
    }
}

fn add_disk_y(
    mesh: &mut TriMeshBuilder,
    cx: f64,
    cz: f64,
    radius: f64,
    y_bot: f64,
    y_top: f64,
    segments: usize,
) {
    let c_bot = DVec3::new(cx, y_bot, cz);
    let c_top = DVec3::new(cx, y_top, cz);
    for seg in 0..segments {
        let a0 = TAU * (seg as f64) / (segments as f64);
        let a1 = TAU * ((seg.wrapping_add(1)) as f64) / (segments as f64);
        let (s0, c0) = libm::sincos(a0);
        let (s1, c1) = libm::sincos(a1);
        let (sm, cm) = libm::sincos(0.5 * (a0 + a1));
        let p0b = DVec3::new(cx + radius * c0, y_bot, cz + radius * s0);
        let p1b = DVec3::new(cx + radius * c1, y_bot, cz + radius * s1);
        let p0t = DVec3::new(cx + radius * c0, y_top, cz + radius * s0);
        let p1t = DVec3::new(cx + radius * c1, y_top, cz + radius * s1);
        add_oriented_tri(mesh, c_bot, p0b, p1b, DVec3::NEG_Y);
        add_oriented_tri(mesh, c_top, p1t, p0t, DVec3::Y);
        add_oriented_quad(mesh, p0b, p0t, p1t, p1b, DVec3::new(cm, 0.0, sm));
    }
}

fn emit_passive_ring_and_bores(w: &mut UsdaWriter, root: &str) {
    let mut ring = TriMeshBuilder::default();
    // CW profile in (r, y) yields outward normals in TriMeshBuilder::add_revolved_profile.
    ring.add_revolved_profile(
        &[
            (0.605, -0.240),
            (0.605, -0.148),
            (0.613, -0.140),
            (0.767, -0.140),
            (0.775, -0.148),
            (0.775, -0.215),
            (0.762, -0.220),
            (0.762, -0.240),
        ],
        56,
    );
    let mut bores = TriMeshBuilder::default();
    for k in 0..3_u32 {
        let ang_tab = (f64::from(k) * 120.0).to_radians();
        let (st, ct) = libm::sincos(ang_tab);
        let rad = DVec3::new(ct, 0.0, st);
        let tan = DVec3::new(-st, 0.0, ct);
        ring.add_oriented_box(
            rad * 0.785 + DVec3::new(0.0, -0.195, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.026,
            0.055,
            0.032,
        );
        bores.add_oriented_box(
            rad * 0.808 + DVec3::new(0.0, -0.195, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.010,
            0.038,
            0.020,
        );
        let ang_bore = (f64::from(k) * 120.0 + 110.0).to_radians();
        let (sb, cb) = libm::sincos(ang_bore);
        for d_r in [-0.020_f64, 0.020_f64] {
            let rr = R_PITCH_M + d_r;
            add_disk_y(&mut bores, rr * cb, rr * sb, 0.011, -0.142, -0.138, 12);
        }
    }
    w.emit_mesh("PassiveStructuralRing", root, &MAT_SCM_WHITE_THERMAL, &ring);
    w.emit_mesh("RingFastenerBores", root, &MAT_DARK_ANODIZED, &bores);
}

fn emit_passive_strikers(w: &mut UsdaWriter, root: &str) {
    let mut strikers = TriMeshBuilder::default();
    for k in 0..3_u32 {
        let ang = (f64::from(k) * 120.0 + 30.0).to_radians();
        let (sa, ca) = libm::sincos(ang);
        let cx = R_PITCH_M * ca;
        let cz = R_PITCH_M * sa;
        add_disk_y(&mut strikers, cx, cz, 0.055, -0.142, -0.136, 20);
        add_disk_y(&mut strikers, cx, cz, 0.044, -0.1365, -0.134, 20);
    }
    w.emit_mesh("StrikerPlates", root, &MAT_SCM_MACHINED_AL, &strikers);
}

fn petal_ring_pt(ca: f64, sa: f64, tan: DVec3, u: f64, t: f64, side_sign: f64) -> DVec3 {
    let r_mid = 0.618 + (0.500 - 0.618) * u;
    let y = (-0.175 * (1.0 - u)).min(0.0);
    let thick_r = 0.030 - 0.010 * u.clamp(0.0, 1.0);
    let r = r_mid + side_sign * 0.5 * thick_r;
    DVec3::new(r * ca + t * tan.x, y, r * sa + t * tan.z)
}

fn add_hollow_petal(petals: &mut TriMeshBuilder, ribs: &mut TriMeshBuilder, ang_deg: f64) {
    let ang = ang_deg.to_radians();
    let (sa, ca) = libm::sincos(ang);
    let rad = DVec3::new(ca, 0.0, sa);
    let tan = DVec3::new(-sa, 0.0, ca);
    let n_out = DVec3::new(0.175 * ca, 0.118, 0.175 * sa).normalize();
    let stations: [(f64, f64, f64, f64); 15] = [
        (0.88, -0.056, 0.80, -0.024),
        (0.96, -0.036, 0.84, -0.013),
        (1.00, 0.000, 0.85, 0.000),
        (0.96, 0.036, 0.84, 0.013),
        (0.88, 0.056, 0.80, 0.024),
        (0.54, 0.122, 0.54, 0.068),
        (0.18, 0.188, 0.22, 0.118),
        (-0.14, 0.214, 0.06, 0.112),
        (-0.35, 0.155, 0.05, 0.072),
        (-0.35, 0.055, 0.08, 0.028),
        (-0.35, -0.055, 0.08, -0.028),
        (-0.35, -0.155, 0.05, -0.072),
        (-0.14, -0.214, 0.06, -0.112),
        (0.18, -0.188, 0.22, -0.118),
        (0.54, -0.122, 0.54, -0.068),
    ];
    let c_win = petal_ring_pt(ca, sa, tan, 0.42, 0.0, 0.0);
    for (idx, s0) in stations.iter().enumerate() {
        let s1 = stations
            .get((idx.wrapping_add(1)) % stations.len())
            .copied()
            .unwrap_or(*s0);
        let oo0 = petal_ring_pt(ca, sa, tan, s0.0, s0.1, 1.0);
        let oi0 = petal_ring_pt(ca, sa, tan, s0.0, s0.1, -1.0);
        let oo1 = petal_ring_pt(ca, sa, tan, s1.0, s1.1, 1.0);
        let oi1 = petal_ring_pt(ca, sa, tan, s1.0, s1.1, -1.0);
        let io0 = petal_ring_pt(ca, sa, tan, s0.2, s0.3, 1.0);
        let ii0 = petal_ring_pt(ca, sa, tan, s0.2, s0.3, -1.0);
        let io1 = petal_ring_pt(ca, sa, tan, s1.2, s1.3, 1.0);
        let ii1 = petal_ring_pt(ca, sa, tan, s1.2, s1.3, -1.0);
        add_oriented_quad(petals, oo0, oo1, io1, io0, n_out);
        add_oriented_quad(petals, oi0, ii0, ii1, oi1, -n_out);
        add_oriented_quad(petals, oo0, oi0, oi1, oo1, 0.5 * (oo0 + oo1) - c_win);
        add_oriented_quad(petals, io0, io1, ii1, ii0, c_win - 0.5 * (io0 + io1));
    }
    add_petal_gussets_and_ribs(petals, ribs, ca, sa, rad, tan, n_out);
}

fn add_petal_gussets_and_ribs(
    petals: &mut TriMeshBuilder,
    ribs: &mut TriMeshBuilder,
    ca: f64,
    sa: f64,
    rad: DVec3,
    tan: DVec3,
    n_out: DVec3,
) {
    for s_t in [-1.0_f64, 1.0_f64] {
        let g_c = petal_ring_pt(ca, sa, tan, -0.18, s_t * 0.175, 0.9);
        petals.add_oriented_box(g_c, rad, DVec3::Y, tan, 0.022, 0.042, 0.036);
        ribs.add_tube_between(g_c + rad * 0.018, g_c + rad * 0.030, 0.009, 6);
        for (t_b, t_t) in [(0.185_f64, 0.072_f64), (0.125, 0.042)] {
            let p_b = petal_ring_pt(ca, sa, tan, 0.05, s_t * t_b, 1.0) + n_out * 0.004;
            let p_t = petal_ring_pt(ca, sa, tan, 0.76, s_t * t_t, 1.0) + n_out * 0.004;
            ribs.add_tube_between(p_b, p_t, 0.0055, 6);
        }
        for u_cross in [0.14_f64, 0.32, 0.50, 0.68] {
            let frac = (u_cross - 0.05) / 0.71;
            let t_o = s_t * (0.185 + (0.072 - 0.185) * frac);
            let t_i = s_t * (0.125 + (0.042 - 0.125) * frac);
            let pc0 = petal_ring_pt(ca, sa, tan, u_cross, t_o, 1.0) + n_out * 0.004;
            let pc1 = petal_ring_pt(ca, sa, tan, u_cross, t_i, 1.0) + n_out * 0.004;
            ribs.add_tube_between(pc0, pc1, 0.005, 6);
        }
    }
}

fn emit_passive_guide_petals(w: &mut UsdaWriter, root: &str) {
    let mut petals = TriMeshBuilder::default();
    let mut ribs = TriMeshBuilder::default();
    for k in 0..3_u32 {
        add_hollow_petal(&mut petals, &mut ribs, f64::from(k) * 120.0 + 60.0);
    }
    w.emit_mesh("GuidePetals", root, &MAT_SCM_WHITE_THERMAL, &petals);
    w.emit_mesh("GuidePetalRibs", root, &MAT_SCM_MACHINED_AL, &ribs);
}

fn emit_passive_y_truss(w: &mut UsdaWriter, root: &str) {
    let mut truss = TriMeshBuilder::default();
    truss.add_revolved_profile(
        &[
            (0.625, -0.278),
            (0.625, -0.240),
            (0.765, -0.240),
            (0.765, -0.278),
        ],
        48,
    );
    for k in 0..3_u32 {
        let a0 = (90.0 + f64::from(k) * 120.0).to_radians();
        let a1 = (90.0 + f64::from(k.wrapping_add(1)) * 120.0).to_radians();
        let p0 = DVec3::new(0.915 * libm::cos(a0), -0.525, 0.915 * libm::sin(a0));
        let p1 = DVec3::new(0.915 * libm::cos(a1), -0.525, 0.915 * libm::sin(a1));
        let b_dir = (p1 - p0).normalize();
        let b_out = b_dir.cross(DVec3::Y).normalize();
        let b_mid = 0.5 * (p0 + p1);
        let b_len = (p1 - p0).length();
        for y_c in [-0.555_f64, -0.485] {
            truss.add_oriented_box(
                DVec3::new(b_mid.x, y_c, b_mid.z),
                b_dir,
                DVec3::Y,
                b_out,
                0.44 * b_len,
                0.016,
                0.036,
            );
        }
        for frac in [-0.32_f64, -0.10, 0.10, 0.32] {
            let wp = b_mid + b_dir * (frac * b_len);
            truss.add_oriented_box(
                DVec3::new(wp.x, -0.520, wp.z),
                b_dir,
                DVec3::Y,
                b_out,
                0.022,
                0.032,
                0.032,
            );
        }
        add_y_truss_riser_arm(&mut truss, 90.0 + f64::from(k) * 120.0);
    }
    w.emit_mesh("RadialGussets", root, &MAT_SCM_WHITE_THERMAL, &truss);
}

fn add_y_truss_riser_arm(truss: &mut TriMeshBuilder, ang_deg: f64) {
    let ang = ang_deg.to_radians();
    let (sa, ca) = libm::sincos(ang);
    let rad = DVec3::new(ca, 0.0, sa);
    let tan = DVec3::new(-sa, 0.0, ca);
    for s_t in [-0.075_f64, 0.075] {
        truss.add_oriented_box(
            rad * 0.90 + DVec3::new(0.0, -0.275, 0.0) + tan * s_t,
            rad,
            DVec3::Y,
            tan,
            0.22,
            0.018,
            0.020,
        );
        truss.add_oriented_box(
            rad * 0.92 + DVec3::new(0.0, -0.545, 0.0) + tan * s_t,
            rad,
            DVec3::Y,
            tan,
            0.24,
            0.020,
            0.022,
        );
        for rr in [0.71_f64, 0.88, 1.08] {
            truss.add_oriented_box(
                rad * rr + DVec3::new(0.0, -0.41, 0.0) + tan * s_t,
                rad,
                DVec3::Y,
                tan,
                0.024,
                0.135,
                0.020,
            );
        }
    }
    truss.add_oriented_box(
        rad * 0.71 + DVec3::new(0.0, -0.28, 0.0),
        rad,
        DVec3::Y,
        tan,
        0.040,
        0.025,
        0.095,
    );
    truss.add_oriented_box(
        rad * 1.10 + DVec3::new(0.0, -0.52, 0.0),
        rad,
        DVec3::Y,
        tan,
        0.045,
        0.045,
        0.095,
    );
    for d_ang in [-26.0_f64, 26.0] {
        let (ds, dc) = libm::sincos((ang_deg + d_ang).to_radians());
        let p_ring = DVec3::new(0.70 * dc, -0.265, 0.70 * ds);
        let p_node = rad * 0.92
            + DVec3::new(0.0, -0.520, 0.0)
            + tan * if d_ang > 0.0 { 0.065 } else { -0.065 };
        truss.add_tube_between(p_ring, p_node, 0.022, 10);
    }
}

fn emit_passive_berthing_clamps(w: &mut UsdaWriter, root: &str) {
    let mut clamps = TriMeshBuilder::default();
    let mut clamp_hw = TriMeshBuilder::default();
    for k in 0..3_u32 {
        let ang = (90.0 + f64::from(k) * 120.0).to_radians();
        let (sa, ca) = libm::sincos(ang);
        let rad = DVec3::new(ca, 0.0, sa);
        let tan = DVec3::new(-sa, 0.0, ca);
        clamps.add_oriented_box(
            rad * 1.20 + DVec3::new(0.0, -0.495, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.085,
            0.072,
            0.082,
        );
        for s_t in [-0.065_f64, 0.065] {
            clamps.add_oriented_box(
                rad * 1.28 + DVec3::new(0.0, -0.555, 0.0) + tan * s_t,
                rad,
                DVec3::Y,
                tan,
                0.068,
                0.048,
                0.020,
            );
            clamp_hw.add_oriented_box(
                rad * 1.31 + DVec3::new(0.0, -0.575, 0.0) + tan * (s_t * 0.78),
                rad,
                DVec3::Y,
                tan,
                0.042,
                0.032,
                0.014,
            );
        }
        let pin_c = rad * 1.30 + DVec3::new(0.0, -0.565, 0.0);
        clamp_hw.add_tube_between(pin_c - tan * 0.105, pin_c + tan * 0.105, 0.021, 10);
        clamp_hw.add_oriented_box(
            rad * 1.26 + DVec3::new(0.0, -0.590, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.055,
            0.016,
            0.088,
        );
        clamp_hw.add_tube_between(
            rad * 1.16 + DVec3::new(0.0, -0.420, 0.0),
            rad * 1.21 + DVec3::new(0.0, -0.375, 0.0),
            0.022,
            6,
        );
        clamp_hw.add_tube_between(
            rad * 1.12 + DVec3::new(0.0, -0.47, 0.0),
            rad * 1.28 + DVec3::new(0.0, -0.54, 0.0),
            0.014,
            8,
        );
    }
    w.emit_mesh("TrunnionBrackets", root, &MAT_SCM_WHITE_THERMAL, &clamps);
    w.emit_mesh(
        "BerthingClampHardware",
        root,
        &MAT_SCM_MACHINED_AL,
        &clamp_hw,
    );
}

fn emit_passive_mli_and_harness(w: &mut UsdaWriter, root: &str) {
    let mut mli = TriMeshBuilder::default();
    let ang_b = 317.0_f64.to_radians();
    let (sb, cb) = libm::sincos(ang_b);
    let rad = DVec3::new(cb, 0.0, sb);
    let tan = DVec3::new(-sb, 0.0, cb);
    mli.add_oriented_box(
        rad * 1.04 + DVec3::new(0.0, -0.465, 0.0),
        rad,
        DVec3::Y,
        tan,
        0.085,
        0.095,
        0.115,
    );
    w.emit_mesh("SilverMliBox", root, &MAT_SILVER_MLI, &mli);

    let mut harness = TriMeshBuilder::default();
    let p_box = rad * 0.98 + DVec3::new(0.0, -0.42, 0.0);
    let (s1, c1) = libm::sincos(312.0_f64.to_radians());
    let (s2, c2) = libm::sincos(305.0_f64.to_radians());
    let p_mid = DVec3::new(0.86 * c1, -0.36, 0.86 * s1);
    let p_end = DVec3::new(0.75 * c2, -0.27, 0.75 * s2);
    harness.add_tube_between(p_box, p_mid, 0.015, 8);
    harness.add_tube_between(p_mid, p_end, 0.015, 8);
    for ang_deg in [90.0_f64, 210.0] {
        let (sa0, ca0) = libm::sincos((ang_deg + 4.0).to_radians());
        let (sa1, ca1) = libm::sincos((ang_deg + 10.0).to_radians());
        let q0 = DVec3::new(1.16 * ca0, -0.54, 1.16 * sa0);
        let q1 = DVec3::new(0.95 * ca1, -0.46, 0.95 * sa1);
        let q2 = DVec3::new(0.75 * ca1, -0.27, 0.75 * sa1);
        harness.add_tube_between(q0, q1, 0.014, 8);
        harness.add_tube_between(q1, q2, 0.014, 8);
    }
    w.emit_mesh("HarnessRouting", root, &MAT_SCM_WHITE_THERMAL, &harness);
}
