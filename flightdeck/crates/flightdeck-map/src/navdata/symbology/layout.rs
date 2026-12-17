//! Zoom-banded viewport admission, Mercator screen-cell decluttering, and planetary sites.

use std::collections::HashSet;
use std::f64::consts::PI;

use flightbag::{AerodromeTier, AirportDatabase, AirportRecord, VerticalDatum};

use super::super::style_preset::NavdataFilterStyle;
use super::{
    AeroChartStyle, ClassifiedNavFeature, RWY_CROSSOVER_ZOOMS, airport_runway_crossover_tier,
    classify_record, lookup_airport,
};
use crate::navdata::simwpt::{NavPointKind, NavPointRecord};

struct ZoomPolicy {
    max_apt_tier: u8,
    allow_priv_heli: bool,
    allow_vhf: bool,
    allow_all_nav: bool,
    allow_vfr: bool,
    allow_fixes: bool,
    apt_budget: usize,
    other_budget: usize,
    apt_grid_shift: u32,
    other_grid_shift: u32,
}

fn is_airport_bucket(kind: NavPointKind) -> bool {
    matches!(
        kind,
        NavPointKind::Airport
            | NavPointKind::Heliport
            | NavPointKind::SeaplaneBase
            | NavPointKind::PlanetarySite
    )
}

/// Returns `true` for FAA `VOT` receiver test checkpoints mistakenly packed as `KIND_VOR` (`3`)
/// in older `SIMWPT02` packs (e.g., `SFO 111 MHz` `733 m` east of the real `SFO VOR/DME`);
/// real FAA operational `VOR` stations always publish magnetic variation (`aux0 != 0xFFFF`).
#[must_use]
pub(crate) const fn is_legacy_vot_record(rec: &NavPointRecord) -> bool {
    matches!(rec.kind, NavPointKind::Vor) && rec.aux0 == 0xFFFF
}

/// Filters `candidates` by zoom prominence band & performs deterministic screen-cell decluttering.
#[must_use]
pub fn select_viewport_features(
    candidates: &[&NavPointRecord],
    zoom: f64,
    opaque_paper_chart: bool,
    style: AeroChartStyle,
    airport_db: &AirportDatabase,
) -> Vec<ClassifiedNavFeature> {
    let filter = NavdataFilterStyle::for_chart_style(style);
    select_viewport_features_with_filter(
        candidates,
        zoom,
        opaque_paper_chart,
        style,
        &filter,
        airport_db,
    )
}

/// Filters `candidates` using explicit [`NavdataFilterStyle`] chart rules and declutters by zoom.
#[must_use]
pub fn select_viewport_features_with_filter(
    candidates: &[&NavPointRecord],
    zoom: f64,
    opaque_paper_chart: bool,
    style: AeroChartStyle,
    filter: &NavdataFilterStyle,
    airport_db: &AirportDatabase,
) -> Vec<ClassifiedNavFeature> {
    let policy = zoom_policy(zoom);
    let allow_cnf = zoom >= 11.5;
    let mut airports = Vec::with_capacity(candidates.len().min(512));
    let mut others = Vec::with_capacity(candidates.len().min(512));

    for rec in candidates {
        if is_legacy_vot_record(rec) {
            continue;
        }
        let mut feat = classify_record(rec, airport_db, style);
        if admit_feature(&feat, &policy, filter, allow_cnf) {
            if feat.kind == NavPointKind::Airport {
                apply_airport_scale_regime(&mut feat, zoom, airport_db);
            }
            if is_airport_bucket(feat.kind) {
                airports.push(feat);
            } else {
                others.push(feat);
            }
        }
    }

    let sort_fn = |a: &ClassifiedNavFeature, b: &ClassifiedNavFeature| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| b.longest_rwy_ft.cmp(&a.longest_rwy_ft))
            .then_with(|| a.ident.cmp(&b.ident))
    };
    airports.sort_by(sort_fn);
    others.sort_by(sort_fn);

    let mut kept = declutter_bucket(airports, policy.apt_grid_shift, policy.apt_budget);
    let mut kept_others = declutter_bucket(others, policy.other_grid_shift, policy.other_budget);
    mark_colocated_vors(&kept, &mut kept_others);
    kept.extend(kept_others);
    let _ = opaque_paper_chart;
    kept
}

fn admit_feature(
    feat: &ClassifiedNavFeature,
    policy: &ZoomPolicy,
    filter: &NavdataFilterStyle,
    allow_cnf: bool,
) -> bool {
    match feat.kind {
        NavPointKind::Airport => {
            let is_minor_private = feat.is_private && !feat.is_military && !feat.towered;
            if filter.hide_private_and_heliports && is_minor_private {
                return false;
            }
            if filter.hard_surface_airports_only && !feat.hard_surface {
                return false;
            }
            if filter.min_airport_runway_ft > 0 {
                let longest = u32::try_from(feat.longest_rwy_ft.max(0)).unwrap_or(0);
                if longest < filter.min_airport_runway_ft {
                    return false;
                }
            }
            policy.max_apt_tier > 0
                && (!is_minor_private || policy.allow_priv_heli)
                && feat.tier <= policy.max_apt_tier
        }
        NavPointKind::Heliport | NavPointKind::SeaplaneBase => {
            !filter.hide_private_and_heliports && policy.allow_priv_heli
        }
        NavPointKind::Vortac | NavPointKind::VorDme | NavPointKind::Vor => policy.allow_vhf,
        NavPointKind::Tacan | NavPointKind::Dme | NavPointKind::Ndb | NavPointKind::NdbDme => {
            policy.allow_all_nav
        }
        NavPointKind::VfrWaypoint => filter.show_vfr_waypoints && policy.allow_vfr,
        NavPointKind::Fix => policy.allow_fixes && (!feat.is_cnf || allow_cnf),
        NavPointKind::PlanetarySite => true,
    }
}

/// Marks radio NAVAIDs within `1.6 km` of any admitted paved airport for IAC 2 white-dot portrayal.
fn mark_colocated_vors(airports: &[ClassifiedNavFeature], others: &mut [ClassifiedNavFeature]) {
    let paved_centers: Vec<(f64, f64)> = airports
        .iter()
        .filter(|a| a.rwy_tier.is_some())
        .map(|a| (a.lat_deg, a.lon_deg))
        .collect();
    if paved_centers.is_empty() {
        return;
    }
    const COLOCATED_RADIUS_SQ_M: f64 = 1_600.0 * 1_600.0;
    for feat in others.iter_mut() {
        if !matches!(
            feat.kind,
            NavPointKind::Vor
                | NavPointKind::VorDme
                | NavPointKind::Vortac
                | NavPointKind::Tacan
                | NavPointKind::Dme
        ) {
            continue;
        }
        let cos_lat = feat.lat_deg.to_radians().cos().abs().max(0.1);
        feat.colocated_vor = paved_centers.iter().any(|&(alat, alon)| {
            let dy_m = (feat.lat_deg - alat) * 111_132.0;
            let dx_m = (feat.lon_deg - alon) * 111_320.0 * cos_lat;
            dx_m * dx_m + dy_m * dy_m <= COLOCATED_RADIUS_SQ_M
        });
    }
}

fn apply_airport_scale_regime(
    feat: &mut ClassifiedNavFeature,
    zoom: f64,
    airport_db: &AirportDatabase,
) {
    if feat.hard_surface
        && (!feat.is_private || feat.is_military || feat.towered)
        && let Some(apt) = lookup_airport(airport_db, &feat.ident)
        && let Some(rwy_tier) = airport_runway_crossover_tier(apt)
        && let Some((min_lat, max_lat)) = hard_runway_lat_bounds(apt)
    {
        feat.rwy_tier = Some(rwy_tier);
        feat.detail_symbol_id = Some(circular_detail_symbol_id(feat));
        let pad_deg = ((max_lat - min_lat) * 0.16).clamp(0.0012, 0.0045);
        feat.beacon_north_lat_deg = Some(max_lat + pad_deg);
        let cross_z = RWY_CROSSOVER_ZOOMS
            .get(usize::from(rwy_tier))
            .copied()
            .unwrap_or(11.4);
        feat.use_true_runway_pattern = zoom >= cross_z;
        if feat.use_true_runway_pattern {
            feat.map_aligned = false;
            return;
        }
    }

    if zoom < 8.5 {
        simplify_airport_for_overview(feat);
    }
}

fn circular_detail_symbol_id(feat: &ClassifiedNavFeature) -> String {
    if feat.is_military {
        "apt_ov_mil".to_owned()
    } else if feat.is_private && !feat.towered {
        "apt_r_m".to_owned()
    } else {
        let color = if feat.towered { "b" } else { "m" };
        if feat.has_fuel {
            format!("apt_ov_{color}_f")
        } else {
            format!("apt_ov_{color}")
        }
    }
}

fn hard_runway_lat_bounds(apt: &AirportRecord) -> Option<(f64, f64)> {
    let mut bounds: Option<(f64, f64)> = None;
    for rwy in &apt.runways {
        if rwy.surface.is_unpaved() {
            continue;
        }
        let [end_a, _] = &rwy.ends;
        let Some(g) = apt.landing_runway(end_a.designator.as_str(), VerticalDatum::EllipsoidWgs84)
        else {
            continue;
        };
        let lo = g.pavement_start.latitude_deg.min(g.far_end.latitude_deg);
        let hi = g.pavement_start.latitude_deg.max(g.far_end.latitude_deg);
        bounds = Some(bounds.map_or((lo, hi), |(prev_lo, prev_hi)| {
            (prev_lo.min(lo), prev_hi.max(hi))
        }));
    }
    bounds
}

fn simplify_airport_for_overview(feat: &mut ClassifiedNavFeature) {
    feat.map_aligned = false;
    feat.symbol_id = if feat.is_military {
        "apt_ov_mil".to_owned()
    } else {
        let color = if feat.towered { "b" } else { "m" };
        if feat.has_fuel {
            format!("apt_ov_{color}_f")
        } else {
            format!("apt_ov_{color}")
        }
    };
}

fn declutter_bucket(
    classified: Vec<ClassifiedNavFeature>,
    grid_shift: u32,
    budget: usize,
) -> Vec<ClassifiedNavFeature> {
    if budget == 0 {
        return Vec::new();
    }
    let cells_per_world = f64::from(1_u32 << grid_shift.min(24));
    let mut occupied: HashSet<(i64, i64)> = HashSet::with_capacity(budget * 2);
    let mut kept = Vec::with_capacity(budget);

    for feat in classified {
        let cell = mercator_cell(feat.lat_deg, feat.lon_deg, cells_per_world);
        if occupied.contains(&cell) {
            continue;
        }
        occupied.insert(cell);
        kept.push(feat);
        if kept.len() >= budget {
            break;
        }
    }
    kept
}

impl ZoomPolicy {
    #[allow(clippy::too_many_arguments)]
    const fn new(
        max_apt_tier: u8,
        allow_priv_heli: bool,
        allow_vhf: bool,
        allow_all_nav: bool,
        allow_vfr: bool,
        allow_fixes: bool,
        apt_budget: usize,
        other_budget: usize,
        apt_grid_shift: u32,
        other_grid_shift: u32,
    ) -> Self {
        Self {
            max_apt_tier,
            allow_priv_heli,
            allow_vhf,
            allow_all_nav,
            allow_vfr,
            allow_fixes,
            apt_budget,
            other_budget,
            apt_grid_shift,
            other_grid_shift,
        }
    }
}

fn zoom_policy(zoom: f64) -> ZoomPolicy {
    let (t2, t3, t4) = (
        AerodromeTier::Tier2Regional as u8,
        AerodromeTier::Tier3Local as u8,
        AerodromeTier::Tier4Minor as u8,
    );
    // Use strictly nested dyadic quadtree cells (`2^shift` per world) with budgets as high
    // safety ceilings so zooming in never causes an already-selected airport to vanish when
    // cell boundaries subdivide.
    if zoom < 3.6 {
        ZoomPolicy::new(0, false, false, false, false, false, 0, 0, 8, 8)
    } else if zoom < 5.0 {
        ZoomPolicy::new(t2, false, false, false, false, false, 4_000, 0, 9, 8)
    } else if zoom < 6.5 {
        ZoomPolicy::new(t2, false, true, false, false, false, 4_000, 2_000, 11, 10)
    } else if zoom < 8.2 {
        ZoomPolicy::new(t3, false, true, true, false, false, 4_000, 2_000, 13, 12)
    } else if zoom < 9.8 {
        ZoomPolicy::new(
            t4,
            zoom >= 9.0,
            true,
            true,
            true,
            false,
            4_000,
            2_000,
            15,
            14,
        )
    } else {
        ZoomPolicy::new(t4, true, true, true, true, true, 4_000, 2_000, 17, 16)
    }
}

fn mercator_cell(lat_deg: f64, lon_deg: f64, cells_per_world: f64) -> (i64, i64) {
    let clamped_lat = lat_deg.clamp(-85.0511, 85.0511).to_radians();
    let u = ((lon_deg + 180.0) / 360.0).clamp(0.0, 0.999_999_999_999);
    let sin_lat = clamped_lat.sin();
    let v =
        (0.5 - ((1.0 + sin_lat) / (1.0 - sin_lat)).ln() / (4.0 * PI)).clamp(0.0, 0.999_999_999_999);
    (
        (u * cells_per_world).floor() as i64,
        (v * cells_per_world).floor() as i64,
    )
}

#[cfg(test)]
mod tests;
