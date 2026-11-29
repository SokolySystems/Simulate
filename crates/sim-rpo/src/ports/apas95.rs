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
    let root = sanitize_prim_name(prim_name, "Apas95Port");
    let stroke = if ring_stroke_m.is_finite() {
        ring_stroke_m.clamp(0.0, 0.40)
    } else {
        0.12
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
    emit_apas_housing_and_hooks(&mut w, &root);
    emit_apas_dampers(&mut w, &root, stroke);
    emit_apas_capture_ring(&mut w, &root, stroke);
    w.close();
    w.finish()
}

fn emit_apas_housing_and_hooks(w: &mut UsdaWriter, root: &str) {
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
    for idx in 0..8_u32 {
        let ang = f64::from(idx) * (core::f64::consts::TAU / 8.0);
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
            0.042,
        );
    }
    w.emit_mesh("HookBoxes", root, &MAT_DARK_ANODIZED, &hooks);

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
    let mut dampers = TriMeshBuilder::default();
    let y0 = -0.22;
    let y1 = stroke_m - 0.02;
    for k in 0..6_u32 {
        let ang = (f64::from(k) * 60.0 + 15.0).to_radians();
        let (s0, c0) = libm::sincos(ang - 0.07);
        let (s1, c1) = libm::sincos(ang + 0.07);
        let p0 = DVec3::new((R_APAS_M - 0.02) * c0, y0, (R_APAS_M - 0.02) * s0);
        let p1 = DVec3::new((R_APAS_M - 0.09) * c1, y1, (R_APAS_M - 0.09) * s1);
        dampers.add_tube_between(p0, p1, 0.020, 10);
    }
    w.emit_mesh("DamperStruts", root, &MAT_GOLD_KAPTON, &dampers);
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
    for k in 0..3_u32 {
        let ang = (f64::from(k) * 120.0 + 60.0).to_radians();
        // Outward-splayed interlocking APAS-95 trapezoidal petals.
        petals.add_trapezoidal_petal(
            ang,
            R_APAS_M - 0.08,
            R_APAS_M + 0.03,
            0.02,
            0.24,
            0.16,
            0.095,
            0.036,
            0.020,
        );
    }
    w.emit_mesh("InterlockingGuidePetals", root, &MAT_TITANIUM, &petals);
    w.close();
}
