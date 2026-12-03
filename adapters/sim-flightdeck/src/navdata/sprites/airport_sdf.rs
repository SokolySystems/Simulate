//! Analytical SDF shape primitives for FAA airport glyphs (fuel ticks, runways, `R`/`H`, star).

use std::f32::consts::{PI, TAU};

use super::{sd_box, sd_segment};

pub(super) fn sd_fuel_ticks(x: f32, y: f32, r_in: f32, r_out: f32) -> f32 {
    let mid = (r_in + r_out) * 0.5;
    let hlen = (r_out - r_in) * 0.5;
    let hw = 1.15;
    let top = sd_box(x, y + mid, hw, hlen);
    let bot = sd_box(x, y - mid, hw, hlen);
    let lft = sd_box(x + mid, y, hlen, hw);
    let rgt = sd_box(x - mid, y, hlen, hw);
    top.min(bot).min(lft).min(rgt)
}

pub(super) fn sd_runway_slots(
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

pub(super) fn sd_rotated_bar(x: f32, y: f32, deg: f32, half_len: f32, half_w: f32) -> f32 {
    let rad = deg.to_radians();
    let ca = rad.cos();
    let sa = rad.sin();
    let lx = ca * x + sa * y;
    let ly = -sa * x + ca * y;
    sd_box(lx, ly, half_w, half_len)
}

pub(super) fn sd_letter_h(x: f32, y: f32) -> f32 {
    let left = sd_segment(x, y, -2.6, -3.7, -2.6, 3.7) - 0.98;
    let right = sd_segment(x, y, 2.6, -3.7, 2.6, 3.7) - 0.98;
    let mid = sd_segment(x, y, -2.6, 0.0, 2.6, 0.0) - 0.92;
    left.min(right).min(mid)
}

pub(super) fn sd_letter_r(x: f32, y: f32) -> f32 {
    let stem = sd_segment(x, y, -2.4, -3.8, -2.4, 3.8) - 0.92;
    let top = sd_segment(x, y, -2.4, -3.8, 0.5, -3.8) - 0.92;
    let mid = sd_segment(x, y, -2.4, 0.0, 0.5, 0.0) - 0.92;
    let a = (y + 1.9).atan2(x - 0.5).clamp(-PI * 0.5, PI * 0.5);
    let arc_pt = (0.5 + 1.9 * a.cos(), -1.9 + 1.9 * a.sin());
    let loop_arc = (x - arc_pt.0).hypot(y - arc_pt.1) - 0.92;
    let leg = sd_segment(x, y, 0.25, 0.0, 2.6, 3.8) - 0.92;
    stem.min(top).min(mid).min(loop_arc).min(leg)
}

pub(super) fn sd_star5(x: f32, y: f32, r_outer: f32, r_inner: f32) -> f32 {
    // 5-point star centered at origin using angular symmetry in 72° sectors.
    let a = y.atan2(x) + PI * 0.5;
    let sector = TAU / 5.0;
    let wrapped = ((a + sector * 0.5).rem_euclid(sector) - sector * 0.5).abs();
    let rad = x.hypot(y);
    let px = rad * wrapped.cos();
    let py = rad * wrapped.sin();
    let tip = (r_outer, 0.0_f32);
    let valley = (
        r_inner * (sector * 0.5).cos(),
        r_inner * (sector * 0.5).sin(),
    );
    let edge = sd_segment(px, py, tip.0, tip.1, valley.0, valley.1);
    let inside = (py * (tip.0 - valley.0) + (px - tip.0) * valley.1) <= 0.0;
    if inside { -edge } else { edge }
}
