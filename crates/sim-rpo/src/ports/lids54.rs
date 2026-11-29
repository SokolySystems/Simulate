//! Reusable OpenUSD (`.usda`) generators for `54"` (`1.3716 m` pitch diameter)
//! LIDS Active and LIDS Passive / HST Soft Capture Mechanism (`SCM`) docking ports.

use glam::DVec3;

use super::cdt_target::append_cdt_standoff_geometries;
use super::mesh::TriMeshBuilder;
use super::spec::LIDS_54_PITCH_DIAMETER_M;
use super::usda_geom::{
    MAT_DARK_ANODIZED, MAT_ELASTOMER, MAT_GOLD_KAPTON, MAT_LED_BEACON, MAT_RETROREFLECTOR,
    MAT_TARGET_BLACK, MAT_TARGET_WHITE, MAT_TITANIUM, UsdaWriter, sanitize_prim_name,
};

const R_PITCH_M: f64 = 0.5 * LIDS_54_PITCH_DIAMETER_M;

/// Generates a high-detail reusable `54"` (`1.3716 m`) LIDS Active OpenUSD `.usda` stage
/// with `DockingReference` at `[0, 0, 0]`, `upAxis = "Y"`, and `metersPerUnit = 1`.
#[must_use]
pub fn generate_lids54_active_usda(
    prim_name: &str,
    ring_stroke_m: f64,
    petal_angle_deg: f64,
) -> String {
    let root = sanitize_prim_name(prim_name, "Lids54Active");
    let stroke = if ring_stroke_m.is_finite() {
        ring_stroke_m.clamp(0.0, 0.35)
    } else {
        0.10
    };
    let petal_deg = if petal_angle_deg.is_finite() {
        petal_angle_deg.clamp(5.0, 65.0)
    } else {
        28.0
    };

    let mut w = UsdaWriter::new(&root, "54-inch LIDS Active Docking Mechanism");
    w.open_xform(&root, None);
    w.emit_materials(
        &root,
        &[
            MAT_TITANIUM,
            MAT_DARK_ANODIZED,
            MAT_GOLD_KAPTON,
            MAT_ELASTOMER,
            MAT_RETROREFLECTOR,
            MAT_LED_BEACON,
            MAT_TARGET_WHITE,
        ],
    );
    w.emit_docking_reference();
    emit_lids54_base_structure(&mut w, &root);
    emit_lids54_hexapod_struts(&mut w, &root, stroke);
    emit_lids54_capture_ring(&mut w, &root, stroke, petal_deg);
    emit_lids54_leds_and_targets(&mut w, &root);
    w.close();
    w.finish()
}

/// Generates a reusable `54"` (`1.3716 m`) LIDS Passive / HST SCM OpenUSD `.usda` stage
/// with `DockingReference` at `[0, 0, 0]`, `upAxis = "Y"`, and `metersPerUnit = 1`.
#[must_use]
pub fn generate_lids54_passive_scm_usda(prim_name: &str) -> String {
    let root = sanitize_prim_name(prim_name, "Lids54PassiveScm");
    let mut w = UsdaWriter::new(&root, "54-inch LIDS Passive / HST Soft Capture Mechanism");
    w.open_xform(&root, None);
    w.emit_materials(
        &root,
        &[
            MAT_TITANIUM,
            MAT_DARK_ANODIZED,
            MAT_GOLD_KAPTON,
            MAT_ELASTOMER,
            MAT_RETROREFLECTOR,
            MAT_TARGET_WHITE,
            MAT_TARGET_BLACK,
        ],
    );
    w.emit_docking_reference();
    emit_passive_ring_and_gussets(&mut w, &root);
    emit_passive_strikers_and_trunnions(&mut w, &root);
    emit_passive_crosshairs(&mut w, &root);
    append_cdt_standoff_geometries(&mut w, &root, DVec3::ZERO, 1.0);
    w.close();
    w.finish()
}

fn emit_lids54_base_structure(w: &mut UsdaWriter, root: &str) {
    let mut collar = TriMeshBuilder::default();
    collar.add_revolved_profile(
        &[
            (0.54, -0.44),
            (0.79, -0.44),
            (0.79, -0.08),
            (R_PITCH_M + 0.04, -0.02),
            (R_PITCH_M - 0.04, -0.02),
            (0.54, -0.08),
        ],
        40,
    );
    w.emit_mesh("OuterTunnelCollar", root, &MAT_TITANIUM, &collar);

    let mut skirt = TriMeshBuilder::default();
    skirt.add_revolved_profile(
        &[
            (0.792, -0.43),
            (0.810, -0.43),
            (0.810, -0.10),
            (0.792, -0.10),
        ],
        40,
    );
    w.emit_mesh("GoldKaptonCollarSkirt", root, &MAT_GOLD_KAPTON, &skirt);

    let mut hooks = TriMeshBuilder::default();
    for idx in 0..12_u32 {
        let ang = f64::from(idx) * (core::f64::consts::TAU / 12.0);
        let (sa, ca) = libm::sincos(ang);
        let rad = DVec3::new(ca, 0.0, sa);
        let tan = DVec3::new(-sa, 0.0, ca);
        let c = rad * (R_PITCH_M + 0.045) + DVec3::new(0.0, -0.045, 0.0);
        hooks.add_oriented_box(c, rad, DVec3::Y, tan, 0.032, 0.040, 0.030);
    }
    w.emit_mesh("HardDockHookBoxes", root, &MAT_DARK_ANODIZED, &hooks);
}

fn emit_lids54_hexapod_struts(w: &mut UsdaWriter, root: &str, stroke_m: f64) {
    let mut struts = TriMeshBuilder::default();
    let mut clevises = TriMeshBuilder::default();
    let y_base = -0.26;
    let y_top = stroke_m - 0.03;
    let r_base = R_PITCH_M + 0.06;
    let r_top = R_PITCH_M - 0.04;

    for pair in 0..3_u32 {
        let base_ang = (f64::from(pair) * 120.0).to_radians();
        for side in [-1.0_f64, 1.0_f64] {
            let a0 = base_ang + side * 0.24;
            let a1 = base_ang + side * 0.06;
            let (s0, c0) = libm::sincos(a0);
            let (s1, c1) = libm::sincos(a1);
            let p0 = DVec3::new(r_base * c0, y_base, r_base * s0);
            let p1 = DVec3::new(r_top * c1, y_top, r_top * s1);
            let p_mid = p0.lerp(p1, 0.55);
            struts.add_tube_between(p0, p_mid, 0.022, 10);
            struts.add_tube_between(p_mid, p1, 0.015, 10);
            clevises.add_oriented_box(
                p0,
                DVec3::new(c0, 0.0, s0),
                DVec3::Y,
                DVec3::new(-s0, 0.0, c0),
                0.030,
                0.025,
                0.028,
            );
            clevises.add_oriented_box(
                p1,
                DVec3::new(c1, 0.0, s1),
                DVec3::Y,
                DVec3::new(-s1, 0.0, c1),
                0.026,
                0.022,
                0.024,
            );
        }
    }
    w.emit_mesh("HexapodTelescopingStruts", root, &MAT_TITANIUM, &struts);
    w.emit_mesh("HexapodClevises", root, &MAT_DARK_ANODIZED, &clevises);
}

fn emit_lids54_capture_ring(w: &mut UsdaWriter, root: &str, stroke_m: f64, petal_angle_deg: f64) {
    w.open_xform("SoftCaptureRing", Some(stroke_m));

    let mut ring = TriMeshBuilder::default();
    ring.add_revolved_profile(
        &[
            (R_PITCH_M - 0.08, -0.05),
            (R_PITCH_M + 0.02, -0.05),
            (R_PITCH_M + 0.02, 0.02),
            (R_PITCH_M - 0.08, 0.02),
        ],
        40,
    );
    w.emit_mesh("CaptureRing", root, &MAT_TITANIUM, &ring);

    let mut seal = TriMeshBuilder::default();
    seal.add_revolved_profile(
        &[
            (R_PITCH_M - 0.065, 0.018),
            (R_PITCH_M - 0.025, 0.018),
            (R_PITCH_M - 0.025, 0.030),
            (R_PITCH_M - 0.065, 0.030),
        ],
        40,
    );
    w.emit_mesh("CaptureSeal", root, &MAT_ELASTOMER, &seal);

    let petal_h = 0.22;
    let inward = petal_h * libm::tan(petal_angle_deg.to_radians());
    let r_base = R_PITCH_M - 0.01;
    let r_tip = (r_base - inward).max(0.42);
    let mut petals = TriMeshBuilder::default();
    let mut latches = TriMeshBuilder::default();
    for k in 0..3_u32 {
        let ang_p = (f64::from(k) * 120.0 + 30.0).to_radians();
        petals.add_trapezoidal_petal(
            ang_p,
            r_base,
            r_tip,
            0.02,
            0.02 + petal_h,
            0.14,
            0.085,
            0.038,
            0.018,
        );
        let ang_l = (f64::from(k) * 120.0 + 90.0).to_radians();
        let (sl, cl) = libm::sincos(ang_l);
        let rad = DVec3::new(cl, 0.0, sl);
        let tan = DVec3::new(-sl, 0.0, cl);
        latches.add_oriented_box(
            rad * (R_PITCH_M - 0.03) + DVec3::new(0.0, 0.01, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.045,
            0.040,
            0.055,
        );
    }
    w.emit_mesh("GuidePetals", root, &MAT_TITANIUM, &petals);
    w.emit_mesh("MagneticCaptureLatches", root, &MAT_DARK_ANODIZED, &latches);
    w.close();
}

fn emit_lids54_leds_and_targets(w: &mut UsdaWriter, root: &str) {
    let mut target = TriMeshBuilder::default();
    let stand_pos = DVec3::new(0.0, 0.04, R_PITCH_M + 0.10);
    target.add_oriented_box(stand_pos, DVec3::X, DVec3::Y, DVec3::Z, 0.045, 0.055, 0.012);
    target.add_oriented_box(
        stand_pos + DVec3::new(0.0, 0.02, 0.045),
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        0.008,
        0.008,
        0.040,
    );
    w.emit_mesh("CoasOpticalTarget", root, &MAT_TARGET_WHITE, &target);

    for k in 0..3_u32 {
        let ang = (f64::from(k) * 120.0 + 60.0).to_radians();
        let (sa, ca) = libm::sincos(ang);
        w.emit_sphere(
            &format!("Retroreflector_{k}"),
            root,
            &MAT_RETROREFLECTOR,
            0.024,
            DVec3::new((R_PITCH_M + 0.08) * ca, 0.01, (R_PITCH_M + 0.08) * sa),
        );
    }
    for k in 0..8_u32 {
        let ang = f64::from(k) * (core::f64::consts::TAU / 8.0);
        let (sa, ca) = libm::sincos(ang);
        w.emit_sphere(
            &format!("PerimeterLed_{k}"),
            root,
            &MAT_LED_BEACON,
            0.014,
            DVec3::new((R_PITCH_M + 0.095) * ca, -0.02, (R_PITCH_M + 0.095) * sa),
        );
    }
}

fn emit_passive_ring_and_gussets(w: &mut UsdaWriter, root: &str) {
    let mut ring = TriMeshBuilder::default();
    ring.add_revolved_profile(
        &[
            (0.555, -0.28),
            (0.765, -0.28),
            (0.765, -0.04),
            (R_PITCH_M - 0.01, 0.0),
            (0.555, 0.0),
        ],
        40,
    );
    w.emit_mesh("PassiveStructuralRing", root, &MAT_TITANIUM, &ring);

    let mut gussets = TriMeshBuilder::default();
    for k in 0..6_u32 {
        let ang = (f64::from(k) * 60.0).to_radians();
        let (sa, ca) = libm::sincos(ang);
        let rad = DVec3::new(ca, 0.0, sa);
        let tan = DVec3::new(-sa, 0.0, ca);
        gussets.add_oriented_box(
            rad * (R_PITCH_M + 0.09) + DVec3::new(0.0, -0.14, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.060,
            0.11,
            0.015,
        );
    }
    w.emit_mesh("RadialGussets", root, &MAT_DARK_ANODIZED, &gussets);
}

fn emit_passive_strikers_and_trunnions(w: &mut UsdaWriter, root: &str) {
    let mut strikers = TriMeshBuilder::default();
    let mut trunnions = TriMeshBuilder::default();
    for k in 0..3_u32 {
        let ang_s = (f64::from(k) * 120.0 + 30.0).to_radians();
        let (ss, cs) = libm::sincos(ang_s);
        let rad_s = DVec3::new(cs, 0.0, ss);
        let tan_s = DVec3::new(-ss, 0.0, cs);
        strikers.add_oriented_box(
            rad_s * (R_PITCH_M - 0.02) + DVec3::new(0.0, 0.015, 0.0),
            rad_s,
            DVec3::Y,
            tan_s,
            0.040,
            0.018,
            0.085,
        );

        let ang_t = (f64::from(k) * 120.0 + 90.0).to_radians();
        let (st, ct) = libm::sincos(ang_t);
        let rad_t = DVec3::new(ct, 0.0, st);
        let tan_t = DVec3::new(-st, 0.0, ct);
        trunnions.add_oriented_box(
            rad_t * (R_PITCH_M + 0.11) + DVec3::new(0.0, -0.09, 0.0),
            rad_t,
            DVec3::Y,
            tan_t,
            0.050,
            0.045,
            0.055,
        );
        let p0 = rad_t * (R_PITCH_M + 0.14) + DVec3::new(0.0, -0.09, 0.0) - tan_t * 0.08;
        let p1 = p0 + tan_t * 0.16;
        trunnions.add_tube_between(p0, p1, 0.018, 10);
    }
    w.emit_mesh("StrikerPlates", root, &MAT_GOLD_KAPTON, &strikers);
    w.emit_mesh("TrunnionBrackets", root, &MAT_TITANIUM, &trunnions);
}

fn emit_passive_crosshairs(w: &mut UsdaWriter, root: &str) {
    let mut target = TriMeshBuilder::default();
    let center = DVec3::new(0.0, 0.02, R_PITCH_M + 0.08);
    target.add_oriented_box(center, DVec3::X, DVec3::Y, DVec3::Z, 0.065, 0.006, 0.008);
    target.add_oriented_box(center, DVec3::X, DVec3::Y, DVec3::Z, 0.006, 0.006, 0.065);
    target.add_oriented_box(
        center + DVec3::new(0.0, 0.045, 0.0),
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        0.007,
        0.045,
        0.007,
    );
    w.emit_mesh("AlignmentCrosshairs", root, &MAT_TARGET_WHITE, &target);
}
