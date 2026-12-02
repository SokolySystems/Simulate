//! FAA CUG & ForeFlight Airport SDF glyphs: towered/non-towered, hard/extended/soft/private/
//! heliport/seaplane/military, outer fuel ticks (`+`), and 12 o'clock rotating beacon star (`★`).

use std::f32::consts::{PI, TAU};

use super::{Rgba, blend_sdf, halo_for, sd_box, sd_circle, sd_segment};

const FAA_BLUE: Rgba = Rgba(24.0 / 255.0, 104.0 / 255.0, 198.0 / 255.0, 1.0);
const FAA_BLUE_DARK: Rgba = Rgba(56.0 / 255.0, 152.0 / 255.0, 248.0 / 255.0, 1.0);
const FAA_MAGENTA: Rgba = Rgba(176.0 / 255.0, 32.0 / 255.0, 120.0 / 255.0, 1.0);
const FAA_MAGENTA_DARK: Rgba = Rgba(232.0 / 255.0, 74.0 / 255.0, 168.0 / 255.0, 1.0);
const FAA_CYAN: Rgba = Rgba(14.0 / 255.0, 148.0 / 255.0, 184.0 / 255.0, 1.0);
const FAA_CYAN_DARK: Rgba = Rgba(48.0 / 255.0, 206.0 / 255.0, 232.0 / 255.0, 1.0);
const RUNWAY_WHITE: Rgba = Rgba(250.0 / 255.0, 252.0 / 255.0, 1.0, 1.0);

#[derive(Clone, Copy)]
pub(crate) enum AirportInk {
    Blue,
    Magenta,
    Cyan,
}

impl AirportInk {
    const fn rgba(self, light_chart: bool) -> Rgba {
        match (self, light_chart) {
            (Self::Blue, true) => FAA_BLUE,
            (Self::Blue, false) => FAA_BLUE_DARK,
            (Self::Magenta, true) => FAA_MAGENTA,
            (Self::Magenta, false) => FAA_MAGENTA_DARK,
            (Self::Cyan, true) => FAA_CYAN,
            (Self::Cyan, false) => FAA_CYAN_DARK,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum AirportGlyphKind {
    HardCircle,
    ExtendedHard,
    SoftOpenCircle,
    PrivateR,
    HeliportH,
    SeaplaneAnchor,
    MilitaryDoubleRing,
    OverviewCircle,
    OverviewMilitary,
    StandaloneBeacon,
}

#[derive(Clone, Copy)]
pub(crate) struct AirportSpriteSpec {
    pub kind: AirportGlyphKind,
    pub ink: AirportInk,
    pub has_fuel: bool,
    pub has_beacon: bool,
    pub primary_hdg_deg: f32,
    pub secondary_hdg_deg: Option<f32>,
}

fn parse_ink(tok: &str) -> Option<AirportInk> {
    match tok {
        "b" => Some(AirportInk::Blue),
        "m" => Some(AirportInk::Magenta),
        "c" => Some(AirportInk::Cyan),
        _ => None,
    }
}

impl AirportSpriteSpec {
    pub fn parse(raw: &str) -> Option<Self> {
        if let Some(legacy) = parse_legacy_alias(raw) {
            return Some(legacy);
        }
        let rest = raw.strip_prefix("apt_")?;
        let mut iter = rest.split('_');
        let kind_tok = iter.next()?;
        if kind_tok == "beacon" {
            let ink = parse_ink(iter.next()?)?;
            return Some(Self {
                kind: AirportGlyphKind::StandaloneBeacon,
                ink,
                has_fuel: false,
                has_beacon: false,
                primary_hdg_deg: 0.0,
                secondary_hdg_deg: None,
            });
        }
        if kind_tok == "ov" {
            let sub = iter.next()?;
            return Some(if sub == "mil" {
                Self {
                    kind: AirportGlyphKind::OverviewMilitary,
                    ink: AirportInk::Blue,
                    has_fuel: false,
                    has_beacon: false,
                    primary_hdg_deg: 0.0,
                    secondary_hdg_deg: None,
                }
            } else {
                Self {
                    kind: AirportGlyphKind::OverviewCircle,
                    ink: parse_ink(sub)?,
                    has_fuel: iter.any(|t| t == "f"),
                    has_beacon: false,
                    primary_hdg_deg: 0.0,
                    secondary_hdg_deg: None,
                }
            });
        }
        let kind = match kind_tok {
            "h" => AirportGlyphKind::HardCircle,
            "xl" => AirportGlyphKind::ExtendedHard,
            "s" => AirportGlyphKind::SoftOpenCircle,
            "r" => AirportGlyphKind::PrivateR,
            "heli" => AirportGlyphKind::HeliportH,
            "sea" => AirportGlyphKind::SeaplaneAnchor,
            "mil" => AirportGlyphKind::MilitaryDoubleRing,
            _ => return None,
        };
        let ink = parse_ink(iter.next()?)?;
        let mut has_fuel = false;
        let mut has_beacon = false;
        let mut primary_hdg_deg = 0.0_f32;
        let mut secondary_hdg_deg = None;
        for tok in iter {
            if tok == "f" {
                has_fuel = true;
            } else if tok == "b" {
                has_beacon = true;
            } else if let Some(deg_str) = tok.strip_prefix('r') {
                primary_hdg_deg = deg_str.parse::<f32>().ok()?;
            } else {
                let deg_str = tok.strip_prefix('x')?;
                secondary_hdg_deg = deg_str.parse::<f32>().ok();
            }
        }
        Some(Self {
            kind,
            ink,
            has_fuel,
            has_beacon,
            primary_hdg_deg,
            secondary_hdg_deg,
        })
    }

    pub const fn canvas_points(self) -> f32 {
        match self.kind {
            AirportGlyphKind::StandaloneBeacon => 28.0,
            AirportGlyphKind::OverviewCircle | AirportGlyphKind::OverviewMilitary => 26.0,
            _ if self.has_beacon => 44.0,
            _ => 32.0,
        }
    }

    pub fn sample(self, x: f32, y: f32, aa: f32, light_chart: bool, acc: &mut [f32; 4]) {
        let (halo, halo_w) = halo_for(light_chart);
        let ink = self.ink.rgba(light_chart);
        match self.kind {
            AirportGlyphKind::HardCircle => {
                self.draw_hard_circle(x, y, aa, ink, halo, halo_w, acc);
            }
            AirportGlyphKind::ExtendedHard => {
                self.draw_extended_hard(x, y, aa, ink, halo, halo_w, acc);
            }
            AirportGlyphKind::SoftOpenCircle => {
                self.draw_soft_open(x, y, aa, ink, halo, halo_w, acc);
            }
            AirportGlyphKind::PrivateR => self.draw_private_r(x, y, aa, ink, halo, halo_w, acc),
            AirportGlyphKind::HeliportH => self.draw_heliport_h(x, y, aa, ink, halo, halo_w, acc),
            AirportGlyphKind::SeaplaneAnchor => {
                self.draw_seaplane_anchor(x, y, aa, ink, halo, halo_w, acc);
            }
            AirportGlyphKind::MilitaryDoubleRing => {
                self.draw_military_ring(x, y, aa, ink, halo, halo_w, acc);
            }
            AirportGlyphKind::OverviewCircle => {
                self.draw_overview_circle(x, y, aa, ink, halo, halo_w, acc);
            }
            AirportGlyphKind::OverviewMilitary => {
                self.draw_overview_military(x, y, aa, ink, halo, halo_w, acc);
            }
            AirportGlyphKind::StandaloneBeacon => {
                self.draw_standalone_beacon(x, y, aa, ink, halo, halo_w, acc);
            }
        }
        if self.has_beacon {
            let y_star = if self.has_fuel { -15.6 } else { -13.2 };
            // IAC 2 Appendix 9: rotating airport beacon is an open-centered 5-point star (>= TAC size).
            let star = sd_star5(x, y - y_star, 4.7, 1.92).max(-sd_circle(x, y - y_star, 1.25));
            blend_sdf(acc, star - halo_w * 0.85, aa, halo);
            blend_sdf(acc, star, aa, ink);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_hard_circle(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        // IAC 2 Appendix 5: solid airport-colored disc with opaque white oriented runway bars.
        let mut disc = sd_circle(x, y, 8.4);
        if self.has_fuel {
            disc = disc.min(sd_fuel_ticks(x, y, 7.8, 11.4));
        }
        blend_sdf(acc, disc - halo_w, aa, halo);
        blend_sdf(acc, disc, aa, ink);
        let rwy = sd_runway_slots(x, y, self.primary_hdg_deg, self.secondary_hdg_deg, 6.9, 1.25)
            .max(sd_circle(x, y, 7.5));
        blend_sdf(acc, rwy, aa, RUNWAY_WHITE);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_extended_hard(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        // IAC 2 Appendix 5 (> 8,069' pattern): white runway bars with airport-colored outline.
        let hub = sd_circle(x, y, 6.2);
        let rwy_outer =
            sd_runway_slots(x, y, self.primary_hdg_deg, self.secondary_hdg_deg, 10.2, 1.85);
        let rwy_inner =
            sd_runway_slots(x, y, self.primary_hdg_deg, self.secondary_hdg_deg, 9.0, 0.85);
        let mut outline = hub.min(rwy_outer);
        if self.has_fuel {
            outline = outline.min(sd_fuel_ticks(x, y, 5.8, 8.8));
        }
        blend_sdf(acc, outline - halo_w, aa, halo);
        blend_sdf(acc, outline, aa, ink);
        blend_sdf(acc, rwy_inner, aa, RUNWAY_WHITE);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_soft_open(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        let mut fg = sd_circle(x, y, 7.0).abs() - 1.45;
        if self.has_fuel {
            fg = fg.min(sd_fuel_ticks(x, y, 8.1, 11.2));
        }
        blend_sdf(acc, fg - halo_w, aa, halo);
        blend_sdf(acc, fg, aa, ink);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_private_r(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        let mut ring = sd_circle(x, y, 8.4).abs() - 1.25;
        if self.has_fuel {
            ring = ring.min(sd_fuel_ticks(x, y, 9.0, 11.8));
        }
        let combined = ring.min(sd_letter_r(x, y));
        blend_sdf(acc, combined - halo_w, aa, halo);
        blend_sdf(acc, combined, aa, ink);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_heliport_h(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        let mut ring = sd_circle(x, y, 8.4).abs() - 1.25;
        if self.has_fuel {
            ring = ring.min(sd_fuel_ticks(x, y, 9.0, 11.8));
        }
        let combined = ring.min(sd_letter_h(x, y));
        blend_sdf(acc, combined - halo_w, aa, halo);
        blend_sdf(acc, combined, aa, ink);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_seaplane_anchor(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        let eye = sd_circle(x, y + 7.2, 1.7).abs() - 0.9;
        let shank = sd_segment(x, y, 0.0, -5.5, 0.0, 7.2) - 1.08;
        let stock = sd_segment(x, y, -4.4, -3.5, 4.4, -3.5) - 1.02;
        let arc_a = (y - 0.6).atan2(x).clamp(0.18, PI - 0.18);
        let arc_pt = (6.6 * arc_a.cos(), 0.6 + 6.6 * arc_a.sin());
        let arc = (x - arc_pt.0).hypot(y - arc_pt.1) - 1.08;
        let l_tip = (6.6 * (PI - 0.18).cos(), 0.6 + 6.6 * (PI - 0.18).sin());
        let r_tip = (6.6 * 0.18_f32.cos(), 0.6 + 6.6 * 0.18_f32.sin());
        let fluke_l = sd_segment(x, y, l_tip.0, l_tip.1, l_tip.0 + 1.4, l_tip.1 - 2.1) - 1.0;
        let fluke_r = sd_segment(x, y, r_tip.0, r_tip.1, r_tip.0 - 1.4, r_tip.1 - 2.1) - 1.0;
        let mut anchor = eye.min(shank).min(stock).min(arc).min(fluke_l).min(fluke_r);
        if self.has_fuel {
            anchor = anchor.min(sd_fuel_ticks(x, y, 9.0, 11.8));
        }
        blend_sdf(acc, anchor - halo_w, aa, halo);
        blend_sdf(acc, anchor, aa, ink);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_military_ring(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        let outer = sd_circle(x, y, 7.5).abs() - 1.1;
        let inner = sd_circle(x, y, 4.45).abs() - 1.05;
        let combined = outer.min(inner);
        blend_sdf(acc, combined - halo_w, aa, halo);
        blend_sdf(acc, combined, aa, ink);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_overview_circle(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        // Bold IAC-proportioned hollow overview ring (`D_in / D_out = 0.44`).
        let mut fg = sd_circle(x, y, 4.475).abs() - 1.725;
        if self.has_fuel {
            fg = fg.min(sd_fuel_ticks(x, y, 5.8, 8.4));
        }
        blend_sdf(acc, fg - halo_w, aa, halo);
        blend_sdf(acc, fg, aa, ink);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_overview_military(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        let outer = sd_circle(x, y, 5.55).abs() - 0.85;
        let inner = sd_circle(x, y, 3.28).abs() - 0.78;
        let combined = outer.min(inner);
        blend_sdf(acc, combined - halo_w, aa, halo);
        blend_sdf(acc, combined, aa, ink);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_standalone_beacon(
        self,
        x: f32,
        y: f32,
        aa: f32,
        ink: Rgba,
        halo: Rgba,
        halo_w: f32,
        acc: &mut [f32; 4],
    ) {
        // Minimum IAC 2 Sectional/TAC rotating beacon diameter (`14.4 pt` >= `0.100"`).
        let star = sd_star5(x, y, 7.2, 2.95).max(-sd_circle(x, y, 1.95));
        blend_sdf(acc, star - halo_w * 0.85, aa, halo);
        blend_sdf(acc, star, aa, ink);
    }
}

fn parse_legacy_alias(raw: &str) -> Option<AirportSpriteSpec> {
    let (kind, ink, has_fuel) = match raw {
        "apt_towered_hard" => (AirportGlyphKind::HardCircle, AirportInk::Blue, true),
        "apt_nontowered_hard" => (AirportGlyphKind::HardCircle, AirportInk::Magenta, true),
        "apt_towered_soft" => (AirportGlyphKind::SoftOpenCircle, AirportInk::Blue, false),
        "apt_nontowered_soft" => (AirportGlyphKind::SoftOpenCircle, AirportInk::Magenta, false),
        "apt_water" => (AirportGlyphKind::SeaplaneAnchor, AirportInk::Cyan, false),
        _ => return None,
    };
    Some(AirportSpriteSpec {
        kind,
        ink,
        has_fuel,
        has_beacon: false,
        primary_hdg_deg: 0.0,
        secondary_hdg_deg: None,
    })
}

fn sd_fuel_ticks(x: f32, y: f32, r_in: f32, r_out: f32) -> f32 {
    let mid = (r_in + r_out) * 0.5;
    let hlen = (r_out - r_in) * 0.5;
    let hw = 1.15;
    let top = sd_box(x, y + mid, hw, hlen);
    let bot = sd_box(x, y - mid, hw, hlen);
    let lft = sd_box(x + mid, y, hlen, hw);
    let rgt = sd_box(x - mid, y, hlen, hw);
    top.min(bot).min(lft).min(rgt)
}

fn sd_runway_slots(
    x: f32,
    y: f32,
    prim_deg: f32,
    sec_deg: Option<f32>,
    half_len: f32,
    half_w: f32,
) -> f32 {
    let d1 = sd_rotated_bar(x, y, prim_deg, half_len, half_w);
    match sec_deg {
        Some(deg2) => d1.min(sd_rotated_bar(x, y, deg2, half_len * 0.85, half_w * 0.88)),
        None => d1,
    }
}

fn sd_rotated_bar(x: f32, y: f32, deg: f32, half_len: f32, half_w: f32) -> f32 {
    let rad = deg.to_radians();
    let ca = rad.cos();
    let sa = rad.sin();
    let lx = ca * x + sa * y;
    let ly = -sa * x + ca * y;
    sd_box(lx, ly, half_w, half_len)
}

fn sd_letter_h(x: f32, y: f32) -> f32 {
    let left = sd_segment(x, y, -2.6, -3.7, -2.6, 3.7) - 0.98;
    let right = sd_segment(x, y, 2.6, -3.7, 2.6, 3.7) - 0.98;
    let mid = sd_segment(x, y, -2.6, 0.0, 2.6, 0.0) - 0.92;
    left.min(right).min(mid)
}

fn sd_letter_r(x: f32, y: f32) -> f32 {
    let stem = sd_segment(x, y, -2.4, -3.8, -2.4, 3.8) - 0.92;
    let top = sd_segment(x, y, -2.4, -3.8, 0.5, -3.8) - 0.92;
    let mid = sd_segment(x, y, -2.4, 0.0, 0.5, 0.0) - 0.92;
    let a = (y + 1.9).atan2(x - 0.5).clamp(-PI * 0.5, PI * 0.5);
    let arc_pt = (0.5 + 1.9 * a.cos(), -1.9 + 1.9 * a.sin());
    let loop_arc = (x - arc_pt.0).hypot(y - arc_pt.1) - 0.92;
    let leg = sd_segment(x, y, 0.25, 0.0, 2.6, 3.8) - 0.92;
    stem.min(top).min(mid).min(loop_arc).min(leg)
}

fn sd_star5(x: f32, y: f32, r_outer: f32, r_inner: f32) -> f32 {
    // 5-point star centered at origin using angular symmetry in 72° sectors.
    let a = y.atan2(x) + PI * 0.5;
    let sector = TAU / 5.0;
    let wrapped = ((a + sector * 0.5).rem_euclid(sector) - sector * 0.5).abs();
    let rad = x.hypot(y);
    let px = rad * wrapped.cos();
    let py = rad * wrapped.sin();
    let tip = (r_outer, 0.0_f32);
    let valley = (r_inner * (sector * 0.5).cos(), r_inner * (sector * 0.5).sin());
    let edge = sd_segment(px, py, tip.0, tip.1, valley.0, valley.1);
    let inside = (py * (tip.0 - valley.0) + (px - tip.0) * valley.1) <= 0.0;
    if inside { -edge } else { edge }
}
