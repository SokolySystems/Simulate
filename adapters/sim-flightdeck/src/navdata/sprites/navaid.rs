//! FAA CUG & IAC 1 NAVAID SDF glyphs: VOR, VOR/DME, VORTAC, TACAN, DME, NDB, and NDB/DME.

use std::f32::consts::PI;

use super::{Rgba, blend_sdf, sd_box, sd_circle, sd_segment};

const VHF_BLUE_LIGHT: Rgba = Rgba(16.0 / 255.0, 92.0 / 255.0, 176.0 / 255.0, 1.0);
const VHF_BLUE_DARK: Rgba = Rgba(64.0 / 255.0, 162.0 / 255.0, 1.0, 1.0);
const NDB_VFR_LIGHT: Rgba = Rgba(168.0 / 255.0, 30.0 / 255.0, 118.0 / 255.0, 1.0);
const NDB_VFR_DARK: Rgba = Rgba(232.0 / 255.0, 82.0 / 255.0, 174.0 / 255.0, 1.0);
const NDB_IFR_LIGHT: Rgba = Rgba(148.0 / 255.0, 92.0 / 255.0, 34.0 / 255.0, 1.0);
const NDB_IFR_DARK: Rgba = Rgba(214.0 / 255.0, 148.0 / 255.0, 68.0 / 255.0, 1.0);

#[derive(Clone, Copy)]
pub(crate) enum NavaidSpriteSpec {
    Vor,
    VorDme,
    Vortac,
    Tacan,
    Dme,
    Ndb { ifr_brown: bool },
    NdbDme { ifr_brown: bool },
    MagRose,
}

impl NavaidSpriteSpec {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "nav_vor" => Some(Self::Vor),
            "nav_vordme" => Some(Self::VorDme),
            "nav_vortac" => Some(Self::Vortac),
            "nav_tacan" => Some(Self::Tacan),
            "nav_dme" => Some(Self::Dme),
            "nav_ndb" => Some(Self::Ndb { ifr_brown: false }),
            "nav_ndb_ifr" => Some(Self::Ndb { ifr_brown: true }),
            "nav_ndb_dme" => Some(Self::NdbDme { ifr_brown: false }),
            "nav_ndb_dme_ifr" => Some(Self::NdbDme { ifr_brown: true }),
            "nav_mag_rose" => Some(Self::MagRose),
            _ => None,
        }
    }

    pub const fn canvas_points(self) -> f32 {
        match self {
            Self::Vortac | Self::VorDme | Self::Ndb { .. } | Self::NdbDme { .. } => 32.0,
            Self::Vor | Self::Tacan | Self::Dme => 30.0,
            Self::MagRose => 92.0,
        }
    }

    pub fn sample(self, x: f32, y: f32, aa: f32, light_chart: bool, acc: &mut [f32; 4]) {
        let vhf_ink = if light_chart {
            VHF_BLUE_LIGHT
        } else {
            VHF_BLUE_DARK
        };
        match self {
            Self::Vor => draw_vor(x, y, aa, vhf_ink, acc),
            Self::VorDme => draw_vordme(x, y, aa, vhf_ink, acc),
            Self::Vortac => draw_vortac(x, y, aa, vhf_ink, acc),
            Self::Tacan => draw_tacan(x, y, aa, vhf_ink, acc),
            Self::Dme => draw_dme(x, y, aa, vhf_ink, acc),
            Self::Ndb { ifr_brown } => draw_ndb(x, y, aa, ifr_brown, false, light_chart, acc),
            Self::NdbDme { ifr_brown } => draw_ndb(x, y, aa, ifr_brown, true, light_chart, acc),
            Self::MagRose => draw_mag_rose(x, y, aa, vhf_ink, acc),
        }
    }
}

fn draw_vor(x: f32, y: f32, aa: f32, ink: Rgba, acc: &mut [f32; 4]) {
    let hex_stroke = sd_hexagon(x, y, 7.4).abs() - 0.62;
    let dot = sd_circle(x, y, 1.15);
    blend_sdf(acc, hex_stroke.min(dot), aa, ink);
}

fn draw_vordme(x: f32, y: f32, aa: f32, ink: Rgba, acc: &mut [f32; 4]) {
    // IAC 1 Figure 3.77: flat-topped regular hexagon inscribed tangent to its enclosing DME rectangle.
    let apothem = 6.8_f32;
    let half_w = apothem / 0.866_025_4;
    let dme = sd_box(x, y, half_w, apothem).abs() - 0.62;
    let hex_stroke = sd_hexagon(x, y, apothem).abs() - 0.62;
    let dot = sd_circle(x, y, 1.15);
    blend_sdf(acc, dme.min(hex_stroke).min(dot), aa, ink);
}

fn draw_vortac(x: f32, y: f32, aa: f32, ink: Rgba, acc: &mut [f32; 4]) {
    let hex_stroke = sd_hexagon(x, y, 6.4).abs() - 0.62;
    let lobes = sd_vortac_lobes(x, y);
    let dot = sd_circle(x, y, 1.15);
    blend_sdf(acc, hex_stroke.min(lobes).min(dot), aa, ink);
}

fn draw_tacan(x: f32, y: f32, aa: f32, ink: Rgba, acc: &mut [f32; 4]) {
    let body = sd_hexagon(x, y, 6.4).min(sd_tacan_lobes(x, y)).abs() - 0.62;
    let dot = sd_circle(x, y, 1.15);
    blend_sdf(acc, body.min(dot), aa, ink);
}

fn draw_dme(x: f32, y: f32, aa: f32, ink: Rgba, acc: &mut [f32; 4]) {
    let rect = sd_box(x, y, 7.85, 6.8).abs() - 0.62;
    let dot = sd_circle(x, y, 1.15);
    blend_sdf(acc, rect.min(dot), aa, ink);
}

fn draw_ndb(
    x: f32,
    y: f32,
    aa: f32,
    ifr_brown: bool,
    with_dme: bool,
    light_chart: bool,
    acc: &mut [f32; 4],
) {
    let ink = match (ifr_brown, light_chart) {
        (true, true) => NDB_IFR_LIGHT,
        (true, false) => NDB_IFR_DARK,
        (false, true) => NDB_VFR_LIGHT,
        (false, false) => NDB_VFR_DARK,
    };
    let mut sdf = sd_circle(x, y, 1.05);
    if with_dme {
        sdf = sdf.min(sd_box(x, y, 3.6, 3.6).abs() - 0.58);
        sdf = sdf.min(stipple_ring(x, y, 7.2, 18, 0.54));
        sdf = sdf.min(stipple_ring(x, y, 10.0, 24, 0.54));
    } else {
        sdf = sdf.min(sd_circle(x, y, 2.6).abs() - 0.55);
        sdf = sdf.min(stipple_ring(x, y, 5.0, 12, 0.54));
        sdf = sdf.min(stipple_ring(x, y, 7.7, 18, 0.54));
        sdf = sdf.min(stipple_ring(x, y, 10.4, 24, 0.54));
    }
    blend_sdf(acc, sdf, aa, ink);
}

fn draw_mag_rose(x: f32, y: f32, aa: f32, ink: Rgba, acc: &mut [f32; 4]) {
    let r_outer = 34.0_f32;
    let mut sdf = sd_circle(x, y, r_outer).abs() - 0.42;
    // Center-origin single-sided Magnetic North arrow pointing to 000° (-Y).
    sdf = sdf.min(sd_segment(x, y, 0.0, -4.0, 0.0, -(r_outer + 5.0)) - 0.48);
    sdf = sdf.min(sd_segment(x, y, 0.0, -(r_outer + 5.0), 4.2, -(r_outer - 1.5)) - 0.48);
    for deg_step in 0..36 {
        let deg = (deg_step as f32) * 10.0;
        let is_major = deg_step % 3 == 0;
        let r_in = if is_major {
            r_outer - 5.2
        } else {
            r_outer - 2.4
        };
        let rad = (deg - 90.0).to_radians();
        let (ca, sa) = (rad.cos(), rad.sin());
        let tick = sd_segment(x, y, r_in * ca, r_in * sa, r_outer * ca, r_outer * sa) - 0.36;
        sdf = sdf.min(tick);
    }
    blend_sdf(acc, sdf, aa, ink);
}

fn stipple_ring(x: f32, y: f32, radius: f32, count: usize, dot_r: f32) -> f32 {
    let mut best = 1e6_f32;
    for k in 0..count {
        let theta = (k as f32) * (2.0 * PI / (count as f32));
        best = best.min(sd_circle(
            x - radius * theta.cos(),
            y - radius * theta.sin(),
            dot_r,
        ));
    }
    best
}

fn sd_hexagon(x: f32, y: f32, r: f32) -> f32 {
    let kx = -0.866_025_4_f32;
    let ky = 0.5_f32;
    let kz = 0.577_350_27_f32;
    let mut px = x.abs();
    let mut py = y.abs();
    let dot = 2.0 * (kx * px + ky * py).min(0.0);
    px -= dot * kx;
    py -= dot * ky;
    px -= px.clamp(-kz * r, kz * r);
    py -= r;
    px.hypot(py) * py.signum()
}

fn sd_vortac_lobes(x: f32, y: f32) -> f32 {
    sd_lobe_boxes(x, y, 7.75, 1.35, 3.70)
}

fn sd_tacan_lobes(x: f32, y: f32) -> f32 {
    sd_lobe_boxes(x, y, 5.6, 3.20, 3.65)
}

fn sd_lobe_boxes(x: f32, y: f32, radial_center: f32, half_depth: f32, half_w: f32) -> f32 {
    let angles = [-PI / 6.0, -5.0 * PI / 6.0, PI * 0.5];
    let mut best = 1e6_f32;
    for angle in angles {
        let ca = angle.cos();
        let sa = angle.sin();
        let lx = ca * x + sa * y - radial_center;
        let ly = -sa * x + ca * y;
        best = best.min(sd_box(lx, ly, half_depth, half_w));
    }
    best
}
