//! EFB route legs, active holding pattern, and fix dots rendered directly in `OverlayMesh`.
//!
//! Drawing the active route in screen-space overlay geometry keeps legs and fixes locked
//! to the same `ChartProjection` as ownship, traffic, and pointer picking without terrain
//! drape parallax or double-line artefacts.

use maplibre::overlay::OverlayMesh;

use super::{ChartProjection, Ground, push_segment, push_triangle};
use crate::{
    ChartCameraSpec,
    efb_map::{FlightPlan, LegState, RouteLegDragPreview, RouteProgress, leg_state},
};

const ACTIVE_MAGENTA: [f32; 4] = [1.0, 0.251, 1.0, 1.0];
const FUTURE_WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const FLOWN_GREY: [f32; 4] = [0.478, 0.510, 0.580, 1.0];
const RUBBER_BAND_AMBER: [f32; 4] = [0.980, 0.722, 0.161, 1.0];
const CASING_DARK: [f32; 4] = [0.020, 0.027, 0.043, 0.92];
const DISC_STEPS: u32 = 16;

/// Appends the EFB flight plan legs, holding pattern, optional rubber-band preview, and fix dots.
pub(crate) fn append_route(
    mesh: &mut OverlayMesh,
    (camera, viewport_px, pixel_ratio): (&ChartCameraSpec, [u32; 2], f64),
    ground: Option<Ground<'_>>,
    plan: &FlightPlan,
    progress: RouteProgress,
    drag_preview: Option<&RouteLegDragPreview>,
) {
    let Some(projection) = ChartProjection::on(camera, viewport_px, pixel_ratio, ground) else {
        return;
    };
    let s = projection.scale;
    append_legs(mesh, &projection, s, plan, progress, drag_preview);
    if let Some(preview) = drag_preview {
        append_drag_preview(mesh, &projection, s, preview);
    }
    if let Some(hold) = progress.hold {
        append_hold(mesh, &projection, s, hold);
    }
    append_fix_dots(mesh, &projection, s, plan, progress);
}

fn append_legs(
    mesh: &mut OverlayMesh,
    projection: &ChartProjection<'_>,
    s: f32,
    plan: &FlightPlan,
    progress: RouteProgress,
    drag_preview: Option<&RouteLegDragPreview>,
) {
    let legs = plan.legs(progress);
    let dragged_leg_to = drag_preview.map(|p| p.leg_index.wrapping_add(1));
    for active_pass in [false, true] {
        for leg in &legs {
            let is_active = leg.state == LegState::Active;
            if is_active != active_pass {
                continue;
            }
            let (Some(a), Some(b)) = (
                projection.project(leg.from_deg[0], leg.from_deg[1]),
                projection.project(leg.to_deg[0], leg.to_deg[1]),
            ) else {
                continue;
            };
            if dragged_leg_to == Some(leg.to) {
                push_segment(mesh, a, b, 2.2 * s, [0.48, 0.52, 0.60, 0.35]);
            } else if is_active {
                push_segment(mesh, a, b, 6.0 * s, CASING_DARK);
                push_segment(mesh, a, b, 3.2 * s, ACTIVE_MAGENTA);
            } else {
                let colour = match leg.state {
                    LegState::Flown => FLOWN_GREY,
                    LegState::Future | LegState::Active => FUTURE_WHITE,
                };
                push_segment(mesh, a, b, 3.6 * s, CASING_DARK);
                push_segment(mesh, a, b, 2.0 * s, colour);
            }
        }
    }
}

fn append_drag_preview(
    mesh: &mut OverlayMesh,
    projection: &ChartProjection<'_>,
    s: f32,
    preview: &RouteLegDragPreview,
) {
    if let (Some(a), Some(cur), Some(b)) = (
        projection.project(preview.from_deg[0], preview.from_deg[1]),
        projection.project(preview.cursor_deg[0], preview.cursor_deg[1]),
        projection.project(preview.to_deg[0], preview.to_deg[1]),
    ) {
        push_segment(mesh, a, cur, 6.0 * s, CASING_DARK);
        push_segment(mesh, a, cur, 3.2 * s, RUBBER_BAND_AMBER);
        push_segment(mesh, cur, b, 6.0 * s, CASING_DARK);
        push_segment(mesh, cur, b, 3.2 * s, RUBBER_BAND_AMBER);
        push_disc(mesh, cur, 8.5 * s, CASING_DARK);
        push_disc(mesh, cur, 6.0 * s, RUBBER_BAND_AMBER);
    }
}

fn append_hold(
    mesh: &mut OverlayMesh,
    projection: &ChartProjection<'_>,
    s: f32,
    hold: crate::efb_map::HoldPattern,
) {
    let track: Vec<[f32; 2]> = hold
        .racetrack()
        .into_iter()
        .filter_map(|[lat, lon]| projection.project(lat, lon))
        .collect();
    for pair in track.windows(2) {
        if let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) {
            push_segment(mesh, a, b, 5.0 * s, CASING_DARK);
            push_segment(mesh, a, b, 2.6 * s, ACTIVE_MAGENTA);
        }
    }
}

fn append_fix_dots(
    mesh: &mut OverlayMesh,
    projection: &ChartProjection<'_>,
    s: f32,
    plan: &FlightPlan,
    progress: RouteProgress,
) {
    for active_pass in [false, true] {
        for (idx, fix) in plan.fixes.iter().enumerate() {
            let state = leg_state(idx, progress);
            let is_active = state == LegState::Active;
            if is_active != active_pass {
                continue;
            }
            let Some(center) = projection.project(fix.lat_deg, fix.lon_deg) else {
                continue;
            };
            if !projection.contains(center, 16.0) {
                continue;
            }
            let (outer_r, inner_r, fill) = if is_active {
                (8.0 * s, 6.0 * s, ACTIVE_MAGENTA)
            } else {
                let c = match state {
                    LegState::Flown => FLOWN_GREY,
                    LegState::Future | LegState::Active => FUTURE_WHITE,
                };
                (6.0 * s, 4.5 * s, c)
            };
            push_disc(mesh, center, outer_r, CASING_DARK);
            push_disc(mesh, center, inner_r, fill);
        }
    }
}

fn push_disc(mesh: &mut OverlayMesh, center: [f32; 2], radius_px: f32, color: [f32; 4]) {
    let [cx, cy] = center;
    let pt = |step: u32| {
        let angle = step as f32 / DISC_STEPS as f32 * std::f32::consts::TAU;
        [cx + radius_px * angle.cos(), cy + radius_px * angle.sin()]
    };
    for step in 0..DISC_STEPS {
        push_triangle(mesh, [center, pt(step), pt(step.wrapping_add(1))], color);
    }
}
