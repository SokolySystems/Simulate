//! FAA AC 150/5340-1M compliant ground-draped runway markings (displaced-threshold
//! lead-in arrows and transverse arrowheads, piano-key threshold bars, physical-metre
//! centreline stripes, aiming points, touchdown zones, side stripes, and stopway/EMAS
//! yellow chevrons) serialized into `airport_runways` GeoJSON polygons.

mod chevrons;
mod designators;

pub(crate) use chevrons::append_emas_chevrons;
use chevrons::{
    append_center_stripes, append_displaced_arrows, append_side_stripes, strip_offset_ring,
};
use glam::DVec3;
use sim_scenery::LandingRunwayGeometry;

use super::runways_iac::append_ring_polygon_feature;

/// FAA AC 150/5340-1M runway marking tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunwayMarkingClass {
    /// Basic visual runway (designator + centerline + aiming point/threshold on longer strips).
    Visual,
    /// Nonprecision instrument runway (approach lighting, VGSI, or lighted `>= 4,000 ft`).
    Nonprecision,
    /// Precision instrument runway (`ILS` / `LOC-GS`).
    Precision,
}

impl RunwayMarkingClass {
    pub(crate) fn classify(
        has_ils: bool,
        has_approach_lights: bool,
        has_vgsi: bool,
        lighted: bool,
        usable_len_m: f64,
        width_m: f64,
    ) -> Self {
        if has_ils {
            Self::Precision
        } else if has_approach_lights
            || has_vgsi
            || (lighted && usable_len_m >= 1_219.0 && width_m >= 23.0)
        {
            Self::Nonprecision
        } else {
            Self::Visual
        }
    }
}

/// Shared ECEF local metric frame along a single paved runway (`end_a -> end_b`).
pub(crate) struct RunwayMarkContext<'a> {
    pub(crate) code: &'a str,
    pub(crate) rwy_id: &'a str,
    pub(crate) origin_ecef: DVec3,
    pub(crate) fwd: DVec3,
    pub(crate) right: DVec3,
    pub(crate) len_m: f64,
    pub(crate) width_m: f64,
    pub(crate) half_w: f64,
    pub(crate) disp_a: f64,
    pub(crate) disp_b: f64,
    pub(crate) fill_start: f64,
    pub(crate) fill_end: f64,
    pub(crate) dest_flag: usize,
    pub(crate) towered_flag: usize,
}

struct EndSpec<'a> {
    suffix: &'a str,
    desig: &'a str,
    start_ecef: DVec3,
    inward_fwd: DVec3,
    inward_right: DVec3,
    disp_m: f64,
    usable_len_m: f64,
    class: RunwayMarkingClass,
}

/// Emits standard FAA AC 150/5340-1M painted runway markings for one hard-surfaced runway.
pub(crate) fn append_runway_markings_for_geom(
    out: &mut String,
    first: &mut bool,
    (code, rwy_id, desig_a, desig_b, dest_flag, towered_flag): (
        &str,
        &str,
        &str,
        &str,
        usize,
        usize,
    ),
    (origin_ecef, fwd, right, len_m, width_m, disp_a, disp_b, fill_start, fill_end): (
        DVec3,
        DVec3,
        DVec3,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
    ),
    geom: &LandingRunwayGeometry,
) {
    let ctx = RunwayMarkContext {
        code,
        rwy_id,
        origin_ecef,
        fwd,
        right,
        len_m,
        width_m,
        half_w: width_m * 0.5,
        disp_a,
        disp_b,
        fill_start,
        fill_end,
        dest_flag,
        towered_flag,
    };
    append_runway_markings(out, first, &ctx, (desig_a, desig_b), geom);
}

fn append_runway_markings(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    (desig_a, desig_b): (&str, &str),
    geom: &LandingRunwayGeometry,
) {
    let usable_len_m = (ctx.fill_end - ctx.fill_start).max(0.0);
    if usable_len_m < 90.0 {
        return;
    }
    let class_a = RunwayMarkingClass::classify(
        geom.has_ils,
        geom.has_approach_lights,
        geom.has_vgsi,
        geom.lighted,
        usable_len_m,
        ctx.width_m,
    );
    let class_b = RunwayMarkingClass::classify(
        geom.reciprocal_has_ils,
        geom.reciprocal_has_approach_lights,
        geom.reciprocal_has_vgsi,
        geom.lighted,
        usable_len_m,
        ctx.width_m,
    );

    let end_a = EndSpec {
        suffix: "a",
        desig: desig_a,
        start_ecef: ctx.origin_ecef,
        inward_fwd: ctx.fwd,
        inward_right: ctx.right,
        disp_m: ctx.disp_a,
        usable_len_m,
        class: class_a,
    };
    let end_b = EndSpec {
        suffix: "b",
        desig: desig_b,
        start_ecef: ctx.origin_ecef + ctx.fwd * ctx.len_m,
        inward_fwd: -ctx.fwd,
        inward_right: -ctx.right,
        disp_m: ctx.disp_b,
        usable_len_m,
        class: class_b,
    };

    let clear_a = append_end_markings(out, first, ctx, &end_a);
    let clear_b = append_end_markings(out, first, ctx, &end_b);
    let stripe_w =
        if class_a == RunwayMarkingClass::Precision || class_b == RunwayMarkingClass::Precision {
            0.90
        } else {
            0.45
        };
    append_center_stripes(
        out,
        first,
        ctx,
        ctx.fill_start + clear_a,
        ctx.fill_end - clear_b,
        stripe_w,
    );
    if class_a == RunwayMarkingClass::Precision
        || class_b == RunwayMarkingClass::Precision
        || ((class_a == RunwayMarkingClass::Nonprecision
            || class_b == RunwayMarkingClass::Nonprecision)
            && ctx.width_m >= 30.0)
    {
        append_side_stripes(out, first, ctx);
    }
}

fn append_end_markings(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
) -> f64 {
    if end.disp_m > 12.0 {
        append_displaced_arrows(out, first, ctx, end);
    }
    let has_piano = end.class != RunwayMarkingClass::Visual
        || (end.usable_len_m >= 1_219.0 && ctx.width_m >= 23.0);
    let piano_end_offset_m = if has_piano {
        6.0 + append_piano_keys(out, first, ctx, end)
    } else {
        0.0
    };
    let desig_end_offset_m =
        designators::append_designator_markings(out, first, ctx, end, piano_end_offset_m);
    let has_aim = end.usable_len_m >= 900.0
        && (end.class != RunwayMarkingClass::Visual
            || (end.usable_len_m >= 1_219.0 && ctx.width_m >= 20.0));
    if has_aim {
        append_aiming_point(out, first, ctx, end);
    }
    if end.class == RunwayMarkingClass::Precision
        && end.usable_len_m >= 1_219.0
        && ctx.width_m >= 22.0
    {
        append_touchdown_zone(out, first, ctx, end);
    }
    let scale = (ctx.width_m / 30.0).clamp(0.42, 1.0);
    desig_end_offset_m + 12.0 * scale
}

fn append_piano_keys(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
) -> f64 {
    let half_count: u32 = if ctx.width_m >= 58.0 {
        8
    } else if ctx.width_m >= 44.0 {
        6
    } else if ctx.width_m >= 29.0 {
        4
    } else if ctx.width_m >= 22.0 {
        3
    } else {
        2
    };
    let key_len = (end.usable_len_m * 0.10).clamp(20.0, 45.7);
    let y0 = end.disp_m + 6.0;
    let y1 = y0 + key_len;
    let inner_gap = (ctx.width_m * 0.05).clamp(1.6, 2.4);
    let outer_pad = (ctx.width_m * 0.05).clamp(1.0, 2.0);
    let usable_lat = (ctx.half_w - outer_pad - inner_gap).max(2.0);
    let pitch = usable_lat / f64::from(half_count);
    let half_stripe = (pitch * 0.27).clamp(0.45, 0.90);

    for side in [-1.0_f64, 1.0_f64] {
        let side_tag = if side < 0.0 { "l" } else { "r" };
        for idx in 0..half_count {
            let center_lat = side * (inner_gap + (f64::from(idx) + 0.5) * pitch);
            let ring = strip_offset_ring(
                end.start_ecef,
                end.inward_fwd,
                end.inward_right,
                (y0, y1),
                (center_lat - half_stripe, center_lat + half_stripe),
            );
            append_ring_polygon_feature(
                out,
                first,
                &format!(
                    "pk_{}_{}:{}:{}:{}",
                    end.suffix, side_tag, ctx.code, ctx.rwy_id, idx
                ),
                "rwy_mark",
                ctx.dest_flag,
                ctx.towered_flag,
                &ring,
            );
        }
    }
    key_len
}

fn append_aiming_point(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
) {
    let dist = 305.0_f64;
    let aim_len = 45.7_f64;
    if dist + aim_len + 80.0 > end.usable_len_m * 0.52 {
        return;
    }
    let y0 = end.disp_m + dist;
    let y1 = y0 + aim_len;
    let block_w = (ctx.width_m * 0.16).clamp(2.6, 8.8);
    let lat_center = (ctx.half_w * 0.52).min(ctx.half_w - block_w * 0.5 - 1.2);
    if lat_center - block_w * 0.5 < 2.2 {
        return;
    }
    for side in [-1.0_f64, 1.0_f64] {
        let side_tag = if side < 0.0 { "l" } else { "r" };
        let c = side * lat_center;
        let ring = strip_offset_ring(
            end.start_ecef,
            end.inward_fwd,
            end.inward_right,
            (y0, y1),
            (c - block_w * 0.5, c + block_w * 0.5),
        );
        append_ring_polygon_feature(
            out,
            first,
            &format!(
                "aim_{}_{}:{}:{}",
                end.suffix, side_tag, ctx.code, ctx.rwy_id
            ),
            "rwy_aim_mark",
            ctx.dest_flag,
            ctx.towered_flag,
            &ring,
        );
    }
}

fn append_touchdown_zone(
    out: &mut String,
    first: &mut bool,
    ctx: &RunwayMarkContext<'_>,
    end: &EndSpec<'_>,
) {
    let bar_len = 22.9;
    let bar_w = if ctx.width_m >= 36.0 { 1.2 } else { 0.95 };
    let bar_gap = 1.5;
    let max_from_thr = (end.usable_len_m * 0.5 - 275.0).max(0.0);
    let inner_anchor = (ctx.half_w * 0.42).max(4.0);

    for (group_idx, &(dist_m, bars)) in [
        (152.0_f64, 3_u32),
        (457.0_f64, 2_u32),
        (610.0_f64, 2_u32),
        (762.0_f64, 1_u32),
        (914.0_f64, 1_u32),
    ]
    .iter()
    .enumerate()
    {
        if dist_m + bar_len > max_from_thr {
            break;
        }
        let y0 = end.disp_m + dist_m;
        let y1 = y0 + bar_len;
        let w = if bars == 1 { bar_w * 1.5 } else { bar_w };
        for side in [-1.0_f64, 1.0_f64] {
            let side_tag = if side < 0.0 { "l" } else { "r" };
            for b in 0..bars {
                let offset = inner_anchor + f64::from(b) * (w + bar_gap);
                if offset + w > ctx.half_w - 1.2 {
                    break;
                }
                let (x0, x1) = if side < 0.0 {
                    (-(offset + w), -offset)
                } else {
                    (offset, offset + w)
                };
                let ring = strip_offset_ring(
                    end.start_ecef,
                    end.inward_fwd,
                    end.inward_right,
                    (y0, y1),
                    (x0, x1),
                );
                append_ring_polygon_feature(
                    out,
                    first,
                    &format!(
                        "tdz_{}_{}:{}:{}:{}:{}",
                        end.suffix, side_tag, ctx.code, ctx.rwy_id, group_idx, b
                    ),
                    "rwy_tdz_mark",
                    ctx.dest_flag,
                    ctx.towered_flag,
                    &ring,
                );
            }
        }
    }
}
