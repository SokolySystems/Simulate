//! Zoom-banded viewport admission, Mercator screen-cell decluttering, and planetary sites.

use std::collections::HashSet;
use std::f64::consts::PI;

use flightbag::{AerodromeTier, AirportDatabase, AirportRecord, VerticalDatum};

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
    let policy = zoom_policy(zoom);
    let allow_cnf = zoom >= 11.5;
    let mut airports = Vec::with_capacity(candidates.len().min(512));
    let mut others = Vec::with_capacity(candidates.len().min(512));

    for rec in candidates {
        if is_legacy_vot_record(rec) {
            continue;
        }
        let mut feat = classify_record(rec, airport_db, style);
        let admitted = match feat.kind {
            NavPointKind::Airport => {
                let is_minor_private = feat.is_private && !feat.is_military && !feat.towered;
                policy.max_apt_tier > 0
                    && (!is_minor_private || policy.allow_priv_heli)
                    && feat.tier <= policy.max_apt_tier
            }
            NavPointKind::Heliport | NavPointKind::SeaplaneBase => policy.allow_priv_heli,
            NavPointKind::Vortac | NavPointKind::VorDme | NavPointKind::Vor => policy.allow_vhf,
            NavPointKind::Tacan | NavPointKind::Dme | NavPointKind::Ndb | NavPointKind::NdbDme => {
                policy.allow_all_nav
            }
            NavPointKind::VfrWaypoint => policy.allow_vfr,
            NavPointKind::Fix => policy.allow_fixes && (!feat.is_cnf || allow_cnf),
            NavPointKind::PlanetarySite => true,
        };
        if admitted {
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
    kept.extend(declutter_bucket(
        others,
        policy.other_grid_shift,
        policy.other_budget,
    ));
    let _ = opaque_paper_chart;
    kept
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
mod tests {
    use super::*;
    use crate::navdata::simwpt::{FLAG_APT_HARD_SURFACE, FLAG_APT_TOWERED};

    #[test]
    fn spatial_invariance_prevents_dense_cluster_from_starving_sparse_region() {
        let mut recs = Vec::with_capacity(321);
        for i in 0..320 {
            let row = i / 20;
            let col = i % 20;
            recs.push(NavPointRecord {
                ident: format!("E{i:03}"),
                kind: NavPointKind::Airport,
                state: "NJ".to_owned(),
                name: format!("East {i}"),
                lat_deg: 36.0 + f64::from(row) * 0.45,
                lon_deg: -82.0 + f64::from(col) * 0.55,
                flags: FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE,
                aux0: 0xFFFF,
                aux1: 60,
            });
        }
        recs.push(NavPointRecord {
            ident: "ZZWS".to_owned(),
            kind: NavPointKind::Airport,
            state: "UT".to_owned(),
            name: "West Field".to_owned(),
            lat_deg: 41.0,
            lon_deg: -112.0,
            flags: FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE,
            aux0: 0xFFFF,
            aux1: 55,
        });

        let refs: Vec<&NavPointRecord> = recs.iter().collect();
        let db = flightbag_airports::builtin();
        let west_only =
            select_viewport_features(&[&recs[320]], 5.8, false, AeroChartStyle::Base, db);
        let full_conus = select_viewport_features(&refs, 5.8, false, AeroChartStyle::Base, db);
        assert!(west_only.iter().any(|f| f.ident == "ZZWS"));
        assert!(
            full_conus.iter().any(|f| f.ident == "ZZWS"),
            "dense East Coast cluster must not starve sparse western airport at same zoom"
        );
    }

    fn tier_classified(
        db: &AirportDatabase,
        ident: &str,
        flags: u32,
        longest_100ft: u16,
    ) -> ClassifiedNavFeature {
        let rec = NavPointRecord {
            ident: ident.to_owned(),
            kind: NavPointKind::Airport,
            state: "PA".to_owned(),
            name: ident.to_owned(),
            lat_deg: 40.6,
            lon_deg: -75.4,
            flags,
            aux0: 0xFFFF,
            aux1: longest_100ft,
        };
        classify_record(&rec, db, AeroChartStyle::Base)
    }

    #[test]
    fn airport_tiers_and_priorities_follow_strict_hierarchy() {
        use crate::navdata::simwpt::{
            FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_BEACON, FLAG_APT_HAS_FUEL,
            FLAG_APT_LONG_RWY_OVER_8069, FLAG_APT_MILITARY, FLAG_APT_PRIVATE, FLAG_APT_TOWERED,
        };

        let db = flightbag_airports::builtin();
        let t1_flags = FLAG_APT_TOWERED
            | FLAG_APT_HARD_SURFACE
            | FLAG_APT_HAS_FUEL
            | FLAG_APT_LONG_RWY_OVER_8069;
        let t2t_flags = FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL;
        let tier1 = tier_classified(db, "ZT1", t1_flags, 100);
        let tier2_twr = tier_classified(db, "ZT2T", t2t_flags, 38);
        let tier2_untwr =
            tier_classified(db, "ZT2U", FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL, 55);
        let tier3_local =
            tier_classified(db, "ZT3", FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_BEACON, 30);
        let tier4_turf = tier_classified(db, "ZT4", 0, 22);
        let tier4_priv = tier_classified(db, "ZPRV", FLAG_APT_PRIVATE, 20);
        let mil_gov_flags = FLAG_APT_PRIVATE
            | FLAG_APT_MILITARY
            | FLAG_APT_TOWERED
            | FLAG_APT_HARD_SURFACE
            | FLAG_APT_LONG_RWY_OVER_8069;
        let mil_gov = tier_classified(db, "ZMIL", mil_gov_flags, 113);
        let nasa_twr = tier_classified(
            db,
            "ZWAL",
            FLAG_APT_PRIVATE
                | FLAG_APT_TOWERED
                | FLAG_APT_HARD_SURFACE
                | FLAG_APT_LONG_RWY_OVER_8069,
            88,
        );
        assert_eq!(tier1.tier, 1);
        assert_eq!(mil_gov.tier, 1);
        assert_eq!(nasa_twr.tier, 1);
        assert_eq!(tier2_twr.tier, 2);
        assert_eq!(tier2_untwr.tier, 2);
        assert_eq!(tier3_local.tier, 3);
        assert_eq!(tier4_turf.tier, 4);
        assert_eq!(tier4_priv.tier, 4);
        assert!(mil_gov.priority < tier4_priv.priority);
        assert!(nasa_twr.priority < tier4_priv.priority);
        assert!(tier1.priority < tier2_twr.priority);
        assert!(tier2_twr.priority < tier2_untwr.priority);
        assert!(tier2_untwr.priority < tier3_local.priority);
        assert!(tier3_local.priority < tier4_turf.priority);
        assert!(tier4_turf.priority < tier4_priv.priority);
    }

    #[test]
    fn airport_selection_is_strictly_monotonic_across_zoom_bands() {
        use crate::navdata::simwpt::{
            FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_BEACON, FLAG_APT_HAS_FUEL,
            FLAG_APT_LONG_RWY_OVER_8069, FLAG_APT_PRIVATE, FLAG_APT_TOWERED,
        };

        let db = flightbag_airports::builtin();
        let mut recs = Vec::new();
        let specs = [
            (
                "ZM01",
                FLAG_APT_TOWERED
                    | FLAG_APT_HARD_SURFACE
                    | FLAG_APT_HAS_FUEL
                    | FLAG_APT_LONG_RWY_OVER_8069,
                110,
                NavPointKind::Airport,
            ),
            (
                "ZM02",
                FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL,
                58,
                NavPointKind::Airport,
            ),
            (
                "ZL03",
                FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_BEACON,
                34,
                NavPointKind::Airport,
            ),
            ("ZN04", 0, 24, NavPointKind::Airport),
            ("ZPR5", FLAG_APT_PRIVATE, 20, NavPointKind::Airport),
            ("ZHL6", FLAG_APT_HARD_SURFACE, 2, NavPointKind::Heliport),
        ];
        for (i, (ident, flags, rwy, kind)) in specs.into_iter().enumerate() {
            for j in 0..8 {
                recs.push(NavPointRecord {
                    ident: format!("{ident}{j}"),
                    kind,
                    state: "PA".to_owned(),
                    name: format!("{ident}{j}"),
                    lat_deg: 39.85 + (i as f64) * 0.008 + (j as f64) * 0.012,
                    lon_deg: -75.40 + (i as f64) * 0.009 + (j as f64) * 0.011,
                    flags,
                    aux0: 0xFFFF,
                    aux1: rwy,
                });
            }
        }
        let refs: Vec<&NavPointRecord> = recs.iter().collect();
        let mut prev_idents: HashSet<String> = HashSet::new();
        for z in [4.3, 5.8, 7.4, 9.0, 10.6, 12.2] {
            let kept = select_viewport_features(&refs, z, false, AeroChartStyle::Base, db);
            let cur_idents: HashSet<String> = kept
                .into_iter()
                .filter(|f| is_airport_bucket(f.kind))
                .map(|f| f.ident)
                .collect();
            for prev in &prev_idents {
                assert!(
                    cur_idents.contains(prev),
                    "airport {prev} selected at lower zoom disappeared at zoom {z}"
                );
            }
            prev_idents = cur_idents;
        }
        assert!(prev_idents.len() >= 12);
    }
}
