//! FAA AC 150/5340-1M Pattern A hold-short bars (and taxiway-to-runway SPHPS / enhanced
//! centerlines) for 3D Synthetic / Combined Vision (`SVS` / `XVS`).
//!
//! Per FAA AC 150/5340-1M §3.3, intersecting runways receive ground-draped Pattern A
//! hold-short lines across each crossing runway WITHOUT red Surface Painted Holding
//! Position Signs (SPHPS) or enhanced taxiway centerlines.

use glam::DVec3;
use maplibre::overlay::OverlayMesh;
use sim_scenery::{
    AirportRecord, CatalogVerticalDatum, LandingRunwayGeometry, builtin_airport_database,
    position_to_geodetic,
};

use super::{
    CHORD_DEPTH_CLEARANCE_M, VISUAL_LIFT_M,
    clip::{push_clipped_quad, vertex_with_clearance},
    sea_globe,
};
use crate::pose::{ConformalFrameStamp, geodetic_zero_from_globe_vec, sphere_enu_basis};

const HOLD_BACKING_COLOR: [f32; 4] = [0.06, 0.08, 0.11, 0.90];
const HOLD_YELLOW_COLOR: [f32; 4] = [1.0, 0.84, 0.14, 0.96];
const SPHPS_RED_COLOR: [f32; 4] = [0.78, 0.11, 0.12, 0.96];

/// Emits FAA AC 150/5340-1M Pattern A hold-short bars on `rwy` at every interior
/// intersection with sibling hard-surfaced runways at the same airport (Pattern A ONLY).
pub(super) fn append_runway_intersection_holds(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    rwy: &LandingRunwayGeometry,
) {
    if rwy.surface.is_unpaved() {
        return;
    }
    let Some(airport) = find_owning_airport(rwy) else {
        return;
    };
    let datum = CatalogVerticalDatum::OrthometricMslEgm96.into();
    let siblings: Vec<LandingRunwayGeometry> = airport
        .runways
        .iter()
        .filter(|rec| !rec.surface.is_unpaved())
        .filter_map(|rec| {
            let [end_a, _] = &rec.ends;
            airport.landing_runway(end_a.designator.as_str(), datum)
        })
        .collect();
    append_intersection_holds_against(mesh, stamp, viewport_px, rwy, &siblings);
}

pub(super) fn append_intersection_holds_against(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    rwy: &LandingRunwayGeometry,
    siblings: &[LandingRunwayGeometry],
) {
    let body_r = stamp.render_body.radius_meters;
    let origin = sea_globe(stamp.render_body, &position_to_geodetic(rwy.pavement_start));
    let far = sea_globe(stamp.render_body, &position_to_geodetic(rwy.far_end));
    let Some(up) = (origin / body_r.max(1.0)).try_normalize() else {
        return;
    };
    let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::X);
    let north = up.cross(east).try_normalize().unwrap_or(DVec3::Y);
    let len_m = (far - origin).length();
    if len_m < 80.0 {
        return;
    }
    let dir_rwy = (far - origin) / len_m;
    let vis_msl = rwy.threshold_elevation_msl_m + VISUAL_LIFT_M + 0.04;
    let clear_msl = vis_msl + CHORD_DEPTH_CLEARANCE_M;

    for sib in siblings {
        if sib.surface.is_unpaved() {
            continue;
        }
        let sa = sea_globe(stamp.render_body, &position_to_geodetic(sib.pavement_start)) - origin;
        let sb = sea_globe(stamp.render_body, &position_to_geodetic(sib.far_end)) - origin;
        let a_xy = (sa.dot(east), sa.dot(north));
        let b_xy = (sb.dot(east), sb.dot(north));
        let r_xy = ((far - origin).dot(east), (far - origin).dot(north));
        let Some((t_held, _t_sib)) = seg_intersect((0.0, 0.0), r_xy, a_xy, b_xy) else {
            continue;
        };
        if !(0.02..=0.98).contains(&t_held) {
            continue;
        }
        let sib_vec = (b_xy.0 - a_xy.0, b_xy.1 - a_xy.1);
        let sib_len = sib_vec.0.hypot(sib_vec.1);
        let rwy_len_2d = r_xy.0.hypot(r_xy.1);
        if sib_len < 50.0 || rwy_len_2d < 50.0 {
            continue;
        }
        let cross = ((r_xy.0 / rwy_len_2d) * (sib_vec.1 / sib_len)
            - (r_xy.1 / rwy_len_2d) * (sib_vec.0 / sib_len))
            .abs();
        if cross < 0.20 {
            continue;
        }

        let ix_globe = origin + dir_rwy * (len_m * t_held);
        let setback_m = sib.width_m * 0.5 + if rwy.width_m.max(sib.width_m) >= 30.0 { 76.2 } else { 38.1 };
        let dist_ix = len_m * t_held;
        for sgn in [-1.0_f64, 1.0_f64] {
            let rem = if sgn > 0.0 { len_m - dist_ix } else { dist_ix };
            if rem < setback_m + 20.0 {
                continue;
            }
            let center_globe = ix_globe + dir_rwy * (sgn * setback_m);
            // `fwd_to_crossing` points toward the intersecting runway so dashed bars sit on the crossing side.
            let fwd_to_crossing = dir_rwy * (-sgn);
            append_pattern_a_bar(
                mesh,
                stamp,
                viewport_px,
                center_globe,
                fwd_to_crossing,
                rwy.width_m.max(14.0),
                vis_msl,
                clear_msl,
            );
        }
    }
}

/// Emits a ground-draped Pattern A hold-short bar (`with_enh_and_sphps = false` for runway-runway,
/// `true` only for taxiway-runway entries).
#[allow(dead_code, clippy::too_many_arguments)]
pub(super) fn append_taxiway_hold_short(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    center_globe: DVec3,
    fwd_to_runway: DVec3,
    span_m: f64,
    vis_msl: f64,
    clear_msl: f64,
    with_enhanced: bool,
    with_sphps: bool,
) {
    append_pattern_a_bar(
        mesh,
        stamp,
        viewport_px,
        center_globe,
        fwd_to_runway,
        span_m,
        vis_msl,
        clear_msl,
    );
    let Some(right) = right_axis(center_globe, fwd_to_runway) else {
        return;
    };
    if with_enhanced {
        for idx in 0..12_u32 {
            let back_m = 2.0 + f64::from(idx) * 3.66 + 1.37;
            let mid = center_globe - fwd_to_runway * back_m;
            for lat in [-0.42_f64, 0.42_f64] {
                push_metric_quad(
                    mesh,
                    stamp,
                    viewport_px,
                    mid + right * lat,
                    fwd_to_runway,
                    right,
                    1.37,
                    0.14,
                    vis_msl,
                    clear_msl,
                    HOLD_YELLOW_COLOR,
                );
            }
        }
    }
    if with_sphps {
        let box_w = (span_m * 0.34).clamp(3.2, 6.4);
        let box_pos = center_globe - fwd_to_runway * 2.6 - right * (span_m * 0.24).min(4.8);
        push_metric_quad(
            mesh,
            stamp,
            viewport_px,
            box_pos,
            fwd_to_runway,
            right,
            1.30,
            box_w * 0.5,
            vis_msl,
            clear_msl,
            SPHPS_RED_COLOR,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn append_pattern_a_bar(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    center_globe: DVec3,
    fwd_to_runway: DVec3,
    span_m: f64,
    vis_msl: f64,
    clear_msl: f64,
) {
    let Some(right) = right_axis(center_globe, fwd_to_runway) else {
        return;
    };
    let half_span = span_m * 0.5;
    push_metric_quad(
        mesh,
        stamp,
        viewport_px,
        center_globe,
        fwd_to_runway,
        right,
        0.95,
        half_span + 0.15,
        vis_msl,
        clear_msl,
        HOLD_BACKING_COLOR,
    );
    for off in [-0.52_f64, -0.18_f64] {
        push_metric_quad(
            mesh,
            stamp,
            viewport_px,
            center_globe + fwd_to_runway * off,
            fwd_to_runway,
            right,
            0.14,
            half_span,
            vis_msl + 0.01,
            clear_msl,
            HOLD_YELLOW_COLOR,
        );
    }
    let step = 1.85;
    let n_dash = ((span_m / step).floor() as u32).max(2);
    let mut s = -half_span + 0.50;
    for _ in 0..n_dash {
        if s + 0.45 > half_span {
            break;
        }
        for off in [0.22_f64, 0.56_f64] {
            push_metric_quad(
                mesh,
                stamp,
                viewport_px,
                center_globe + fwd_to_runway * off + right * s,
                fwd_to_runway,
                right,
                0.14,
                0.50,
                vis_msl + 0.01,
                clear_msl,
                HOLD_YELLOW_COLOR,
            );
        }
        s += step;
    }
}

fn right_axis(center_globe: DVec3, fwd: DVec3) -> Option<DVec3> {
    let zero = geodetic_zero_from_globe_vec(center_globe);
    let [_, _, up] = sphere_enu_basis(zero.lat_deg(), zero.lon_deg());
    fwd.cross(up).try_normalize()
}

#[allow(clippy::too_many_arguments)]
fn push_metric_quad(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    center_globe: DVec3,
    fwd: DVec3,
    right: DVec3,
    half_len: f64,
    half_wid: f64,
    vis_msl: f64,
    clear_msl: f64,
    color: [f32; 4],
) {
    let corner = |fl: f64, fr: f64| {
        let g = geodetic_zero_from_globe_vec(center_globe + fwd * fl + right * fr);
        vertex_with_clearance(stamp, &g, vis_msl, clear_msl)
    };
    push_clipped_quad(
        mesh,
        stamp,
        viewport_px,
        [
            corner(-half_len, -half_wid),
            corner(-half_len, half_wid),
            corner(half_len, half_wid),
            corner(half_len, -half_wid),
        ],
        color,
    );
}

fn find_owning_airport(rwy: &LandingRunwayGeometry) -> Option<&'static AirportRecord> {
    let db = builtin_airport_database();
    let idxs = db.query_globe_visible(rwy.threshold.latitude_deg, rwy.threshold.longitude_deg, 11.4, 8);
    let datum = CatalogVerticalDatum::OrthometricMslEgm96.into();
    for idx in idxs {
        let Some(rec) = db.get(idx) else {
            continue;
        };
        for rr in &rec.runways {
            for end in &rr.ends {
                if let Some(cand) = rec.landing_runway(end.designator.as_str(), datum) {
                    let dlat = (cand.threshold.latitude_deg - rwy.threshold.latitude_deg).abs();
                    let dlon = (cand.threshold.longitude_deg - rwy.threshold.longitude_deg).abs();
                    if dlat < 0.002 && dlon < 0.002 {
                        return Some(rec);
                    }
                }
            }
        }
    }
    None
}

fn seg_intersect(
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    p4: (f64, f64),
) -> Option<(f64, f64)> {
    let dx1 = p2.0 - p1.0;
    let dy1 = p2.1 - p1.1;
    let dx2 = p4.0 - p3.0;
    let dy2 = p4.1 - p3.1;
    let denom = dx1 * dy2 - dy1 * dx2;
    if denom.abs() < 1e-6 {
        return None;
    }
    let dx3 = p3.0 - p1.0;
    let dy3 = p3.1 - p1.1;
    let t = (dx3 * dy2 - dy3 * dx2) / denom;
    let u = (dx3 * dy1 - dy3 * dx1) / denom;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some((t, u))
    } else {
        None
    }
}
