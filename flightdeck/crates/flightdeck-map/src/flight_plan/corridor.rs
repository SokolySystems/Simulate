//! 3D approach corridor altitude solver and GeoJSON feature generator.

use super::constraints::parse_altitude_constraint_feet;
use super::geojson::{CorridorGeoInput, stable_feature_id};
use super::metrics::compute_leg_metrics;
use super::models::{FlightPlanWaypoint, WaypointAltitudeConstraint, WaypointKind};
use serde_json::{Value, json};

const FEET_TO_METRES: f64 = 0.3048;

/// Resolved vertical constraints and computed glidepath/stepdown altitudes for one corridor fix.
#[derive(Clone, Debug, PartialEq)]
pub struct CorridorFix {
    /// Source waypoint.
    pub wp: FlightPlanWaypoint,
    /// Cumulative along-track distance in nautical miles from corridor start.
    pub distance_nm: f64,
    /// Minimum altitude constraint in feet MSL, if any.
    pub min_ft: Option<f64>,
    /// Maximum altitude constraint in feet MSL, if any.
    pub max_ft: Option<f64>,
    /// Interpolated precision glidepath altitude in feet MSL.
    pub glidepath_ft: f64,
    /// Non-precision stepdown block altitude in feet MSL.
    pub stepdown_ft: f64,
    /// Whether this fix is labeled as an IAF.
    pub is_iaf: bool,
    /// Whether this fix is labeled as an FAF.
    pub is_faf: bool,
    /// Whether this fix is labeled as a MAPt or final airport threshold.
    pub is_mapt: bool,
}

/// Resolves per-fix vertical corridor constraints, precision glideslope, and stepdown levels.
#[must_use]
pub fn resolve_corridor_fixes(
    waypoints: &[FlightPlanWaypoint],
    airport_elev_ft: f64,
    body_radius_m: f64,
) -> Vec<CorridorFix> {
    if waypoints.is_empty() {
        return Vec::new();
    }
    let cum_nm = cumulative_nm(waypoints, body_radius_m);
    let total_nm = cum_nm.last().copied().unwrap_or(0.0);
    let parsed: Vec<_> = waypoints.iter().map(parse_fix_constraints).collect();
    let threshold_ft = airport_elev_ft + 50.0;
    let base_alts = resolve_base_alts(waypoints, &parsed, &cum_nm, total_nm, threshold_ft);
    let glide_alts = interpolate_glide_alts(&base_alts, &cum_nm, threshold_ft);
    let step_alts = compute_step_alts(waypoints, &parsed, &base_alts, &glide_alts, airport_elev_ft);

    waypoints
        .iter()
        .enumerate()
        .map(|(idx, wp)| {
            let p = parsed
                .get(idx)
                .copied()
                .unwrap_or((None, None, false, false));
            let is_mapt = wp.procedure_role_tag.contains("MAPt")
                || wp.altitude_constraint_tag.contains("MAPt")
                || (idx.wrapping_add(1) == waypoints.len() && wp.kind == WaypointKind::Airport);
            CorridorFix {
                wp: wp.clone(),
                distance_nm: cum_nm.get(idx).copied().unwrap_or(0.0),
                min_ft: p.0,
                max_ft: p.1,
                glidepath_ft: glide_alts.get(idx).copied().unwrap_or(threshold_ft),
                stepdown_ft: step_alts.get(idx).copied().unwrap_or(threshold_ft),
                is_iaf: p.2,
                is_faf: p.3,
                is_mapt,
            }
        })
        .collect()
}

pub(super) fn append_corridor_features(
    features: &mut Vec<Value>,
    corridor: &CorridorGeoInput,
    body_radius_m: f64,
) {
    let fixes =
        resolve_corridor_fixes(&corridor.waypoints, corridor.airport_elev_ft, body_radius_m);
    if fixes.len() < 2
        || !fixes
            .iter()
            .any(|f| f.min_ft.is_some() || f.max_ft.is_some() || f.is_faf || f.is_iaf)
    {
        return;
    }
    let floor_m = (corridor.airport_elev_ft * FEET_TO_METRES - 40.0).max(-100.0);
    let role_tag = if corridor.precision_glideslope {
        "precision"
    } else {
        "stepdown"
    };
    for idx in 1..fixes.len() {
        let Some(a) = fixes.get(idx - 1) else {
            continue;
        };
        let Some(b) = fixes.get(idx) else { continue };
        append_corridor_leg(
            features,
            idx,
            a,
            b,
            corridor.precision_glideslope,
            role_tag,
            floor_m,
            body_radius_m,
        );
    }
    append_corridor_posts(
        features,
        &fixes,
        corridor.precision_glideslope,
        role_tag,
        floor_m,
    );
}

#[allow(clippy::too_many_arguments)]
fn append_corridor_leg(
    features: &mut Vec<Value>,
    idx: usize,
    a: &CorridorFix,
    b: &CorridorFix,
    precision_glideslope: bool,
    role_tag: &str,
    floor_m: f64,
    body_radius_m: f64,
) {
    let m = compute_leg_metrics(
        a.wp.latitude_deg,
        a.wp.longitude_deg,
        b.wp.latitude_deg,
        b.wp.longitude_deg,
        body_radius_m,
    );
    if m.distance_meters < 40.0 {
        return;
    }
    let alt_a_m = if precision_glideslope {
        a.glidepath_ft
    } else {
        a.stepdown_ft
    } * FEET_TO_METRES;
    let alt_b_m = if precision_glideslope {
        b.glidepath_ft
    } else {
        b.stepdown_ft
    } * FEET_TO_METRES;
    let sub_steps = ((m.distance_nautical_miles() * 2.5).round() as usize).clamp(3, 10);
    for s in 0..sub_steps {
        let t0 = (s as f64) / (sub_steps as f64);
        let t1 = (s.wrapping_add(1) as f64) / (sub_steps as f64);
        let lat0 = a.wp.latitude_deg + (b.wp.latitude_deg - a.wp.latitude_deg) * t0;
        let lon0 = a.wp.longitude_deg + (b.wp.longitude_deg - a.wp.longitude_deg) * t0;
        let lat1 = a.wp.latitude_deg + (b.wp.latitude_deg - a.wp.latitude_deg) * t1;
        let lon1 = a.wp.longitude_deg + (b.wp.longitude_deg - a.wp.longitude_deg) * t1;
        let seg_elev_m = if precision_glideslope {
            alt_a_m + (alt_b_m - alt_a_m) * (0.5 * (t0 + t1))
        } else {
            alt_a_m
        };
        let base_m = (seg_elev_m - 90.0).max(floor_m);
        let height_m = seg_elev_m.max(base_m + 20.0);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&format!("corr_line:{idx}:{s}:{role_tag}")),
            "properties": { "kind": "corridor_centerline", "corridor_role": role_tag, "elev_m": height_m },
            "geometry": { "type": "LineString", "coordinates": [[lon0, lat0], [lon1, lat1]] },
        }));
        if let Some(poly) = ribbon_polygon(lat0, lon0, lat1, lon1, 165.0) {
            features.push(json!({
                "type": "Feature",
                "id": stable_feature_id(&format!("corr_wall:{idx}:{s}:{role_tag}")),
                "properties": {
                    "kind": "corridor_wall",
                    "corridor_role": role_tag,
                    "base_m": base_m,
                    "height_m": height_m,
                },
                "geometry": { "type": "Polygon", "coordinates": [poly] },
            }));
        }
    }
}

fn append_corridor_posts(
    features: &mut Vec<Value>,
    fixes: &[CorridorFix],
    precision_glideslope: bool,
    role_tag: &str,
    floor_m: f64,
) {
    for (fix_idx, fix) in fixes
        .iter()
        .enumerate()
        .filter(|(_, f)| f.min_ft.is_some() || f.max_ft.is_some() || f.is_faf || f.is_iaf)
    {
        let top_m = (if precision_glideslope {
            fix.glidepath_ft
        } else {
            fix.stepdown_ft
        } * FEET_TO_METRES)
            .max(floor_m + 30.0);
        let post_base_m = (top_m - 420.0).max(floor_m);
        let sq = square_polygon(fix.wp.latitude_deg, fix.wp.longitude_deg, 75.0);
        features.push(json!({
            "type": "Feature",
            "id": stable_feature_id(&format!("corr_post:{fix_idx}:{}:{role_tag}", fix.wp.ident)),
            "properties": {
                "kind": "corridor_post",
                "corridor_role": role_tag,
                "base_m": post_base_m,
                "height_m": top_m + 8.0,
            },
            "geometry": { "type": "Polygon", "coordinates": [sq] },
        }));
    }
}

pub(super) fn cumulative_nm(waypoints: &[FlightPlanWaypoint], body_radius_m: f64) -> Vec<f64> {
    let mut cum_nm = Vec::with_capacity(waypoints.len());
    cum_nm.push(0.0);
    for idx in 1..waypoints.len() {
        let Some(a) = waypoints.get(idx - 1) else {
            continue;
        };
        let Some(b) = waypoints.get(idx) else {
            continue;
        };
        let leg_nm = compute_leg_metrics(
            a.latitude_deg,
            a.longitude_deg,
            b.latitude_deg,
            b.longitude_deg,
            body_radius_m,
        )
        .distance_nautical_miles();
        cum_nm.push(cum_nm.last().copied().unwrap_or(0.0) + leg_nm);
    }
    cum_nm
}

fn parse_fix_constraints(wp: &FlightPlanWaypoint) -> (Option<f64>, Option<f64>, bool, bool) {
    let (tag_min, tag_max) = parse_altitude_constraint_feet(&wp.altitude_constraint_tag);
    let (lo, hi) = match wp.altitude_constraint {
        WaypointAltitudeConstraint::At { feet } => (Some(f64::from(feet)), Some(f64::from(feet))),
        WaypointAltitudeConstraint::AtOrAbove { feet } => (Some(f64::from(feet)), tag_max),
        WaypointAltitudeConstraint::AtOrBelow { feet } => (tag_min, Some(f64::from(feet))),
        WaypointAltitudeConstraint::Between {
            lower_feet,
            upper_feet,
        } => (Some(f64::from(lower_feet)), Some(f64::from(upper_feet))),
        WaypointAltitudeConstraint::None => (tag_min, tag_max),
    };
    let combined = format!("{} {}", wp.procedure_role_tag, wp.altitude_constraint_tag);
    (lo, hi, combined.contains("IAF"), combined.contains("FAF"))
}

fn resolve_base_alts(
    wps: &[FlightPlanWaypoint],
    parsed: &[(Option<f64>, Option<f64>, bool, bool)],
    cum_nm: &[f64],
    total_nm: f64,
    threshold_ft: f64,
) -> Vec<Option<f64>> {
    let mut base_alts: Vec<Option<f64>> = wps
        .iter()
        .enumerate()
        .map(|(idx, wp)| {
            if idx.wrapping_add(1) == wps.len() && wp.kind == WaypointKind::Airport {
                Some(threshold_ft)
            } else {
                parsed.get(idx).and_then(|p| p.0.or(p.1))
            }
        })
        .collect();
    if wps.len() >= 2
        && wps.last().is_some_and(|w| w.kind == WaypointKind::Airport)
        && wps
            .get(wps.len() - 2)
            .is_some_and(|w| w.ident.starts_with("RW"))
        && base_alts.get(wps.len() - 2).copied().flatten().is_none()
    {
        let d_to_apt = (total_nm - cum_nm.get(wps.len() - 2).copied().unwrap_or(0.0)).max(0.0);
        if let Some(slot) = base_alts.get_mut(wps.len() - 2) {
            *slot = Some(threshold_ft + d_to_apt * 318.4);
        }
    }
    base_alts
}

fn interpolate_glide_alts(
    base_alts: &[Option<f64>],
    cum_nm: &[f64],
    threshold_ft: f64,
) -> Vec<f64> {
    let mut glide = vec![threshold_ft.max(1_500.0); base_alts.len()];
    let known: Vec<usize> = base_alts
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.is_some().then_some(i))
        .collect();
    let Some(&first_known) = known.first() else {
        return glide;
    };
    let first_val = base_alts
        .get(first_known)
        .copied()
        .flatten()
        .unwrap_or(threshold_ft);
    for slot in glide.iter_mut().take(first_known) {
        *slot = first_val;
    }
    for pair in known.windows(2) {
        let Some(&i0) = pair.first() else { continue };
        let Some(&i1) = pair.get(1) else { continue };
        let a0 = base_alts.get(i0).copied().flatten().unwrap_or(threshold_ft);
        let a1 = base_alts.get(i1).copied().flatten().unwrap_or(threshold_ft);
        if let Some(slot) = glide.get_mut(i0) {
            *slot = a0;
        }
        let d0 = cum_nm.get(i0).copied().unwrap_or(0.0);
        let span = (cum_nm.get(i1).copied().unwrap_or(0.0) - d0).max(1e-4);
        for i in i0.wrapping_add(1)..i1 {
            let t = (cum_nm.get(i).copied().unwrap_or(d0) - d0) / span;
            if let Some(slot) = glide.get_mut(i) {
                *slot = a0 + (a1 - a0) * t;
            }
        }
        if let Some(slot) = glide.get_mut(i1) {
            *slot = a1;
        }
    }
    if let Some(&last_known) = known.last() {
        let last_val = base_alts
            .get(last_known)
            .copied()
            .flatten()
            .unwrap_or(threshold_ft);
        for slot in glide.iter_mut().skip(last_known) {
            *slot = last_val;
        }
    }
    glide
}

fn compute_step_alts(
    wps: &[FlightPlanWaypoint],
    parsed: &[(Option<f64>, Option<f64>, bool, bool)],
    base_alts: &[Option<f64>],
    glide_alts: &[f64],
    airport_elev_ft: f64,
) -> Vec<f64> {
    let mut step = glide_alts.to_vec();
    let mda_floor = airport_elev_ft + 270.0;
    let faf_idx = parsed.iter().position(|p| p.3);
    let last_idx = wps.len().saturating_sub(1);
    for (i, slot) in step.iter_mut().enumerate() {
        if faf_idx.is_some_and(|f| i > f) && i < last_idx {
            *slot = base_alts
                .get(i)
                .copied()
                .flatten()
                .map_or(mda_floor, |explicit| explicit.max(mda_floor));
        } else if i == last_idx {
            let g = glide_alts.get(i).copied().unwrap_or(mda_floor);
            *slot = if wps.get(i).is_some_and(|w| w.kind == WaypointKind::Airport) {
                mda_floor
            } else {
                g.max(mda_floor)
            };
        }
    }
    step
}

fn ribbon_polygon(
    lat0: f64,
    lon0: f64,
    lat1: f64,
    lon1: f64,
    half_width_m: f64,
) -> Option<Vec<[f64; 2]>> {
    let cos_lat = (0.5 * (lat0 + lat1)).to_radians().cos().max(0.15);
    let m_per_lat = 111_132.0;
    let m_per_lon = 111_320.0 * cos_lat;
    let vx = (lon1 - lon0) * m_per_lon;
    let vy = (lat1 - lat0) * m_per_lat;
    let len = vx.hypot(vy);
    if len <= 1.0 {
        return None;
    }
    let d_lon = ((-vy / len) * half_width_m) / m_per_lon;
    let d_lat = ((vx / len) * half_width_m) / m_per_lat;
    Some(vec![
        [lon0 + d_lon, lat0 + d_lat],
        [lon0 - d_lon, lat0 - d_lat],
        [lon1 - d_lon, lat1 - d_lat],
        [lon1 + d_lon, lat1 + d_lat],
        [lon0 + d_lon, lat0 + d_lat],
    ])
}

fn square_polygon(lat: f64, lon: f64, half_size_m: f64) -> Vec<[f64; 2]> {
    let cos_lat = lat.to_radians().cos().max(0.15);
    let d_lat = half_size_m / 111_132.0;
    let d_lon = half_size_m / (111_320.0 * cos_lat);
    vec![
        [lon - d_lon, lat - d_lat],
        [lon + d_lon, lat - d_lat],
        [lon + d_lon, lat + d_lat],
        [lon - d_lon, lat + d_lat],
        [lon - d_lon, lat - d_lat],
    ]
}
