//! Surface quad fills, solid/dashed perimeter rails, displaced-threshold zones, aiming-point
//! bars, and extended approach lead-in dashes for SVS / XVS conformal runways.

use maplibre::overlay::OverlayMesh;
use sim_scenery::{LandingRunwayGeometry, position_to_geodetic};

use super::{
    CHORD_DEPTH_CLEARANCE_M, StationProjection, StripAxis, VISUAL_LIFT_M,
    clip::{push_clipped_quad, push_clipped_segment, vertex_with_clearance},
    sample_station, sea_globe,
};
use crate::pose::{ConformalFrameStamp, geodetic_zero_from_globe_vec, sphere_enu_basis};

const PAVED_SURFACE_FILL: [f32; 4] = [0.12, 0.16, 0.21, 0.56];
const DISPLACED_PAVED_FILL: [f32; 4] = [0.12, 0.16, 0.21, 0.30];
const TURF_SURFACE_FILL: [f32; 4] = [0.14, 0.30, 0.18, 0.42];
const RUNWAY_GREEN: [f32; 4] = [0.15, 0.95, 0.45, 0.92];
const THRESHOLD_GREEN: [f32; 4] = [0.22, 1.00, 0.54, 0.98];
const CENTRELINE_GREEN: [f32; 4] = [0.82, 0.98, 0.88, 0.86];
const DISPLACED_LEAD_GREEN: [f32; 4] = [0.15, 0.95, 0.45, 0.50];
const EXTENDED_LEAD_GREEN: [f32; 4] = [0.15, 0.95, 0.45, 0.62];

#[allow(clippy::too_many_arguments)]
pub(super) fn append_primary_zone(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    axis: &StripAxis,
    stations: &[StationProjection],
    primary_len_m: f64,
    rwy: &LandingRunwayGeometry,
    has_recip_displaced: bool,
    sample_dem_msl: &mut dyn FnMut(f64, f64) -> Option<(f64, f64)>,
) {
    let unpaved = rwy.surface.is_unpaved();
    let fill = if unpaved {
        TURF_SURFACE_FILL
    } else {
        PAVED_SURFACE_FILL
    };
    append_surface_fill(mesh, stamp, viewport_px, stations, fill);

    let w = if unpaved { 2.0 } else { 2.2 };
    for (idx, pair) in stations.windows(2).enumerate() {
        if unpaved && idx % 2 != 0 {
            continue;
        }
        let [s0, s1] = pair else {
            continue;
        };
        push_clipped_segment(mesh, stamp, viewport_px, s0.left, s1.left, w, RUNWAY_GREEN);
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            s0.right,
            s1.right,
            w,
            RUNWAY_GREEN,
        );
    }

    if let Some(thr) = stations.first() {
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            thr.left,
            thr.right,
            2.8,
            THRESHOLD_GREEN,
        );
    }
    if let Some(far) = stations.last() {
        let far_w = if has_recip_displaced { 1.8 } else { 2.0 };
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            far.left,
            far.right,
            far_w,
            RUNWAY_GREEN,
        );
    }

    if has_recip_displaced {
        append_inward_ticks(mesh, stamp, viewport_px, axis, 1.0, sample_dem_msl);
    }
    if !unpaved {
        append_paved_primary_markings(
            mesh,
            stamp,
            viewport_px,
            axis,
            stations,
            primary_len_m,
            rwy,
            sample_dem_msl,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn append_paved_primary_markings(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    axis: &StripAxis,
    stations: &[StationProjection],
    primary_len_m: f64,
    rwy: &LandingRunwayGeometry,
    sample_dem_msl: &mut dyn FnMut(f64, f64) -> Option<(f64, f64)>,
) {
    append_interior_centreline(mesh, stamp, viewport_px, stations, primary_len_m);
    if rwy.has_ils || rwy.has_approach_lights || (rwy.width_m >= 23.0 && primary_len_m >= 1_219.0) {
        append_piano_key_bars(
            mesh,
            stamp,
            viewport_px,
            axis,
            primary_len_m,
            rwy.width_m,
            sample_dem_msl,
        );
    }
    if primary_len_m >= 750.0 {
        append_aiming_point_bars(
            mesh,
            stamp,
            viewport_px,
            axis,
            primary_len_m,
            sample_dem_msl,
        );
    }
    if rwy.has_ils && primary_len_m >= 1_219.0 && rwy.width_m >= 22.0 {
        append_tdz_bars(
            mesh,
            stamp,
            viewport_px,
            axis,
            primary_len_m,
            sample_dem_msl,
        );
    }
}

fn append_surface_fill(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    stations: &[StationProjection],
    color: [f32; 4],
) {
    for pair in stations.windows(2) {
        let [s0, s1] = pair else {
            continue;
        };
        push_clipped_quad(
            mesh,
            stamp,
            viewport_px,
            [s0.left, s0.right, s1.right, s1.left],
            color,
        );
    }
}

fn append_interior_centreline(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    stations: &[StationProjection],
    primary_len_m: f64,
) {
    let seg_count = stations.len().saturating_sub(1);
    if seg_count < 3 || primary_len_m < 140.0 {
        return;
    }
    for (idx, pair) in stations.windows(2).enumerate() {
        if idx == 0 || idx.wrapping_add(1) >= seg_count || idx % 2 != 1 {
            continue;
        }
        let [s0, s1] = pair else {
            continue;
        };
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            s0.center,
            s1.center,
            1.5,
            CENTRELINE_GREEN,
        );
    }
}

fn append_aiming_point_bars(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    axis: &StripAxis,
    primary_len_m: f64,
    sample_dem_msl: &mut dyn FnMut(f64, f64) -> Option<(f64, f64)>,
) {
    let f0 = (285.0 / primary_len_m).clamp(0.05, 0.85);
    let f1 = (330.0 / primary_len_m).clamp(f0 + 0.02, 0.90);
    let aim_axis = StripAxis {
        half_width_m: (axis.half_width_m * 0.42).max(2.0),
        ..*axis
    };
    let s0 = sample_station(stamp, &aim_axis, f0, sample_dem_msl);
    let s1 = sample_station(stamp, &aim_axis, f1, sample_dem_msl);
    push_clipped_segment(
        mesh,
        stamp,
        viewport_px,
        s0.left,
        s1.left,
        2.4,
        CENTRELINE_GREEN,
    );
    push_clipped_segment(
        mesh,
        stamp,
        viewport_px,
        s0.right,
        s1.right,
        2.4,
        CENTRELINE_GREEN,
    );
}

fn append_piano_key_bars(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    axis: &StripAxis,
    primary_len_m: f64,
    width_m: f64,
    sample_dem_msl: &mut dyn FnMut(f64, f64) -> Option<(f64, f64)>,
) {
    let f0 = (6.0 / primary_len_m).clamp(0.002, 0.05);
    let f1 = (48.0 / primary_len_m).clamp(f0 + 0.01, 0.14);
    let half_n: u32 = if width_m >= 44.0 {
        4
    } else if width_m >= 29.0 {
        3
    } else {
        2
    };
    for idx in 0..half_n {
        let frac_lat = 0.22 + (f64::from(idx) + 0.5) / f64::from(half_n) * 0.66;
        let lat_axis = StripAxis {
            half_width_m: (axis.half_width_m * frac_lat).max(2.0),
            ..*axis
        };
        let s0 = sample_station(stamp, &lat_axis, f0, sample_dem_msl);
        let s1 = sample_station(stamp, &lat_axis, f1, sample_dem_msl);
        for (a, b) in [(s0.left, s1.left), (s0.right, s1.right)] {
            push_clipped_segment(mesh, stamp, viewport_px, a, b, 1.6, CENTRELINE_GREEN);
        }
    }
}

fn append_tdz_bars(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    axis: &StripAxis,
    primary_len_m: f64,
    sample_dem_msl: &mut dyn FnMut(f64, f64) -> Option<(f64, f64)>,
) {
    let max_dist = (primary_len_m * 0.5 - 275.0).max(0.0);
    for (dist_m, count) in [
        (152.0_f64, 3_u32),
        (457.0_f64, 2_u32),
        (610.0_f64, 2_u32),
        (762.0_f64, 1_u32),
        (914.0_f64, 1_u32),
    ] {
        if dist_m + 23.0 > max_dist {
            break;
        }
        let f0 = (dist_m / primary_len_m).clamp(0.02, 0.85);
        let f1 = ((dist_m + 22.9) / primary_len_m).clamp(f0 + 0.005, 0.88);
        for k in 0..count {
            let lat_axis = StripAxis {
                half_width_m: (axis.half_width_m * (0.44 + f64::from(k) * 0.14)).max(2.5),
                ..*axis
            };
            let s0 = sample_station(stamp, &lat_axis, f0, sample_dem_msl);
            let s1 = sample_station(stamp, &lat_axis, f1, sample_dem_msl);
            for (a, b) in [(s0.left, s1.left), (s0.right, s1.right)] {
                push_clipped_segment(mesh, stamp, viewport_px, a, b, 1.5, CENTRELINE_GREEN);
            }
        }
    }
}

fn append_inward_ticks(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    axis: &StripAxis,
    frac: f64,
    sample_dem_msl: &mut dyn FnMut(f64, f64) -> Option<(f64, f64)>,
) {
    let outer = sample_station(stamp, axis, frac, sample_dem_msl);
    let inner_axis = StripAxis {
        half_width_m: axis.half_width_m * 0.55,
        ..*axis
    };
    let inner = sample_station(stamp, &inner_axis, frac, sample_dem_msl);
    push_clipped_segment(
        mesh,
        stamp,
        viewport_px,
        outer.left,
        inner.left,
        2.0,
        THRESHOLD_GREEN,
    );
    push_clipped_segment(
        mesh,
        stamp,
        viewport_px,
        outer.right,
        inner.right,
        2.0,
        THRESHOLD_GREEN,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn append_displaced_zone(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    axis: &StripAxis,
    stations: &[StationProjection],
    (zone_len_m, turf_tint, pre_threshold): (f64, bool, bool),
    sample_dem_msl: &mut dyn FnMut(f64, f64) -> Option<(f64, f64)>,
) {
    let fill = if turf_tint {
        TURF_SURFACE_FILL
    } else {
        DISPLACED_PAVED_FILL
    };
    append_surface_fill(mesh, stamp, viewport_px, stations, fill);

    for (idx, pair) in stations.windows(2).enumerate() {
        if idx % 2 != 0 {
            continue;
        }
        let [s0, s1] = pair else {
            continue;
        };
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            s0.left,
            s1.left,
            1.6,
            DISPLACED_LEAD_GREEN,
        );
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            s0.right,
            s1.right,
            1.6,
            DISPLACED_LEAD_GREEN,
        );
    }

    if pre_threshold && zone_len_m > 12.0 {
        append_pre_threshold_arrows(mesh, stamp, viewport_px, axis, zone_len_m, sample_dem_msl);
    }

    let cap = if pre_threshold {
        stations.first()
    } else {
        stations.last()
    };
    if let Some(end) = cap {
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            end.left,
            end.right,
            1.5,
            DISPLACED_LEAD_GREEN,
        );
    }
}

fn append_pre_threshold_arrows(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    axis: &StripAxis,
    zone_len_m: f64,
    sample_dem_msl: &mut dyn FnMut(f64, f64) -> Option<(f64, f64)>,
) {
    // FAA AC 150/5340-1M Fig A-15: transverse arrowheads ahead of threshold bar + lead-in arrows.
    let wing_axis = StripAxis {
        half_width_m: (axis.half_width_m * 0.24).clamp(2.2, 4.5),
        ..*axis
    };
    let head_base_m = (zone_len_m - 12.0).max(2.0);
    let f_base = (head_base_m / zone_len_m).clamp(0.0, 0.99);
    let f_tip = ((zone_len_m - 2.0) / zone_len_m).clamp(f_base, 0.995);
    let b = sample_station(stamp, &wing_axis, f_base, sample_dem_msl);
    let t = sample_station(stamp, &wing_axis, f_tip, sample_dem_msl);
    for barb in [b.left, b.right] {
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            barb,
            t.center,
            1.8,
            CENTRELINE_GREEN,
        );
    }

    let mut d = (zone_len_m - 22.0).max(0.0);
    let pitch = 61.0;
    let mut count = 0_u32;
    while d >= 18.0 && count < 8 {
        let s_tail = ((d - 22.0).max(2.0) / zone_len_m).clamp(0.0, 0.95);
        let s_barb = ((d - 10.0).max(2.0) / zone_len_m).clamp(s_tail, 0.96);
        let s_tip = (d / zone_len_m).clamp(s_barb, 0.98);
        let st = sample_station(stamp, &wing_axis, s_tail, sample_dem_msl);
        let sb = sample_station(stamp, &wing_axis, s_barb, sample_dem_msl);
        let st_tip = sample_station(stamp, &wing_axis, s_tip, sample_dem_msl);
        push_clipped_segment(
            mesh,
            stamp,
            viewport_px,
            st.center,
            st_tip.center,
            1.6,
            CENTRELINE_GREEN,
        );
        for wing in [sb.left, sb.right] {
            push_clipped_segment(
                mesh,
                stamp,
                viewport_px,
                wing,
                st_tip.center,
                1.5,
                CENTRELINE_GREEN,
            );
        }
        d -= pitch;
        count = count.wrapping_add(1);
    }
}

pub(super) fn append_extended_lead_in(
    mesh: &mut OverlayMesh,
    stamp: &ConformalFrameStamp,
    viewport_px: [u32; 2],
    rwy: &LandingRunwayGeometry,
) {
    let render_body = stamp.render_body;
    let origin_globe = sea_globe(render_body, &position_to_geodetic(rwy.pavement_start));
    let far_globe = sea_globe(render_body, &position_to_geodetic(rwy.far_end));
    let [east, north, up] = sphere_enu_basis(
        rwy.pavement_start.latitude_deg,
        rwy.pavement_start.longitude_deg,
    );
    let chord = far_globe - origin_globe;
    let fwd = (chord - up * chord.dot(up))
        .try_normalize()
        .unwrap_or_else(|| {
            let (sin_b, cos_b) = rwy.true_bearing_rad.sin_cos();
            north * cos_b + east * sin_b
        });
    let vis_msl = rwy.threshold_elevation_msl_m + VISUAL_LIFT_M;
    let clear_msl = rwy.threshold_elevation_msl_m + CHORD_DEPTH_CLEARANCE_M;

    for k in 0..6_u32 {
        let s0 = 90.0 + f64::from(k) * 180.0;
        let s1 = s0 + 75.0;
        let g0 = geodetic_zero_from_globe_vec(origin_globe - fwd * s0);
        let g1 = geodetic_zero_from_globe_vec(origin_globe - fwd * s1);
        let p0 = vertex_with_clearance(stamp, &g0, vis_msl, clear_msl);
        let p1 = vertex_with_clearance(stamp, &g1, vis_msl, clear_msl);
        push_clipped_segment(mesh, stamp, viewport_px, p0, p1, 1.5, EXTENDED_LEAD_GREEN);
    }
}
