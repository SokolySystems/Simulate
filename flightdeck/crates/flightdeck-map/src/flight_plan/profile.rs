//! Along-track DEM coordinate sampling and 2D approach vertical profile snapshot synthesis.

use serde::{Deserialize, Serialize};

use super::corridor::{CorridorFix, cumulative_nm, resolve_corridor_fixes};
use super::models::FlightPlanWaypoint;

const METRES_TO_FEET: f64 = 3.280_84;

/// Evenly spaced sample coordinate along the active corridor for terrain elevation queries.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlongTrackSamplePoint {
    /// Distance in nautical miles from the corridor entry fix.
    pub distance_nm: f64,
    /// Interpolated WGS-84 latitude in degrees.
    pub latitude_deg: f64,
    /// Interpolated WGS-84 longitude in degrees.
    pub longitude_deg: f64,
}

/// Request payload for `along_track_sample_coordinates`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlongTrackSamplesInput {
    /// Ordered corridor waypoints.
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// Planetary body mean render radius in metres.
    pub body_radius_meters: f64,
    /// Number of evenly spaced samples (`>= 2`).
    pub sample_count: usize,
}

/// Sampled DEM terrain height along the active corridor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerticalProfileTerrainSample {
    /// Along-track distance in nautical miles.
    pub distance_nm: f64,
    /// Ground elevation in feet MSL.
    pub elevation_ft: f64,
}

/// Projected corridor fix row in the 2D vertical profile strip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerticalProfileFixPoint {
    /// Stable row ID (`"<index>:<ident>"`).
    pub id: String,
    /// Fix identifier.
    pub ident: String,
    /// Along-track distance in nautical miles.
    pub distance_nm: f64,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// Longitude in degrees.
    pub longitude_deg: f64,
    /// Minimum crossing floor in feet MSL.
    pub min_altitude_ft: Option<f64>,
    /// Maximum crossing ceiling in feet MSL.
    pub max_altitude_ft: Option<f64>,
    /// Continuous 3° precision glideslope altitude in feet MSL.
    pub glidepath_altitude_ft: f64,
    /// Non-precision stepdown altitude in feet MSL.
    pub stepdown_altitude_ft: f64,
    /// Effective display tag (`@2000' · FAF`).
    pub constraint_label: String,
    /// Initial approach fix flag.
    pub is_iaf: bool,
    /// Final approach fix flag.
    pub is_faf: bool,
    /// Missed approach point / threshold flag.
    pub is_mapt: bool,
    /// Missed approach segment flag.
    pub is_missed: bool,
    /// True when matching the active TO waypoint.
    pub is_active: bool,
}

/// Input bundle for `build_vertical_profile_snapshot`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerticalProfileInput {
    /// Corridor procedure title.
    pub title: String,
    /// Destination airport datum elevation in feet MSL.
    pub airport_elev_ft: f64,
    /// Ordered corridor waypoints (`resolveCorridorWaypoints` output).
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// Active TO waypoint ident when committed route is active (not preview).
    #[serde(default)]
    pub active_ident: Option<String>,
    /// Planetary body mean render radius in metres.
    pub body_radius_meters: f64,
    /// Optional ownship latitude in degrees.
    #[serde(default)]
    pub ownship_lat_deg: Option<f64>,
    /// Optional ownship longitude in degrees.
    #[serde(default)]
    pub ownship_lon_deg: Option<f64>,
    /// Optional ownship MSL altitude in metres.
    #[serde(default)]
    pub ownship_altitude_msl_m: Option<f64>,
    /// Pre-sampled terrain elevations along track.
    #[serde(default)]
    pub terrain_samples: Vec<VerticalProfileTerrainSample>,
    /// True for precision glideslope guidance mode, false for non-precision stepdown.
    pub precision_glideslope: bool,
    /// True when previewing an uncommitted procedure.
    pub is_preview: bool,
}

/// Complete 2D vertical profile snapshot synchronized with 3D corridor rendering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerticalProfileSnapshot {
    /// Profile strip title.
    pub title: String,
    /// Total along-track distance in nautical miles (`>= 0.1`).
    pub total_distance_nm: f64,
    /// Lower chart bound in feet MSL (500-ft aligned).
    pub min_chart_ft: f64,
    /// Upper chart bound in feet MSL (at least `min_chart_ft + 2000`).
    pub max_chart_ft: f64,
    /// Projected corridor fixes.
    pub fixes: Vec<VerticalProfileFixPoint>,
    /// Filtered terrain samples overlapping `[0, total_distance_nm]`.
    pub terrain_samples: Vec<VerticalProfileTerrainSample>,
    /// Projected along-track ownship distance in NM when within 10 NM cross-track.
    pub ownship_distance_nm: Option<f64>,
    /// Ownship altitude in feet MSL.
    pub ownship_altitude_ft: Option<f64>,
    /// Visual Descent Point along-track distance in NM for stepdown approaches.
    pub vdp_distance_nm: Option<f64>,
    /// Precision decision altitude (`airport_elev_ft + 200`) in feet MSL.
    pub decision_altitude_ft: Option<f64>,
    /// Non-precision minimum descent altitude (`airport_elev_ft + 270`) in feet MSL.
    pub minimum_descent_altitude_ft: Option<f64>,
    /// Guidance mode flag (`true = precision`, `false = stepdown`).
    pub precision_glideslope: bool,
    /// True when previewing an uncommitted procedure.
    pub is_preview: bool,
}

/// Computes `sample_count` evenly spaced `(distanceNm, latitudeDeg, longitudeDeg)` points along `waypoints`.
#[must_use]
pub fn along_track_sample_coordinates(
    waypoints: &[FlightPlanWaypoint],
    body_radius_meters: f64,
    sample_count: usize,
) -> Vec<AlongTrackSamplePoint> {
    if sample_count < 2 || waypoints.len() < 2 {
        return Vec::new();
    }
    let cum_nm = cumulative_nm(waypoints, body_radius_meters);
    let total_nm = cum_nm.last().copied().unwrap_or(0.0);
    if total_nm <= 0.05 {
        return Vec::new();
    }
    let denom = sample_count.saturating_sub(1) as f64;
    let mut samples = Vec::with_capacity(sample_count);
    for i in 0..sample_count {
        let target_dist = total_nm * (i as f64 / denom);
        let mut seg_idx = 0_usize;
        while seg_idx.wrapping_add(1) < cum_nm.len().saturating_sub(1)
            && cum_nm
                .get(seg_idx.wrapping_add(1))
                .is_some_and(|&d| d < target_dist)
        {
            seg_idx = seg_idx.wrapping_add(1);
        }
        let next_idx = seg_idx
            .wrapping_add(1)
            .min(waypoints.len().saturating_sub(1));
        let d0 = cum_nm.get(seg_idx).copied().unwrap_or(0.0);
        let d1 = cum_nm.get(next_idx).copied().unwrap_or(d0);
        let t = if d1 > d0 {
            ((target_dist - d0) / (d1 - d0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let (Some(a), Some(b)) = (waypoints.get(seg_idx), waypoints.get(next_idx)) {
            samples.push(AlongTrackSamplePoint {
                distance_nm: target_dist,
                latitude_deg: a.latitude_deg + (b.latitude_deg - a.latitude_deg) * t,
                longitude_deg: a.longitude_deg + (b.longitude_deg - a.longitude_deg) * t,
            });
        }
    }
    samples
}

/// Builds a complete 2D [`VerticalProfileSnapshot`] aligned with the 3D corridor altitude model.
#[must_use]
pub fn build_vertical_profile_snapshot(
    input: &VerticalProfileInput,
) -> Option<VerticalProfileSnapshot> {
    let fixes = resolve_corridor_fixes(
        &input.waypoints,
        input.airport_elev_ft,
        input.body_radius_meters,
    );
    if fixes.len() < 2 {
        return None;
    }

    let total_nm = fixes.last().map_or(0.0, |f| f.distance_nm).max(0.1);
    let active_ident = (!input.is_preview)
        .then_some(input.active_ident.as_deref())
        .flatten();
    let profile_fixes: Vec<VerticalProfileFixPoint> = fixes
        .iter()
        .enumerate()
        .map(|(idx, f)| project_fix(idx, f, active_ident))
        .collect();

    let mda_ft = input.airport_elev_ft + 270.0;
    let da_ft = input.airport_elev_ft + 200.0;
    let vdp_distance_nm = compute_vdp_nm(&fixes, input.airport_elev_ft, mda_ft);
    let (own_dist_nm, own_alt_ft) = project_ownship(&fixes, input);
    let terrain: Vec<VerticalProfileTerrainSample> = input
        .terrain_samples
        .iter()
        .copied()
        .filter(|s| s.distance_nm >= -0.01 && s.distance_nm <= total_nm + 0.1)
        .collect();
    let (min_chart_ft, max_chart_ft) =
        compute_chart_bounds(&profile_fixes, &terrain, own_alt_ft, input.airport_elev_ft);

    Some(VerticalProfileSnapshot {
        title: input.title.clone(),
        total_distance_nm: total_nm,
        min_chart_ft,
        max_chart_ft,
        fixes: profile_fixes,
        terrain_samples: terrain,
        ownship_distance_nm: own_dist_nm,
        ownship_altitude_ft: own_alt_ft,
        vdp_distance_nm,
        decision_altitude_ft: Some(da_ft),
        minimum_descent_altitude_ft: Some(mda_ft),
        precision_glideslope: input.precision_glideslope,
        is_preview: input.is_preview,
    })
}

fn project_fix(idx: usize, f: &CorridorFix, active_ident: Option<&str>) -> VerticalProfileFixPoint {
    VerticalProfileFixPoint {
        id: format!("{idx}:{}", f.wp.ident),
        ident: f.wp.ident.clone(),
        distance_nm: f.distance_nm,
        latitude_deg: f.wp.latitude_deg,
        longitude_deg: f.wp.longitude_deg,
        min_altitude_ft: f.min_ft,
        max_altitude_ft: f.max_ft,
        glidepath_altitude_ft: f.glidepath_ft,
        stepdown_altitude_ft: f.stepdown_ft,
        constraint_label: f.wp.effective_altitude_display_tag(),
        is_iaf: f.is_iaf,
        is_faf: f.is_faf,
        is_mapt: f.is_mapt,
        is_missed: f.wp.is_missed_approach,
        is_active: active_ident.is_some_and(|id| id == f.wp.ident),
    }
}

fn compute_vdp_nm(fixes: &[CorridorFix], airport_elev_ft: f64, mda_ft: f64) -> Option<f64> {
    let last_dist = fixes.last().map(|f| f.distance_nm).filter(|&d| d > 1.5)?;
    let threshold_to_vdp = ((mda_ft - (airport_elev_ft + 50.0)) / 318.4).max(0.7);
    let candidate = last_dist - threshold_to_vdp;
    (candidate > 0.0 && candidate < last_dist).then_some(candidate)
}

fn project_ownship(
    fixes: &[CorridorFix],
    input: &VerticalProfileInput,
) -> (Option<f64>, Option<f64>) {
    let (Some(own_lat), Some(own_lon)) = (input.ownship_lat_deg, input.ownship_lon_deg) else {
        return (None, None);
    };
    let mut best_err_m = f64::MAX;
    let mut best_along_nm = 0.0;
    for i in 1..fixes.len() {
        let (Some(a), Some(b)) = (fixes.get(i - 1), fixes.get(i)) else {
            continue;
        };
        let cos_lat = a.wp.latitude_deg.to_radians().cos().max(0.15);
        let m_per_lon = 111_320.0 * cos_lat;
        let bx = (b.wp.longitude_deg - a.wp.longitude_deg) * m_per_lon;
        let by = (b.wp.latitude_deg - a.wp.latitude_deg) * 111_132.0;
        let px = (own_lon - a.wp.longitude_deg) * m_per_lon;
        let py = (own_lat - a.wp.latitude_deg) * 111_132.0;
        let len2 = bx * bx + by * by;
        let t = if len2 > 1.0 {
            ((px * bx + py * by) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let err_m = (px - t * bx).hypot(py - t * by);
        if err_m < best_err_m {
            best_err_m = err_m;
            best_along_nm = a.distance_nm + t * (b.distance_nm - a.distance_nm);
        }
    }
    if best_err_m < 18_520.0 {
        (
            Some(best_along_nm),
            input.ownship_altitude_msl_m.map(|m| m * METRES_TO_FEET),
        )
    } else {
        (None, None)
    }
}

fn compute_chart_bounds(
    fixes: &[VerticalProfileFixPoint],
    terrain: &[VerticalProfileTerrainSample],
    own_alt_ft: Option<f64>,
    airport_elev_ft: f64,
) -> (f64, f64) {
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    let mut push = |v: f64| {
        if v.is_finite() {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    };
    for f in fixes {
        push(f.glidepath_altitude_ft);
        push(f.stepdown_altitude_ft);
        if let Some(m) = f.min_altitude_ft {
            push(m);
        }
    }
    for s in terrain {
        push(s.elevation_ft);
    }
    if let Some(o) = own_alt_ft {
        push(o);
    }
    let raw_min = if min_v.is_finite() {
        min_v
    } else {
        airport_elev_ft
    };
    let raw_max = if max_v.is_finite() {
        max_v
    } else {
        airport_elev_ft + 5_000.0
    };
    let min_chart_ft = ((raw_min - 400.0).max(0.0) / 500.0).floor() * 500.0;
    let max_chart_ft = (((raw_max + 800.0) / 500.0).ceil() * 500.0).max(min_chart_ft + 2_000.0);
    (min_chart_ft, max_chart_ft)
}
