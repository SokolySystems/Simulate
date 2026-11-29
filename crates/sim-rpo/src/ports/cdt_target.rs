//! Reusable OpenUSD (`.usda`) generator for the NASA IDSS IDD Sec. 3.5 /
//! STS-125 SCRS 3D Centerline Docking Target (`CDT`) standoff cross assembly.

use glam::DVec3;

use super::mesh::TriMeshBuilder;
use super::usda_geom::{
    MAT_DARK_ANODIZED, MAT_RETROREFLECTOR, MAT_TARGET_BLACK, MAT_TARGET_WHITE, UsdaWriter,
    sanitize_prim_name,
};

const BACKPLATE_HALF_W_M: f64 = 0.190;
const BACKPLATE_HALF_H_M: f64 = 0.170;
const CORNER_RETRO_OFFSET_M: f64 = 0.125;
const STANDOFF_HEIGHT_M: f64 = 0.180;
const CROSS_HALF_SPAN_M: f64 = 0.080;

/// Generates a standalone reusable NASA IDSS Sec. 3.5 / STS-125 Centerline Docking Target
/// (`CDT`) OpenUSD `.usda` stage with `DockingReference` at `[0, 0, 0]`, `upAxis = "Y"`,
/// `metersPerUnit = 1`, and optical face + standoff cross facing `-Y` toward the incoming chaser.
#[must_use]
pub fn generate_cdt_standoff_target_usda(prim_name: &str) -> String {
    let root = sanitize_prim_name(prim_name, "CdtStandoffTarget");
    let mut w = UsdaWriter::new(
        &root,
        "NASA IDSS IDD Sec. 3.5 Centerline Docking Target (CDT) 3D Standoff Cross",
    );
    w.open_xform(&root, None);
    w.emit_materials(
        &root,
        &[
            MAT_TARGET_BLACK,
            MAT_TARGET_WHITE,
            MAT_DARK_ANODIZED,
            MAT_RETROREFLECTOR,
        ],
    );
    w.emit_docking_reference();
    append_cdt_standoff_geometries(&mut w, &root, DVec3::ZERO, -1.0);
    w.close();
    w.finish()
}

/// Appends the 3D CDT standoff cross, optical backplate, reticle rings, and 5 retroreflectors
/// into an active [`UsdaWriter`] stage facing `outward_y_sign` (`-1.0` for `-Y`, `+1.0` for `+Y`).
pub(super) fn append_cdt_standoff_geometries(
    w: &mut UsdaWriter,
    root: &str,
    origin: DVec3,
    outward_y_sign: f64,
) {
    let sign = if outward_y_sign < 0.0 { -1.0 } else { 1.0 };
    emit_cdt_backplate_and_rim(w, root, origin, sign);
    emit_cdt_reticle_and_crosshairs(w, root, origin, sign);
    emit_cdt_standoff_cross_and_retros(w, root, origin, sign);
}

fn cdt_pt(origin: DVec3, sign: f64, x: f64, outward_d: f64, z: f64) -> DVec3 {
    origin + DVec3::new(x, sign * outward_d, z)
}

fn add_axis_box(mesh: &mut TriMeshBuilder, center: DVec3, hx: f64, hy: f64, hz: f64) {
    mesh.add_oriented_box(center, DVec3::X, DVec3::Y, DVec3::Z, hx, hy, hz);
}

fn emit_cdt_backplate_and_rim(w: &mut UsdaWriter, root: &str, origin: DVec3, sign: f64) {
    let mut backplate = TriMeshBuilder::default();
    let p = cdt_pt(origin, sign, 0.0, -0.007, 0.0);
    add_axis_box(
        &mut backplate,
        p,
        BACKPLATE_HALF_W_M,
        0.007,
        BACKPLATE_HALF_H_M,
    );
    w.emit_mesh("CdtBackplate", root, &MAT_TARGET_BLACK, &backplate);

    let mut frame = TriMeshBuilder::default();
    let bar_w = 0.018;
    let hw = 0.5 * bar_w;
    for s in [-1.0_f64, 1.0_f64] {
        let pz = cdt_pt(origin, sign, 0.0, -0.006, s * (BACKPLATE_HALF_H_M + hw));
        add_axis_box(&mut frame, pz, BACKPLATE_HALF_W_M + bar_w, 0.008, hw);
        let px = cdt_pt(origin, sign, s * (BACKPLATE_HALF_W_M + hw), -0.006, 0.0);
        add_axis_box(&mut frame, px, hw, 0.008, BACKPLATE_HALF_H_M);
    }
    w.emit_mesh("CdtPerimeterFrame", root, &MAT_TARGET_WHITE, &frame);

    let mut bezel = TriMeshBuilder::default();
    let bz = 0.006;
    let hbz = 0.5 * bz;
    for s in [-1.0_f64, 1.0_f64] {
        let pz = cdt_pt(
            origin,
            sign,
            0.0,
            -0.009,
            s * (BACKPLATE_HALF_H_M + bar_w + hbz),
        );
        add_axis_box(&mut bezel, pz, BACKPLATE_HALF_W_M + bar_w + bz, 0.007, hbz);
        let px = cdt_pt(
            origin,
            sign,
            s * (BACKPLATE_HALF_W_M + bar_w + hbz),
            -0.009,
            0.0,
        );
        add_axis_box(&mut bezel, px, hbz, 0.007, BACKPLATE_HALF_H_M + bar_w);
    }
    w.emit_mesh("CdtFrameBezel", root, &MAT_DARK_ANODIZED, &bezel);
}

fn emit_cdt_reticle_and_crosshairs(w: &mut UsdaWriter, root: &str, origin: DVec3, sign: f64) {
    let mut reticle = TriMeshBuilder::default();
    let c = cdt_pt(origin, sign, 0.0, 0.001, 0.0);
    add_axis_box(&mut reticle, c, 0.155, 0.001, 0.002);
    add_axis_box(&mut reticle, c, 0.002, 0.001, 0.140);
    for tick in [0.04, 0.08, 0.12, 0.15] {
        for s in [-1.0_f64, 1.0_f64] {
            let tx = cdt_pt(origin, sign, s * tick, 0.001, 0.0);
            add_axis_box(&mut reticle, tx, 0.0015, 0.001, 0.009);
        }
    }
    for tick in [0.04, 0.08, 0.12] {
        for s in [-1.0_f64, 1.0_f64] {
            let tz = cdt_pt(origin, sign, 0.0, 0.001, s * tick);
            add_axis_box(&mut reticle, tz, 0.009, 0.001, 0.0015);
        }
    }
    add_flat_annulus(&mut reticle, origin, sign, 0.0385, 0.0415, 0.002, 48);
    add_flat_annulus(&mut reticle, origin, sign, 0.1180, 0.1220, 0.002, 48);
    w.emit_mesh("CdtReticleCrosshairs", root, &MAT_TARGET_WHITE, &reticle);
}

fn emit_cdt_standoff_cross_and_retros(w: &mut UsdaWriter, root: &str, origin: DVec3, sign: f64) {
    let mut post = TriMeshBuilder::default();
    let p_base = cdt_pt(origin, sign, 0.0, 0.0, 0.0);
    post.add_tube_between(p_base, cdt_pt(origin, sign, 0.0, 0.014, 0.0), 0.022, 16);
    post.add_tube_between(
        p_base,
        cdt_pt(origin, sign, 0.0, STANDOFF_HEIGHT_M, 0.0),
        0.010,
        16,
    );
    w.emit_mesh("CdtStandoffPost", root, &MAT_DARK_ANODIZED, &post);

    let mut cross = TriMeshBuilder::default();
    let mut stripes = TriMeshBuilder::default();
    let cross_c = cdt_pt(origin, sign, 0.0, STANDOFF_HEIGHT_M, 0.0);
    add_axis_box(&mut cross, cross_c, CROSS_HALF_SPAN_M, 0.006, 0.008);
    add_axis_box(&mut cross, cross_c, 0.008, 0.006, CROSS_HALF_SPAN_M);
    add_axis_box(&mut cross, cross_c, 0.018, 0.007, 0.018);
    for (center_r, half_len) in [(0.044_f64, 0.008_f64), (0.070_f64, 0.006_f64)] {
        for s in [-1.0_f64, 1.0_f64] {
            let sx = cdt_pt(origin, sign, s * center_r, STANDOFF_HEIGHT_M, 0.0);
            add_axis_box(&mut stripes, sx, half_len, 0.0068, 0.0086);
            let sz = cdt_pt(origin, sign, 0.0, STANDOFF_HEIGHT_M, s * center_r);
            add_axis_box(&mut stripes, sz, 0.0086, 0.0068, half_len);
        }
    }
    w.emit_mesh("CdtStandoffCross", root, &MAT_TARGET_WHITE, &cross);
    w.emit_mesh("CdtStandoffCrossStripes", root, &MAT_TARGET_BLACK, &stripes);
    emit_cdt_five_retroreflectors(w, root, origin, sign);
}

fn emit_cdt_five_retroreflectors(w: &mut UsdaWriter, root: &str, origin: DVec3, sign: f64) {
    let corners = [
        (-CORNER_RETRO_OFFSET_M, -CORNER_RETRO_OFFSET_M),
        (CORNER_RETRO_OFFSET_M, -CORNER_RETRO_OFFSET_M),
        (CORNER_RETRO_OFFSET_M, CORNER_RETRO_OFFSET_M),
        (-CORNER_RETRO_OFFSET_M, CORNER_RETRO_OFFSET_M),
    ];
    let mut bezels = TriMeshBuilder::default();
    for (idx, (cx, cz)) in corners.iter().enumerate() {
        bezels.add_tube_between(
            cdt_pt(origin, sign, *cx, 0.0, *cz),
            cdt_pt(origin, sign, *cx, 0.005, *cz),
            0.020,
            16,
        );
        let mut pad = TriMeshBuilder::default();
        pad.add_tube_between(
            cdt_pt(origin, sign, *cx, 0.001, *cz),
            cdt_pt(origin, sign, *cx, 0.008, *cz),
            0.016,
            16,
        );
        w.emit_mesh(
            &format!("CdtRetroreflectorCorner_{idx}"),
            root,
            &MAT_RETROREFLECTOR,
            &pad,
        );
    }
    bezels.add_tube_between(
        cdt_pt(origin, sign, 0.0, STANDOFF_HEIGHT_M + 0.005, 0.0),
        cdt_pt(origin, sign, 0.0, STANDOFF_HEIGHT_M + 0.011, 0.0),
        0.018,
        16,
    );
    w.emit_mesh("CdtRetroreflectorBezels", root, &MAT_DARK_ANODIZED, &bezels);

    let mut center_retro = TriMeshBuilder::default();
    center_retro.add_tube_between(
        cdt_pt(origin, sign, 0.0, STANDOFF_HEIGHT_M + 0.006, 0.0),
        cdt_pt(origin, sign, 0.0, STANDOFF_HEIGHT_M + 0.014, 0.0),
        0.015,
        16,
    );
    w.emit_mesh(
        "CdtRetroreflectorCenter",
        root,
        &MAT_RETROREFLECTOR,
        &center_retro,
    );
}

fn add_flat_annulus(
    mesh: &mut TriMeshBuilder,
    origin: DVec3,
    sign: f64,
    r_in: f64,
    r_out: f64,
    height_d: f64,
    segments: usize,
) {
    let tau = core::f64::consts::TAU;
    let face_n = DVec3::new(0.0, sign, 0.0);
    for seg in 0..segments {
        let a0 = tau * (seg as f64) / (segments as f64);
        let a1 = tau * ((seg.wrapping_add(1)) as f64) / (segments as f64);
        let (s0, c0) = libm::sincos(a0);
        let (s1, c1) = libm::sincos(a1);
        let (sm, cm) = libm::sincos(0.5 * (a0 + a1));
        let top_i0 = cdt_pt(origin, sign, r_in * c0, height_d, r_in * s0);
        let top_o0 = cdt_pt(origin, sign, r_out * c0, height_d, r_out * s0);
        let top_o1 = cdt_pt(origin, sign, r_out * c1, height_d, r_out * s1);
        let top_i1 = cdt_pt(origin, sign, r_in * c1, height_d, r_in * s1);
        let bot_i0 = cdt_pt(origin, sign, r_in * c0, 0.0, r_in * s0);
        let bot_o0 = cdt_pt(origin, sign, r_out * c0, 0.0, r_out * s0);
        let bot_o1 = cdt_pt(origin, sign, r_out * c1, 0.0, r_out * s1);
        let bot_i1 = cdt_pt(origin, sign, r_in * c1, 0.0, r_in * s1);
        add_oriented_quad(mesh, top_i0, top_o0, top_o1, top_i1, face_n);
        add_oriented_quad(
            mesh,
            bot_o0,
            bot_o1,
            top_o1,
            top_o0,
            DVec3::new(cm, 0.0, sm),
        );
        add_oriented_quad(
            mesh,
            bot_i1,
            bot_i0,
            top_i0,
            top_i1,
            DVec3::new(-cm, 0.0, -sm),
        );
    }
}

fn add_oriented_quad(
    mesh: &mut TriMeshBuilder,
    a: DVec3,
    b: DVec3,
    c: DVec3,
    d: DVec3,
    expected_normal: DVec3,
) {
    if (b - a).cross(c - a).dot(expected_normal) >= 0.0 {
        mesh.add_quad(a, b, c, d);
    } else {
        mesh.add_quad(a, d, c, b);
    }
}
