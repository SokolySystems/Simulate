//! FAA CUG, IAC 1 & ForeFlight waypoint/fix SDF glyphs: compulsory vs open reporting
//! triangles, solid vs open RNAV 4-point stars, VFR teal waypoints, magenta checkpoint flags,
//! and CNF `×` markers.

use super::{Rgba, blend_sdf, halo_for, sd_box, sd_circle, sd_segment};

const RNAV_BLUE_LIGHT: Rgba = Rgba(20.0 / 255.0, 96.0 / 255.0, 188.0 / 255.0, 1.0);
const RNAV_BLUE_DARK: Rgba = Rgba(64.0 / 255.0, 162.0 / 255.0, 1.0, 1.0);
const FAA_NAVY: Rgba = Rgba(26.0 / 255.0, 86.0 / 255.0, 178.0 / 255.0, 1.0);
const REPORT_WHITE: Rgba = Rgba(241.0 / 255.0, 245.0 / 255.0, 249.0 / 255.0, 1.0);
const VFR_MAGENTA_LIGHT: Rgba = Rgba(176.0 / 255.0, 30.0 / 255.0, 120.0 / 255.0, 1.0);
const VFR_MAGENTA_DARK: Rgba = Rgba(232.0 / 255.0, 74.0 / 255.0, 168.0 / 255.0, 1.0);
const CNF_SLATE: Rgba = Rgba(203.0 / 255.0, 213.0 / 255.0, 225.0 / 255.0, 1.0);
const CNF_DARK: Rgba = Rgba(71.0 / 255.0, 85.0 / 255.0, 105.0 / 255.0, 1.0);
const PLANET_GOLD: Rgba = Rgba(234.0 / 255.0, 179.0 / 255.0, 8.0 / 255.0, 1.0);

const WAYPOINT_HOLE_R_RATIO: f32 = 0.455;

#[derive(Clone, Copy)]
pub(crate) enum WaypointSpriteSpec {
    ReportingCompulsory,
    ReportingOpen,
    RnavCompulsory,
    RnavOpen,
    RnavFlyOverCompulsory,
    RnavFlyOverOpen,
    VfrWaypoint,
    VfrCheckpointFlag,
    CnfCross,
    PlanetarySite,
}

impl WaypointSpriteSpec {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "fix_rp_compulsory" => Some(Self::ReportingCompulsory),
            "fix_rp_open" | "fix_reporting" => Some(Self::ReportingOpen),
            "fix_wp_compulsory" => Some(Self::RnavCompulsory),
            "fix_wp_open" | "fix_rnav" => Some(Self::RnavOpen),
            "fix_wp_flyover_compulsory" => Some(Self::RnavFlyOverCompulsory),
            "fix_wp_flyover_open" => Some(Self::RnavFlyOverOpen),
            "fix_vfr_wp" | "fix_vfr" => Some(Self::VfrWaypoint),
            "fix_vfr_flag" => Some(Self::VfrCheckpointFlag),
            "fix_cnf" => Some(Self::CnfCross),
            "site_planetary" => Some(Self::PlanetarySite),
            _ => None,
        }
    }

    pub const fn canvas_points(self) -> f32 {
        match self {
            Self::VfrCheckpointFlag => 28.0,
            Self::RnavFlyOverCompulsory | Self::RnavFlyOverOpen => 28.0,
            Self::CnfCross => 22.0,
            _ => 26.0,
        }
    }

    pub fn sample(self, x: f32, y: f32, aa: f32, light_chart: bool, acc: &mut [f32; 4]) {
        let (halo, halo_w) = halo_for(light_chart);
        let report_ink = if light_chart { FAA_NAVY } else { REPORT_WHITE };
        let rnav_ink = if light_chart { RNAV_BLUE_LIGHT } else { RNAV_BLUE_DARK };
        let vfr_ink = if light_chart { VFR_MAGENTA_LIGHT } else { VFR_MAGENTA_DARK };
        match self {
            Self::ReportingCompulsory => {
                // IAC 1 §3.7.9.1.3 Fig 3.190 filled compulsory reporting triangle (0.125" vs 0.205" star).
                let d = sd_equilateral_triangle(x, y + 0.75, 5.4);
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, report_ink);
            }
            Self::ReportingOpen => {
                // IAC 1 §3.7.9.1.3 Fig 3.190 hollow non-compulsory reporting triangle.
                let d = sd_equilateral_triangle(x, y + 0.75, 5.4).abs() - 1.05;
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, report_ink);
            }
            Self::RnavCompulsory => {
                // IAC 1 §3.7.9.1.5 Fig 3.205 compulsory RNAV 4-pointed curved star.
                let d = sd_iac_star4(x, y, 8.8);
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, rnav_ink);
            }
            Self::RnavOpen => {
                // IAC 1 §3.7.9.1.5 Fig 3.205 non-compulsory RNAV waypoint: 4 solid concave petals around open circle.
                let r_outer = 8.8;
                let d = sd_iac_star4(x, y, r_outer).max(-sd_circle(x, y, r_outer * WAYPOINT_HOLE_R_RATIO));
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, rnav_ink);
            }
            Self::RnavFlyOverCompulsory => {
                let d = sd_iac_star4(x, y, 8.0)
                    .min(sd_circle(x, y, 9.8).abs() - 0.95);
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, rnav_ink);
            }
            Self::RnavFlyOverOpen => {
                let r_outer = 8.0;
                let star = sd_iac_star4(x, y, r_outer)
                    .max(-sd_circle(x, y, r_outer * WAYPOINT_HOLE_R_RATIO));
                let d = star.min(sd_circle(x, y, 9.8).abs() - 0.95);
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, rnav_ink);
            }
            Self::VfrWaypoint => {
                let r_outer = 8.6;
                let d = sd_iac_star4(x, y, r_outer).max(-sd_circle(x, y, r_outer * WAYPOINT_HOLE_R_RATIO));
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, vfr_ink);
            }
            Self::VfrCheckpointFlag => draw_vfr_flag(x, y, aa, vfr_ink, halo, halo_w, acc),
            Self::CnfCross => {
                // IAC 1 §3.7.9.2 Fig 3.207 CNF `×` (0.11").
                let d1 = sd_segment(x, y, -3.6, -3.6, 3.6, 3.6) - 0.92;
                let d2 = sd_segment(x, y, -3.6, 3.6, 3.6, -3.6) - 0.92;
                let d = d1.min(d2);
                let ink = if light_chart { CNF_DARK } else { CNF_SLATE };
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, ink);
            }
            Self::PlanetarySite => {
                let rx = (x + y) * core::f32::consts::FRAC_1_SQRT_2;
                let ry = (y - x) * core::f32::consts::FRAC_1_SQRT_2;
                let d = (sd_box(rx, ry, 6.6, 6.6).abs() - 1.25).min(sd_circle(x, y, 1.9));
                blend_sdf(acc, d - halo_w, aa, halo);
                blend_sdf(acc, d, aa, PLANET_GOLD);
            }
        }
    }
}

fn draw_vfr_flag(
    x: f32,
    y: f32,
    aa: f32,
    ink: Rgba,
    halo: Rgba,
    halo_w: f32,
    acc: &mut [f32; 4],
) {
    let mast = sd_segment(x, y, -3.4, 7.2, -3.4, -8.0) - 1.05;
    let pennant = sd_right_pennant(x, y);
    let base_dot = sd_circle(x + 3.4, y - 7.2, 1.5);
    let combined = mast.min(pennant).min(base_dot);
    blend_sdf(acc, combined - halo_w, aa, halo);
    blend_sdf(acc, combined, aa, ink);
}

fn sd_right_pennant(x: f32, y: f32) -> f32 {
    // Filled triangle anchored at (-3.2, -7.8) .. (-3.2, -0.5) -> (6.6, -4.15).
    let d1 = sd_segment(x, y, -3.2, -7.8, 6.6, -4.15);
    let d2 = sd_segment(x, y, 6.6, -4.15, -3.2, -0.5);
    let d3 = sd_segment(x, y, -3.2, -0.5, -3.2, -7.8);
    let edge = d1.min(d2).min(d3);
    let inside = x >= -3.2
        && (y + 7.8) * 9.8 - (x + 3.2) * 3.65 >= 0.0
        && (y + 0.5) * 9.8 + (x + 3.2) * 3.65 <= 0.0;
    if inside { -edge } else { edge }
}

fn sd_equilateral_triangle(x: f32, y: f32, r: f32) -> f32 {
    let k = 1.732_050_8_f32;
    let mut px = x.abs() - r;
    let mut py = -y + r / k;
    if px + k * py > 0.0 {
        let nx = (px - k * py) * 0.5;
        let ny = (-k * px - py) * 0.5;
        px = nx;
        py = ny;
    }
    px -= px.clamp(-2.0 * r, 0.0);
    -px.hypot(py) * py.signum()
}

fn sd_iac_star4(x: f32, y: f32, r_outer: f32) -> f32 {
    let px = x.abs();
    let py = y.abs();
    let d_box = (px - r_outer).max(py - r_outer);
    let c_arc = r_outer * 1.04;
    let r_arc = r_outer * 1.04;
    let d_arc = r_arc - (px - c_arc).hypot(py - c_arc);
    d_box.max(d_arc)
}
