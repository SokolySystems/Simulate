//! Garmin G5-style active GPS flight-plan leg (`DTK`, CDI, `TO`/`FROM`, `DIST`, `ENR`/`TERM`/`APR`)
//! conversion from [`super::EfbWorkspace`] into [`sim_indicate::GpsRouteNavGuidance`].

use sim_indicate::{GpsRouteNavGuidance, IdentStr, NavFromTo, NavScale, NavSequencing};
use sim_maplibre::RouteProgress;
use sim_scenery::LandingRunwayGeometry;

use super::navlog::{active_leg_of, cross_and_along_track, distance_and_bearing_nm};
use super::tokens::RouteToken;

const METRES_PER_NM: f64 = 1_852.0;
const GLIDE_PATH_INTERCEPT_M: f64 = 300.0;
const GLIDE_SLOPE_DEG_PER_DOT: f64 = 0.35;

/// Computes live GPS leg guidance for the HSI from `tokens` and `progress`, returning `None` when
/// no flight plan is loaded (so the HSI falls back to green runway localizer or uncoupled mode).
#[must_use]
pub fn active_gps_nav_guidance(
    tokens: &[RouteToken],
    progress: RouteProgress,
    own_deg: [f64; 2],
    own_alt_msl_m: f64,
    dest_runway: Option<&LandingRunwayGeometry>,
) -> Option<GpsRouteNavGuidance> {
    let leg = compute_leg_metrics(tokens, progress, own_deg)?;
    let mut remaining_nm = leg.dist_nm;
    for pair in tokens.get(leg.next_slice_start..).unwrap_or(&[]).windows(2) {
        if let [a, b] = pair {
            remaining_nm +=
                distance_and_bearing_nm([a.lat_deg, a.lon_deg], [b.lat_deg, b.lon_deg]).0;
        }
    }
    let dest_is_rwy = dest_runway.is_some()
        || tokens
            .last()
            .and_then(RouteToken::airport_and_runway)
            .is_some_and(|(_, r)| r.is_some());
    let scale = if dest_is_rwy && remaining_nm <= 5.0 {
        NavScale::Approach
    } else if remaining_nm <= 30.0 {
        NavScale::Terminal
    } else {
        NavScale::Enroute
    };
    let sequencing = if progress.hold.is_some() {
        NavSequencing::Hold
    } else if progress.complete {
        NavSequencing::Suspended
    } else {
        NavSequencing::Sequencing
    };
    let vdev_dots = (scale == NavScale::Approach)
        .then(|| {
            dest_runway.and_then(|rwy| compute_approach_vdev_dots(rwy, own_deg, own_alt_msl_m))
        })
        .flatten();

    Some(GpsRouteNavGuidance {
        course_rad: leg.course_deg.to_radians(),
        cross_track_m: leg.cross_track_m,
        dist_nm: leg.dist_nm,
        to_ident: ident_of(&leg.to_ident),
        from_ident: leg.from_ident.as_deref().map_or(IdentStr::EMPTY, ident_of),
        scale,
        fromto: leg.fromto,
        sequencing,
        vdev_dots,
    })
}

struct LegMetrics {
    course_deg: f64,
    dist_nm: f64,
    cross_track_m: f64,
    to_ident: String,
    from_ident: Option<String>,
    fromto: NavFromTo,
    next_slice_start: usize,
}

fn compute_leg_metrics(
    tokens: &[RouteToken],
    progress: RouteProgress,
    own_deg: [f64; 2],
) -> Option<LegMetrics> {
    if let [only] = tokens {
        let (dist_nm, brg_deg) = distance_and_bearing_nm(own_deg, [only.lat_deg, only.lon_deg]);
        return Some(LegMetrics {
            course_deg: brg_deg,
            dist_nm,
            cross_track_m: 0.0,
            to_ident: only.ident(),
            from_ident: None,
            fromto: NavFromTo::To,
            next_slice_start: 1,
        });
    }
    if tokens.is_empty() {
        return None;
    }
    let active = active_leg_of(progress, tokens.len());
    let (from, to) = (tokens.get(active)?, tokens.get(active.wrapping_add(1))?);
    let (_, dtk_deg) =
        distance_and_bearing_nm([from.lat_deg, from.lon_deg], [to.lat_deg, to.lon_deg]);
    let (dist_nm, brg_to_deg) = distance_and_bearing_nm(own_deg, [to.lat_deg, to.lon_deg]);
    let (cross_track_m, _) = cross_and_along_track(
        [from.lat_deg, from.lon_deg],
        [to.lat_deg, to.lon_deg],
        own_deg,
    );
    let rel_deg = (brg_to_deg - dtk_deg + 540.0).rem_euclid(360.0) - 180.0;
    let fromto = if rel_deg.abs() <= 90.0 {
        NavFromTo::To
    } else {
        NavFromTo::From
    };
    Some(LegMetrics {
        course_deg: dtk_deg,
        dist_nm,
        cross_track_m,
        to_ident: to.ident(),
        from_ident: Some(from.ident()),
        fromto,
        next_slice_start: active.wrapping_add(1),
    })
}

fn compute_approach_vdev_dots(
    runway: &LandingRunwayGeometry,
    own_deg: [f64; 2],
    own_alt_msl_m: f64,
) -> Option<f32> {
    let thr_deg = [
        runway.threshold.latitude_deg,
        runway.threshold.longitude_deg,
    ];
    let (dist_nm, brg_to_thr_deg) = distance_and_bearing_nm(own_deg, thr_deg);
    let rwy_brg_deg = runway.true_bearing_rad.to_degrees();
    let angle_rad = (brg_to_thr_deg - rwy_brg_deg).to_radians();
    let along_to_thr_m = dist_nm * METRES_PER_NM * angle_rad.cos();
    let to_intercept_m = along_to_thr_m + GLIDE_PATH_INTERCEPT_M;
    if to_intercept_m <= 25.0 {
        return None;
    }
    let height_above_thr_m = own_alt_msl_m - runway.threshold_elevation_msl_m;
    let fpa_deg = height_above_thr_m.atan2(to_intercept_m).to_degrees();
    Some(((fpa_deg - runway.glidepath_rad.to_degrees()) / GLIDE_SLOPE_DEG_PER_DOT) as f32)
}

fn ident_of(raw: &str) -> IdentStr {
    let clean: String = raw
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(7)
        .collect();
    IdentStr::new(&clean).unwrap_or_default()
}
