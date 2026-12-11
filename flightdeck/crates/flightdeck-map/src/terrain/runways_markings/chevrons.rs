//! EMAS / stopway `45°` yellow chevrons and polygon ring geometry helpers for
//! FAA AC 150/5340-1M ground-draped runway markings.

use flightbag::{AirportRecord, VerticalDatum};
use flightdeck_link::planet::{Geodetic, LocalFrame, ecef_to_geodetic, geodetic_to_ecef};
use glam::DVec3;

use super::super::runways_iac::{append_line_feature, append_ring_polygon_feature, strip_ring};
use super::{EndSpec, RunwayMarkContext};

pub(super) fn append_center_stripes(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    start_m: f64,
    end_m: f64,
    stripe_w: f64,
) {
    let span = end_m - start_m;
    if span < 26.0 {
        return;
    }
    let ideal_stripe = 36.6_f64;
    let ideal_gap = 24.4_f64;
    let count = ((span + ideal_gap) / (ideal_stripe + ideal_gap))
        .round()
        .clamp(1.0, 80.0) as u32;
    let unit = span / (f64::from(count) * 1.5 - 0.5).max(1.0);
    let stripe_len = (unit * 0.90).min(ideal_stripe);
    let step = if count > 1 {
        (span - stripe_len) / f64::from(count - 1)
    } else {
        0.0
    };
    let half_sw = stripe_w * 0.5;

    for idx in 0..count {
        let s0 = start_m + f64::from(idx) * step;
        let s1 = (s0 + stripe_len).min(end_m);
        let ring = strip_ring(ctx.origin_ecef, ctx.fwd, ctx.right, s0, s1, half_sw);
        append_ring_polygon_feature(
            out,
            first,
            &format!("cl:{}:{}:{}", ctx.code, ctx.rwy_id, idx),
            "rwy_center_stripe",
            ctx.dest_flag,
            ctx.towered_flag,
            &ring,
        );
        let p0 = ecef_to_geodetic(ctx.origin_ecef + ctx.fwd * s0);
        let p1 = ecef_to_geodetic(ctx.origin_ecef + ctx.fwd * s1);
        append_line_feature(
            out,
            first,
            &format!("cl_ln:{}:{}:{}", ctx.code, ctx.rwy_id, idx),
            "rwy_center_stripe_line",
            ctx.dest_flag,
            ctx.towered_flag,
            &[[p0.lon_deg(), p0.lat_deg()], [p1.lon_deg(), p1.lat_deg()]],
        );
    }
}

pub(super) fn append_side_stripes(out: &mut String, first: &mut bool, ctx: &RunwayMarkContext<'_>) {
    let y0 = ctx.fill_start + 1.0;
    let y1 = ctx.fill_end - 1.0;
    if y1 - y0 < 50.0 {
        return;
    }
    let stripe_w = 0.90;
    let outer = (ctx.half_w - 0.6).max(2.0);
    let inner = (outer - stripe_w).max(1.2);
    for (tag, x0, x1) in [("l", -outer, -inner), ("r", inner, outer)] {
        let ring = strip_offset_ring(ctx.origin_ecef, ctx.fwd, ctx.right, (y0, y1), (x0, x1));
        append_ring_polygon_feature(
            out,
            first,
            &format!("side_{tag}:{}:{}", ctx.code, ctx.rwy_id),
            "rwy_side_stripe",
            ctx.dest_flag,
            ctx.towered_flag,
            &ring,
        );
        let mid_x = 0.5 * (x0 + x1);
        let p0 = ecef_to_geodetic(ctx.origin_ecef + ctx.fwd * y0 + ctx.right * mid_x);
        let p1 = ecef_to_geodetic(ctx.origin_ecef + ctx.fwd * y1 + ctx.right * mid_x);
        append_line_feature(
            out,
            first,
            &format!("side_ln_{tag}:{}:{}", ctx.code, ctx.rwy_id),
            "rwy_side_stripe_line",
            ctx.dest_flag,
            ctx.towered_flag,
            &[[p0.lon_deg(), p0.lat_deg()], [p1.lon_deg(), p1.lat_deg()]],
        );
    }
}

pub(super) fn append_displaced_arrows(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
) {
    let scale = (ctx.width_m / 45.0).clamp(0.45, 1.0);
    let tip_gap = 1.5;
    let th_len = (13.7 * scale).min((end.disp_m - tip_gap - 2.0).max(5.5));
    append_transverse_arrowheads(out, first, ctx, end, scale, tip_gap, th_len);
    append_centerline_lead_arrows(out, first, ctx, end, scale, tip_gap, th_len);
}

fn append_transverse_arrowheads(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
    scale: f64,
    tip_gap: f64,
    th_len: f64,
) {
    let count: u32 = if ctx.width_m >= 38.0 {
        4
    } else if ctx.width_m >= 22.0 {
        3
    } else {
        2
    };
    let lat_span = (ctx.half_w * 0.68).max(2.5);
    let max_hw = if count > 1 {
        (lat_span * 2.0 / f64::from(count - 1)) * 0.30
    } else {
        ctx.half_w * 0.35
    };
    let th_hw = (2.3 * scale).min(max_hw).clamp(1.0, 2.4);
    let arm_w = (1.05 * scale).clamp(0.55, 1.15);
    for idx in 0..count {
        let frac = f64::from(idx) / f64::from(count.saturating_sub(1).max(1)) * 2.0 - 1.0;
        let lat = frac * lat_span;
        let ring = barbed_arrowhead_ring(
            end.start_ecef,
            end.inward_fwd,
            end.inward_right,
            (end.disp_m - tip_gap, th_len, lat, th_hw, arm_w),
        );
        append_ring_polygon_feature(
            out,
            first,
            &format!("disp_th_{}:{}:{}:{}", end.suffix, ctx.code, ctx.rwy_id, idx),
            "rwy_disp_arrow",
            ctx.dest_flag,
            ctx.towered_flag,
            &ring,
        );
    }
}

fn append_centerline_lead_arrows(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
    scale: f64,
    tip_gap: f64,
    th_len: f64,
) {
    let head_len = 13.7 * scale;
    let shaft_len = 24.4 * scale;
    let arrow_total = head_len + shaft_len;
    let clearance = 12.0 * scale.max(0.6);
    let usable_disp = (end.disp_m - tip_gap - th_len - clearance).max(0.0);
    let head_hw = (2.75 * scale).min(ctx.half_w * 0.35);
    let shaft_hw = (0.55 * scale).clamp(0.38, 0.65);
    let arm_w = (1.05 * scale).clamp(0.55, 1.15);

    if usable_disp >= arrow_total {
        let pitch = 61.0 * scale.max(0.65);
        let max_arrows = ((usable_disp - arrow_total) / pitch).floor() as u32;
        let n_arrows = max_arrows.saturating_add(1).min(8);
        let first_tip = end.disp_m - tip_gap - th_len - clearance;
        for idx in 0..n_arrows {
            let tip = first_tip - f64::from(idx) * pitch;
            if tip - arrow_total < 2.0 {
                break;
            }
            let ring = lead_arrow_ring(
                end.start_ecef,
                end.inward_fwd,
                end.inward_right,
                (tip, head_len, shaft_len, head_hw, shaft_hw, arm_w),
            );
            append_ring_polygon_feature(
                out,
                first,
                &format!("disp_cl_{}:{}:{}:{}", end.suffix, ctx.code, ctx.rwy_id, idx),
                "rwy_disp_arrow",
                ctx.dest_flag,
                ctx.towered_flag,
                &ring,
            );
        }
    } else if usable_disp >= 10.0 {
        let fit_scale = (usable_disp / arrow_total).clamp(0.32, 1.0);
        let ring = lead_arrow_ring(
            end.start_ecef,
            end.inward_fwd,
            end.inward_right,
            (
                end.disp_m - tip_gap - th_len - clearance * 0.5,
                head_len * fit_scale,
                shaft_len * fit_scale,
                head_hw,
                shaft_hw,
                arm_w * fit_scale.max(0.65),
            ),
        );
        append_ring_polygon_feature(
            out,
            first,
            &format!("disp_cl_{}:{}:{}:0", end.suffix, ctx.code, ctx.rwy_id),
            "rwy_disp_arrow",
            ctx.dest_flag,
            ctx.towered_flag,
            &ring,
        );
    }
}

/// Emits yellow `45°` chevrons inside OSM/diagram stopway & EMAS overrun polygons.
pub(crate) fn append_emas_chevrons(
    out: &mut String,
    first: &mut bool,
    airport: &AirportRecord,
    datum: VerticalDatum,
    dest_flag: usize,
    towered_flag: usize,
    overruns: &[Vec<[f64; 2]>],
) {
    let code = airport.ids.primary.as_str();
    let axes = collect_paved_end_axes(airport, datum);
    if axes.is_empty() {
        return;
    }
    for (idx, ring) in overruns.iter().enumerate() {
        emit_chevrons_for_ring(
            out,
            first,
            code,
            idx,
            ring,
            &axes,
            (dest_flag, towered_flag),
        );
    }
}

fn collect_paved_end_axes(
    airport: &AirportRecord,
    datum: VerticalDatum,
) -> Vec<(DVec3, DVec3, DVec3, f64)> {
    let mut axes = Vec::new();
    for rwy in &airport.runways {
        if rwy.surface.is_unpaved() {
            continue;
        }
        for end in &rwy.ends {
            let Some(g) = airport.landing_runway(end.designator.as_str(), datum) else {
                continue;
            };
            let start = geodetic_to_ecef(&Geodetic::from_degrees(
                g.pavement_start.latitude_deg,
                g.pavement_start.longitude_deg,
                0.0,
            ));
            let far = geodetic_to_ecef(&Geodetic::from_degrees(
                g.far_end.latitude_deg,
                g.far_end.longitude_deg,
                0.0,
            ));
            let chord = far - start;
            let len = chord.length();
            if len < 25.0 {
                continue;
            }
            let fwd = chord / len;
            let start_geo = Geodetic::from_degrees(
                g.pavement_start.latitude_deg,
                g.pavement_start.longitude_deg,
                0.0,
            );
            let right = fwd
                .cross(LocalFrame::at(&start_geo).up())
                .normalize_or_zero();
            axes.push((start, fwd, right, (g.width_m * 0.5).max(9.0)));
        }
    }
    axes
}

fn emit_chevrons_for_ring(
    out: &mut String,
    first: &mut bool,
    code: &str,
    ring_idx: usize,
    ring: &[[f64; 2]],
    axes: &[(DVec3, DVec3, DVec3, f64)],
    (dest_flag, towered_flag): (usize, usize),
) {
    if ring.len() < 4 {
        return;
    }
    let mut sum = DVec3::ZERO;
    for &[lon, lat] in ring {
        sum += geodetic_to_ecef(&Geodetic::from_degrees(lat, lon, 0.0));
    }
    let centroid = sum / (ring.len() as f64);
    let Some(&(end_ecef, fwd, right, rwy_hw)) = axes.iter().min_by(|a, b| {
        (centroid - a.0)
            .length_squared()
            .total_cmp(&(centroid - b.0).length_squared())
    }) else {
        return;
    };
    if (centroid - end_ecef).length() > 260.0 {
        return;
    }

    let (mut min_a, mut max_a, mut min_r, mut max_r) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for &[lon, lat] in ring {
        let delta = geodetic_to_ecef(&Geodetic::from_degrees(lat, lon, 0.0)) - end_ecef;
        let a = delta.dot(fwd);
        let r = delta.dot(right);
        min_a = min_a.min(a);
        max_a = max_a.max(a);
        min_r = min_r.min(r);
        max_r = max_r.max(r);
    }
    let chev_hw = ((max_r - min_r) * 0.42).clamp(4.0, rwy_hw * 0.85);
    let center_r = 0.5 * (min_r + max_r);
    let end_a = max_a.min(-2.5);
    let start_a = min_a + 3.0;
    if end_a - start_a < 10.0 {
        return;
    }
    let mut apex_a = end_a - 2.0;
    let mut c_idx = 0_u32;
    while apex_a - chev_hw > start_a && c_idx < 12 {
        let chevron = chevron_polygon(end_ecef, fwd, right, (apex_a, center_r, chev_hw, 0.75));
        append_ring_polygon_feature(
            out,
            first,
            &format!("emas_chv:{code}:{ring_idx}:{c_idx}"),
            "emas_chevron",
            dest_flag,
            towered_flag,
            &chevron,
        );
        apex_a -= 15.0;
        c_idx = c_idx.wrapping_add(1);
    }
}

pub(super) fn strip_offset_ring(
    origin_ecef: DVec3,
    fwd: DVec3,
    right: DVec3,
    (s0, s1): (f64, f64),
    (r0, r1): (f64, f64),
) -> [[f64; 2]; 5] {
    let pt = |along: f64, across: f64| {
        let g = ecef_to_geodetic(origin_ecef + fwd * along + right * across);
        [g.lon_deg(), g.lat_deg()]
    };
    let p0 = pt(s0, r0);
    [p0, pt(s0, r1), pt(s1, r1), pt(s1, r0), p0]
}

fn barbed_arrowhead_ring(
    origin_ecef: DVec3,
    fwd: DVec3,
    right: DVec3,
    (tip_a, len, center_r, hw, arm_w): (f64, f64, f64, f64, f64),
) -> [[f64; 2]; 7] {
    let pt = |along: f64, across: f64| {
        let g = ecef_to_geodetic(origin_ecef + fwd * along + right * across);
        [g.lon_deg(), g.lat_deg()]
    };
    let hyp = hw.hypot(len);
    let horiz_cut = (arm_w * hyp / len.max(0.5)).min(hw * 0.78);
    let vert_drop = (arm_w * hyp / hw.max(0.5)).min(len * 0.72);
    let tip = pt(tip_a, center_r);
    [
        tip,
        pt(tip_a - len, center_r + hw),
        pt(tip_a - len, center_r + hw - horiz_cut),
        pt(tip_a - vert_drop, center_r),
        pt(tip_a - len, center_r - hw + horiz_cut),
        pt(tip_a - len, center_r - hw),
        tip,
    ]
}

fn lead_arrow_ring(
    origin_ecef: DVec3,
    fwd: DVec3,
    right: DVec3,
    (tip_a, head_len, shaft_len, head_hw, shaft_hw, arm_w): (f64, f64, f64, f64, f64, f64),
) -> [[f64; 2]; 10] {
    let pt = |along: f64, across: f64| {
        let g = ecef_to_geodetic(origin_ecef + fwd * along + right * across);
        [g.lon_deg(), g.lat_deg()]
    };
    let hyp = head_hw.hypot(head_len);
    let horiz_cut = (arm_w * hyp / head_len.max(0.5))
        .min((head_hw - shaft_hw) * 0.78)
        .max(0.15);
    let vert_drop = (arm_w * hyp / head_hw.max(0.5)).min(head_len * 0.65);
    let crotch_a = tip_a - vert_drop;
    let wing_a = tip_a - head_len;
    let tail_a = wing_a - shaft_len;
    let tip = pt(tip_a, 0.0);
    [
        tip,
        pt(wing_a, head_hw),
        pt(wing_a, head_hw - horiz_cut),
        pt(crotch_a, shaft_hw),
        pt(tail_a, shaft_hw),
        pt(tail_a, -shaft_hw),
        pt(crotch_a, -shaft_hw),
        pt(wing_a, -head_hw + horiz_cut),
        pt(wing_a, -head_hw),
        tip,
    ]
}

fn chevron_polygon(
    origin_ecef: DVec3,
    fwd: DVec3,
    right: DVec3,
    (apex_a, center_r, hw, half_band): (f64, f64, f64, f64),
) -> [[f64; 2]; 7] {
    let pt = |along: f64, across: f64| {
        let g = ecef_to_geodetic(origin_ecef + fwd * along + right * across);
        [g.lon_deg(), g.lat_deg()]
    };
    let p0 = pt(apex_a + half_band, center_r);
    [
        p0,
        pt(apex_a - hw + half_band, center_r + hw),
        pt(apex_a - hw - half_band, center_r + hw),
        pt(apex_a - half_band, center_r),
        pt(apex_a - hw - half_band, center_r - hw),
        pt(apex_a - hw + half_band, center_r - hw),
        p0,
    ]
}
