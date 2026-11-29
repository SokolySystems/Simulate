//! Reusable OpenUSD (`.usda`) generator for `APAS-95` (`1.55 m` ring)
//! androgynous docking ports.

use glam::DVec3;

use super::mesh::TriMeshBuilder;
use super::spec::APAS_95_PITCH_DIAMETER_M;
use super::usda_geom::{
    MAT_DARK_ANODIZED, MAT_ELASTOMER, MAT_GOLD_KAPTON, MAT_TARGET_WHITE, MAT_TITANIUM, UsdaWriter,
    sanitize_prim_name,
};

const R_APAS_M: f64 = 0.5 * APAS_95_PITCH_DIAMETER_M;

/// Generates a reusable `APAS-95` androgynous docking port `.usda` stage (`1.55 m` ring)
/// with `DockingReference` at `[0, 0, 0]`, `upAxis = "Y"`, and `metersPerUnit = 1`.
#[must_use]
pub fn generate_apas95_usda(prim_name: &str, ring_stroke_m: f64) -> String {
    generate_apas95_articulated_usda(prim_name, ring_stroke_m, 0.0)
}

/// Generates an articulated `APAS-95` androgynous docking port `.usda` stage with
/// inward-canted petals (`~35 deg`, `>= 800 mm` internal passage), `6` fixed-barrel dampers,
/// `3` soft-capture latches, and `12` perimeter structural hooks (`hook_engage` in `0.0..=1.0`).
#[must_use]
pub fn generate_apas95_articulated_usda(
    prim_name: &str,
    ring_stroke_m: f64,
    hook_engage: f64,
) -> String {
    let root = sanitize_prim_name(prim_name, "Apas95Port");
    let stroke = if ring_stroke_m.is_finite() {
        ring_stroke_m.clamp(0.0, 0.40)
    } else {
        0.12
    };
    let engage = if hook_engage.is_finite() {
        hook_engage.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut w = UsdaWriter::new(&root, "APAS-95 Androgynous Docking Port (1.55 m)");
    w.open_xform(&root, None);
    w.emit_materials(
        &root,
        &[
            MAT_TITANIUM,
            MAT_DARK_ANODIZED,
            MAT_GOLD_KAPTON,
            MAT_ELASTOMER,
            MAT_TARGET_WHITE,
        ],
    );
    w.emit_docking_reference();
    emit_apas_housing_and_hooks(&mut w, &root, engage);
    emit_apas_seals_and_target(&mut w, &root);
    emit_apas_dampers(&mut w, &root, stroke);
    emit_apas_capture_ring(&mut w, &root, stroke);
    w.close();
    w.finish()
}

fn emit_apas_housing_and_hooks(w: &mut UsdaWriter, root: &str, hook_engage: f64) {
    let mut housing = TriMeshBuilder::default();
    housing.add_revolved_profile(
        &[
            (0.56, -0.40),
            (R_APAS_M + 0.06, -0.40),
            (R_APAS_M + 0.06, -0.04),
            (R_APAS_M, 0.0),
            (0.56, 0.0),
        ],
        40,
    );
    w.emit_mesh("OuterHousingRing", root, &MAT_TITANIUM, &housing);

    let mut hooks = TriMeshBuilder::default();
    let mut claws = TriMeshBuilder::default();
    let claw_r = R_APAS_M + 0.024 - 0.036 * hook_engage;
    let claw_y = -0.015 + 0.035 * hook_engage;
    for idx in 0..12_u32 {
        let ang = f64::from(idx) * (core::f64::consts::TAU / 12.0);
        let (sa, ca) = libm::sincos(ang);
        let rad = DVec3::new(ca, 0.0, sa);
        let tan = DVec3::new(-sa, 0.0, ca);
        hooks.add_oriented_box(
            rad * (R_APAS_M + 0.025) + DVec3::new(0.0, -0.025, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.035,
            0.040,
            0.038,
        );
        let arm_base = rad * (R_APAS_M + 0.025) + DVec3::new(0.0, -0.018, 0.0);
        let arm_tip = rad * claw_r + DVec3::new(0.0, claw_y, 0.0);
        claws.add_tube_between(arm_base, arm_tip, 0.010, 8);
        claws.add_oriented_box(
            arm_tip - rad * (0.012 * hook_engage),
            rad,
            DVec3::Y,
            tan,
            0.018,
            0.010,
            0.018,
        );
    }
    w.emit_mesh("HookBoxes", root, &MAT_DARK_ANODIZED, &hooks);
    w.emit_mesh("HardDockHookClaws", root, &MAT_TITANIUM, &claws);
}

fn emit_apas_seals_and_target(w: &mut UsdaWriter, root: &str) {
    let mut seals = TriMeshBuilder::default();
    seals.add_revolved_profile(
        &[
            (0.615, -0.004),
            (0.640, -0.004),
            (0.640, 0.012),
            (0.615, 0.012),
        ],
        40,
    );
    seals.add_revolved_profile(
        &[
            (0.675, -0.004),
            (0.700, -0.004),
            (0.700, 0.012),
            (0.675, 0.012),
        ],
        40,
    );
    w.emit_mesh("DualElastomerSealRing", root, &MAT_ELASTOMER, &seals);

    let mut target = TriMeshBuilder::default();
    let c = DVec3::new(0.0, 0.04, R_APAS_M + 0.09);
    target.add_oriented_box(c, DVec3::X, DVec3::Y, DVec3::Z, 0.050, 0.050, 0.010);
    target.add_oriented_box(
        c + DVec3::new(0.0, 0.0, 0.045),
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        0.008,
        0.008,
        0.040,
    );
    w.emit_mesh("AlignmentTarget", root, &MAT_TARGET_WHITE, &target);
}

fn emit_apas_dampers(w: &mut UsdaWriter, root: &str, stroke_m: f64) {
    let mut barrels = TriMeshBuilder::default();
    let mut rods = TriMeshBuilder::default();
    let y0 = -0.22;
    let y1 = stroke_m - 0.02;
    let fixed_barrel_len_m = 0.165_f64;
    for k in 0..6_u32 {
        let ang = (f64::from(k) * 60.0 + 15.0).to_radians();
        let (s0, c0) = libm::sincos(ang - 0.07);
        let (s1, c1) = libm::sincos(ang + 0.07);
        let p0 = DVec3::new((R_APAS_M - 0.02) * c0, y0, (R_APAS_M - 0.02) * s0);
        let p1 = DVec3::new((R_APAS_M - 0.09) * c1, y1, (R_APAS_M - 0.09) * s1);
        let axis = (p1 - p0).normalize_or(DVec3::Y);
        let total_len = libm::sqrt((p1 - p0).length_squared());
        let barrel_len = fixed_barrel_len_m.min(total_len * 0.90);
        barrels.add_tube_between(p0, p0 + axis * barrel_len, 0.021, 10);
        rods.add_tube_between(p0 + axis * (0.35 * barrel_len), p1, 0.013, 10);
    }
    w.emit_mesh("DamperBarrels", root, &MAT_GOLD_KAPTON, &barrels);
    w.emit_mesh("DamperStruts", root, &MAT_TITANIUM, &rods);
}

fn emit_apas_capture_ring(w: &mut UsdaWriter, root: &str, stroke_m: f64) {
    w.open_xform("CaptureRingAssembly", Some(stroke_m));

    let mut ring = TriMeshBuilder::default();
    ring.add_revolved_profile(
        &[
            (R_APAS_M - 0.14, -0.04),
            (R_APAS_M - 0.04, -0.04),
            (R_APAS_M - 0.04, 0.02),
            (R_APAS_M - 0.14, 0.02),
        ],
        40,
    );
    w.emit_mesh("AndrogynousCaptureRing", root, &MAT_TITANIUM, &ring);

    let mut petals = TriMeshBuilder::default();
    let mut latches = TriMeshBuilder::default();
    for k in 0..3_u32 {
        let ang = (f64::from(k) * 120.0 + 60.0).to_radians();
        // True APAS-95 inward-canted (~35 deg) petals preserving >= 800 mm hatch passage.
        petals.add_trapezoidal_petal(
            ang,
            R_APAS_M - 0.06,
            R_APAS_M - 0.215,
            0.02,
            0.24,
            0.16,
            0.095,
            0.036,
            0.020,
        );
        let ang_l = (f64::from(k) * 120.0).to_radians();
        let (sl, cl) = libm::sincos(ang_l);
        let rad = DVec3::new(cl, 0.0, sl);
        let tan = DVec3::new(-sl, 0.0, cl);
        latches.add_oriented_box(
            rad * (R_APAS_M - 0.09) + DVec3::new(0.0, 0.008, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.038,
            0.030,
            0.052,
        );
    }
    w.emit_mesh("InterlockingGuidePetals", root, &MAT_TITANIUM, &petals);
    w.emit_mesh("CaptureLatches", root, &MAT_DARK_ANODIZED, &latches);
    w.close();
}
