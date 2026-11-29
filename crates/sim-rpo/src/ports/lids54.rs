//! Reusable OpenUSD (`.usda`) generators for `54"` (`1.3716 m` pitch diameter)
//! LIDS Active and LIDS Passive / HST Soft Capture Mechanism (`SCM`) docking ports.

use core::f64::consts::PI;

use glam::DVec3;

use super::cdt_target::append_cdt_standoff_geometries;
use super::lids54_scm::{
    MAT_SCM_MACHINED_AL, MAT_SCM_WHITE_THERMAL, MAT_SILVER_MLI, add_oriented_quad,
    add_oriented_tri, emit_passive_scm_structure,
};
use super::mesh::TriMeshBuilder;
use super::spec::LIDS_54_PITCH_DIAMETER_M;
use super::usda_geom::{
    MAT_DARK_ANODIZED, MAT_ELASTOMER, MAT_GOLD_KAPTON, MAT_LED_BEACON, MAT_RETROREFLECTOR,
    MAT_TARGET_BLACK, MAT_TARGET_WHITE, MAT_TITANIUM, UsdaWriter, sanitize_prim_name,
};

const R_PITCH_M: f64 = 0.5 * LIDS_54_PITCH_DIAMETER_M;
const DEFAULT_LIDS_RIGID_PETAL_DEG: f64 = 32.0;

/// Generates a high-detail reusable `54"` (`1.3716 m`) LIDS Active OpenUSD `.usda` stage
/// with `DockingReference` at `[0, 0, 0]`, `upAxis = "Y"`, and `metersPerUnit = 1`.
///
/// Guide petals remain fixed structural canted guides (`32 deg` nominal per IDSS/LIDS),
/// while the `6`-DoF hexapod actuator slides the capture ring (`ring_stroke_m` in `0.0..=0.35`).
#[must_use]
pub fn generate_lids54_active_usda(
    prim_name: &str,
    ring_stroke_m: f64,
    petal_angle_deg: f64,
) -> String {
    build_lids54_active_usda(prim_name, ring_stroke_m, petal_angle_deg, 0.0)
}

/// Generates an articulated `54"` LIDS Active OpenUSD `.usda` stage driven by
/// `ring_stroke_m` (`0.0..=0.35 m` rigid-barrel hexapod extension) and
/// `hook_engage` (`0.0..=1.0` for the `12` perimeter hard-dock structural hooks).
#[must_use]
pub fn generate_lids54_active_articulated_usda(
    prim_name: &str,
    ring_stroke_m: f64,
    hook_engage: f64,
) -> String {
    build_lids54_active_usda(
        prim_name,
        ring_stroke_m,
        DEFAULT_LIDS_RIGID_PETAL_DEG,
        hook_engage,
    )
}

fn build_lids54_active_usda(
    prim_name: &str,
    ring_stroke_m: f64,
    petal_angle_deg: f64,
    hook_engage: f64,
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
        DEFAULT_LIDS_RIGID_PETAL_DEG
    };
    let engage = if hook_engage.is_finite() {
        hook_engage.clamp(0.0, 1.0)
    } else {
        0.0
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
    emit_lids54_base_structure(&mut w, &root, engage);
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
            MAT_SCM_WHITE_THERMAL,
            MAT_SCM_MACHINED_AL,
            MAT_SILVER_MLI,
            MAT_DARK_ANODIZED,
            MAT_RETROREFLECTOR,
            MAT_TARGET_WHITE,
            MAT_TARGET_BLACK,
        ],
    );
    w.emit_docking_reference();
    emit_passive_scm_structure(&mut w, &root);
    emit_passive_optical_bridge(&mut w, &root);
    emit_passive_optical_baffle_and_star(&mut w, &root);
    emit_passive_rns_retroreflectors(&mut w, &root);
    append_cdt_standoff_geometries(&mut w, &root, DVec3::ZERO, 1.0);
    w.close();
    w.finish()
}

fn emit_lids54_base_structure(w: &mut UsdaWriter, root: &str, hook_engage: f64) {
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
    let mut claws = TriMeshBuilder::default();
    let claw_r = R_PITCH_M + 0.042 - 0.036 * hook_engage;
    let claw_y = -0.022 + 0.038 * hook_engage;
    for idx in 0..12_u32 {
        let ang = f64::from(idx) * (core::f64::consts::TAU / 12.0);
        let (sa, ca) = libm::sincos(ang);
        let rad = DVec3::new(ca, 0.0, sa);
        let tan = DVec3::new(-sa, 0.0, ca);
        let c = rad * (R_PITCH_M + 0.045) + DVec3::new(0.0, -0.045, 0.0);
        hooks.add_oriented_box(c, rad, DVec3::Y, tan, 0.032, 0.040, 0.030);
        let arm_base = rad * (R_PITCH_M + 0.045) + DVec3::new(0.0, -0.025, 0.0);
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
    w.emit_mesh("HardDockHookBoxes", root, &MAT_DARK_ANODIZED, &hooks);
    w.emit_mesh("HardDockHookClaws", root, &MAT_TITANIUM, &claws);
}

fn emit_lids54_hexapod_struts(w: &mut UsdaWriter, root: &str, stroke_m: f64) {
    let mut struts = TriMeshBuilder::default();
    let mut clevises = TriMeshBuilder::default();
    let y_base = -0.26;
    let y_top = stroke_m - 0.03;
    let r_base = R_PITCH_M + 0.06;
    let r_top = R_PITCH_M - 0.04;
    let fixed_barrel_len_m = 0.20_f64;

    for pair in 0..3_u32 {
        let base_ang = (f64::from(pair) * 120.0).to_radians();
        for side in [-1.0_f64, 1.0_f64] {
            let a0 = base_ang + side * 0.24;
            let a1 = base_ang + side * 0.06;
            let (s0, c0) = libm::sincos(a0);
            let (s1, c1) = libm::sincos(a1);
            let p0 = DVec3::new(r_base * c0, y_base, r_base * s0);
            let p1 = DVec3::new(r_top * c1, y_top, r_top * s1);
            let axis = (p1 - p0).normalize_or(DVec3::Y);
            let total_len = libm::sqrt((p1 - p0).length_squared());
            let barrel_len = fixed_barrel_len_m.min(total_len * 0.90);
            let p_barrel = p0 + axis * barrel_len;
            let p_rod_start = p0 + axis * (0.35 * barrel_len);
            struts.add_tube_between(p0, p_barrel, 0.022, 10);
            struts.add_tube_between(p_rod_start, p1, 0.014, 10);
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
        // Align active magnetic capture latches at 30, 150, 270 deg to mate 1:1 with
        // HST passive SCM striker plates (`30, 150, 270 deg`).
        let (sl, cl) = libm::sincos(ang_p);
        let rad = DVec3::new(cl, 0.0, sl);
        let tan = DVec3::new(-sl, 0.0, cl);
        latches.add_oriented_box(
            rad * (R_PITCH_M + 0.002) + DVec3::new(0.0, 0.004, 0.0),
            rad,
            DVec3::Y,
            tan,
            0.038,
            0.034,
            0.054,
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

fn emit_passive_optical_bridge(w: &mut UsdaWriter, root: &str) {
    let mut bridge = TriMeshBuilder::default();
    for k in 0..3_u32 {
        let (sa, ca) = libm::sincos((90.0 + f64::from(k) * 120.0).to_radians());
        bridge.add_tube_between(
            DVec3::new(0.04 * ca, -0.345, 0.04 * sa),
            DVec3::new(0.615 * ca, -0.275, 0.615 * sa),
            0.022,
            8,
        );
    }
    bridge.add_oriented_box(
        DVec3::new(0.0, -0.352, 0.0),
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        0.095,
        0.032,
        0.095,
    );
    bridge.add_tube_between(
        DVec3::new(0.0, -0.320, 0.0),
        DVec3::new(0.0, -0.014, 0.0),
        0.016,
        10,
    );
    w.emit_mesh("AlignmentCrosshairs", root, &MAT_SCM_WHITE_THERMAL, &bridge);
}

fn emit_passive_optical_baffle_and_star(w: &mut UsdaWriter, root: &str) {
    let mut opt_black = TriMeshBuilder::default();
    let mut opt_white = TriMeshBuilder::default();
    for sx in [-1.0_f64, 1.0] {
        let u = DVec3::new(sx * 0.92, 0.0, 0.39).normalize();
        let w_ax = u.cross(DVec3::Y).normalize();
        opt_black.add_oriented_box(
            DVec3::new(sx * 0.115, -0.320, -0.015),
            u,
            DVec3::Y,
            w_ax,
            0.125,
            0.036,
            0.022,
        );
        opt_white.add_oriented_box(
            DVec3::new(sx * 0.125, -0.320, -0.040),
            u,
            DVec3::Y,
            w_ax,
            0.130,
            0.026,
            0.008,
        );
        for ti in 0..6_u32 {
            let frac = -0.65 + 1.30 * (f64::from(ti) / 5.0);
            let tx = sx * (0.115 + frac * 0.095 * 0.92);
            let tz = -0.015 + frac * 0.095 * 0.39;
            opt_white.add_oriented_box(
                DVec3::new(tx, -0.281, tz),
                u,
                DVec3::Y,
                w_ax,
                0.007,
                0.004,
                0.024,
            );
        }
    }
    opt_black.add_oriented_box(
        DVec3::new(0.0, -0.320, 0.040),
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        0.085,
        0.035,
        0.085,
    );
    add_siemens_star_y(&mut opt_black, &mut opt_white, -0.180, 0.095, 0.006);
    w.emit_mesh("OpticalTargetBaffle", root, &MAT_TARGET_BLACK, &opt_black);
    w.emit_mesh(
        "OpticalTargetSiemensStar",
        root,
        &MAT_TARGET_WHITE,
        &opt_white,
    );
}

fn add_siemens_star_y(
    black: &mut TriMeshBuilder,
    white: &mut TriMeshBuilder,
    center_y: f64,
    radius: f64,
    thickness: f64,
) {
    let y0 = center_y - 0.5 * thickness;
    let y1 = center_y + 0.5 * thickness;
    let c_bot = DVec3::new(0.0, y0, 0.0);
    let c_top = DVec3::new(0.0, y1, 0.0);
    for sector in 0..8_u32 {
        let target = if sector % 2 == 0 {
            &mut *black
        } else {
            &mut *white
        };
        let a_s = f64::from(sector) * (PI / 4.0);
        let a_e = f64::from(sector.wrapping_add(1)) * (PI / 4.0);
        for sub in 0..4_u32 {
            let a0 = a_s + (a_e - a_s) * (f64::from(sub) / 4.0);
            let a1 = a_s + (a_e - a_s) * (f64::from(sub.wrapping_add(1)) / 4.0);
            let p0b = DVec3::new(radius * libm::cos(a0), y0, radius * libm::sin(a0));
            let p1b = DVec3::new(radius * libm::cos(a1), y0, radius * libm::sin(a1));
            let p0t = DVec3::new(radius * libm::cos(a0), y1, radius * libm::sin(a0));
            let p1t = DVec3::new(radius * libm::cos(a1), y1, radius * libm::sin(a1));
            add_oriented_tri(target, c_bot, p0b, p1b, DVec3::NEG_Y);
            add_oriented_tri(target, c_top, p1t, p0t, DVec3::Y);
            let am = 0.5 * (a0 + a1);
            add_oriented_quad(
                target,
                p0b,
                p0t,
                p1t,
                p1b,
                DVec3::new(libm::cos(am), 0.0, libm::sin(am)),
            );
        }
        for (ab, side_s) in [(a_s, -1.0_f64), (a_e, 1.0_f64)] {
            let (sa, ca) = libm::sincos(ab);
            let n_wall = DVec3::new(side_s * sa, 0.0, -side_s * ca);
            let pb = DVec3::new(radius * ca, y0, radius * sa);
            let pt = DVec3::new(radius * ca, y1, radius * sa);
            add_oriented_quad(target, c_bot, c_top, pt, pb, n_wall);
        }
    }
}

fn emit_passive_rns_retroreflectors(w: &mut UsdaWriter, root: &str) {
    let mut housings = TriMeshBuilder::default();
    let mut prisms = TriMeshBuilder::default();
    for k in 0..3_u32 {
        let ang = (f64::from(k) * 120.0).to_radians();
        let (sa, ca) = libm::sincos(ang);
        let tan = DVec3::new(-sa, 0.0, ca);
        let aim_y = DVec3::new(-0.24 * ca, 0.970, -0.24 * sa).normalize();
        let aim_r = aim_y.cross(tan).normalize();
        let base_c = DVec3::new(0.855 * ca, -0.175, 0.855 * sa);
        housings.add_oriented_box(base_c, aim_r, aim_y, tan, 0.044, 0.036, 0.070);
        housings.add_oriented_box(
            DVec3::new(0.805 * ca, -0.215, 0.805 * sa),
            DVec3::new(ca, 0.0, sa),
            DVec3::Y,
            tan,
            0.038,
            0.024,
            0.055,
        );
        for t_off in [-0.040_f64, 0.0, 0.040] {
            let pc = base_c + aim_y * 0.035 + tan * t_off;
            prisms.add_tube_between(pc - aim_y * 0.004, pc + aim_y * 0.015, 0.015, 6);
        }
    }
    w.emit_mesh("RnsRetroreflectors", root, &MAT_DARK_ANODIZED, &housings);
    w.emit_mesh("RnsPrisms", root, &MAT_RETROREFLECTOR, &prisms);
}
