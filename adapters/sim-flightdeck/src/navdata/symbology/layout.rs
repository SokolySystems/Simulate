//! Zoom-banded viewport admission, Mercator screen-cell decluttering, and planetary sites.

use std::collections::HashSet;
use std::f64::consts::PI;

use sim_scenery::{AerodromeTier, AirportDatabase, CatalogVerticalDatum};

use super::{AeroChartStyle, ClassifiedNavFeature, classify_record, lookup_airport};
use crate::navdata::simwpt::{NavPointKind, NavPointRecord};
use crate::planet::{PlanetaryBodyId, PlanetaryReference};

struct ZoomPolicy {
    max_apt_tier: u8,
    allow_priv_heli: bool,
    allow_vhf: bool,
    allow_all_nav: bool,
    allow_vfr: bool,
    allow_fixes: bool,
    apt_budget: usize,
    other_budget: usize,
    apt_cell_px: f64,
    other_cell_px: f64,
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
        let mut feat = classify_record(rec, airport_db, style);
        let admitted = match feat.kind {
            NavPointKind::Airport => {
                policy.max_apt_tier > 0
                    && (!feat.is_private || policy.allow_priv_heli)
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

    let band_zoom = declutter_band_zoom(zoom);
    let mut kept = declutter_bucket(airports, band_zoom, policy.apt_cell_px, policy.apt_budget);
    kept.extend(declutter_bucket(others, band_zoom, policy.other_cell_px, policy.other_budget));
    let _ = opaque_paper_chart;
    kept
}

fn apply_airport_scale_regime(
    feat: &mut ClassifiedNavFeature,
    zoom: f64,
    airport_db: &AirportDatabase,
) {
    let icon_rwy_pt = 16.8 * icon_scale_for_zoom(zoom);
    let cos_lat = feat.lat_deg.to_radians().cos().abs().max(0.15);
    let meters_per_pt = (78_271.517 * cos_lat) / 2.0_f64.powf(zoom);
    let true_rwy_pt = if feat.longest_rwy_ft > 0 {
        (f64::from(feat.longest_rwy_ft) * 0.3048) / meters_per_pt.max(1e-3)
    } else {
        0.0
    };

    if feat.hard_surface && !feat.is_private && true_rwy_pt >= icon_rwy_pt
        && let Some(apt) = lookup_airport(airport_db, &feat.ident)
        && let Some((min_lat, max_lat)) = hard_runway_lat_bounds(apt)
    {
        feat.use_true_runway_pattern = true;
        feat.map_aligned = false;
        let pad_deg = ((max_lat - min_lat) * 0.16).clamp(0.0012, 0.0045);
        feat.beacon_north_lat_deg = Some(max_lat + pad_deg);
        return;
    }

    if zoom < 8.5 {
        simplify_airport_for_overview(feat);
    }
}

fn hard_runway_lat_bounds(apt: &sim_scenery::AirportRecord) -> Option<(f64, f64)> {
    let mut bounds: Option<(f64, f64)> = None;
    for rwy in &apt.runways {
        if rwy.surface.is_unpaved() {
            continue;
        }
        let [end_a, _] = &rwy.ends;
        let Some(g) = apt.landing_runway(end_a.designator.as_str(), CatalogVerticalDatum::EllipsoidWgs84) else {
            continue;
        };
        let lo = g.pavement_start.lat_deg().min(g.far_end.lat_deg());
        let hi = g.pavement_start.lat_deg().max(g.far_end.lat_deg());
        bounds = Some(bounds.map_or((lo, hi), |(prev_lo, prev_hi)| (prev_lo.min(lo), prev_hi.max(hi))));
    }
    bounds
}

fn icon_scale_for_zoom(zoom: f64) -> f64 {
    let z = zoom.clamp(4.0, 16.0);
    if z <= 7.0 {
        0.82 + ((z - 4.0) / 3.0) * (0.94 - 0.82)
    } else if z <= 10.0 {
        0.94 + ((z - 7.0) / 3.0) * (1.05 - 0.94)
    } else if z <= 13.0 {
        1.05 + ((z - 10.0) / 3.0) * (1.16 - 1.05)
    } else {
        1.16
    }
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

fn declutter_band_zoom(zoom: f64) -> f64 {
    if zoom < 5.0 {
        4.3
    } else if zoom < 6.5 {
        5.8
    } else if zoom < 8.2 {
        7.4
    } else if zoom < 9.8 {
        9.0
    } else if zoom < 11.5 {
        10.6
    } else {
        12.2
    }
}

fn declutter_bucket(
    classified: Vec<ClassifiedNavFeature>,
    band_zoom: f64,
    cell_px: f64,
    budget: usize,
) -> Vec<ClassifiedNavFeature> {
    if budget == 0 {
        return Vec::new();
    }
    let world_px = 512.0 * 2.0_f64.powf(band_zoom);
    let mut occupied: HashSet<(i64, i64)> = HashSet::with_capacity(budget * 2);
    let mut kept = Vec::with_capacity(budget);

    for feat in classified {
        let cell = mercator_cell(feat.lat_deg, feat.lon_deg, world_px, cell_px);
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
        apt_cell_px: f64,
        other_cell_px: f64,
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
            apt_cell_px,
            other_cell_px,
        }
    }
}

fn zoom_policy(zoom: f64) -> ZoomPolicy {
    let (t2, t3, t4) = (
        AerodromeTier::Tier2Regional as u8,
        AerodromeTier::Tier3Local as u8,
        AerodromeTier::Tier4Minor as u8,
    );
    // Keep budgets as high safety ceilings so spatial Mercator-cell decluttering alone controls
    // density uniformly across the viewport — dense regions can never starve sparse regions
    // at the same zoom level.
    if zoom < 3.6 {
        ZoomPolicy::new(0, false, false, false, false, false, 0, 0, 40.0, 40.0)
    } else if zoom < 5.0 {
        ZoomPolicy::new(t2, false, false, false, false, false, 4_000, 0, 26.0, 48.0)
    } else if zoom < 6.5 {
        ZoomPolicy::new(t2, false, true, false, false, false, 4_000, 2_000, 20.0, 40.0)
    } else if zoom < 8.2 {
        ZoomPolicy::new(t3, false, true, true, false, false, 4_000, 2_000, 14.0, 34.0)
    } else if zoom < 9.8 {
        ZoomPolicy::new(t4, zoom >= 9.0, true, true, true, false, 4_000, 2_000, 9.0, 26.0)
    } else {
        ZoomPolicy::new(t4, true, true, true, true, true, 4_000, 2_000, 6.0, 18.0)
    }
}

fn mercator_cell(lat_deg: f64, lon_deg: f64, world_px: f64, cell_px: f64) -> (i64, i64) {
    let clamped_lat = lat_deg.clamp(-85.0511, 85.0511).to_radians();
    let x = ((lon_deg + 180.0) / 360.0) * world_px;
    let sin_lat = clamped_lat.sin();
    let y = (0.5 - ((1.0 + sin_lat) / (1.0 - sin_lat)).ln() / (4.0 * PI)) * world_px;
    ((x / cell_px).floor() as i64, (y / cell_px).floor() as i64)
}

/// Named landmarks for Moon and Mars when rendering non-Earth planetary globes.
#[must_use]
pub fn planetary_sites(planet: &PlanetaryReference) -> Vec<ClassifiedNavFeature> {
    let raw: &[(&str, &str, &str, f64, f64)] = match planet.id {
        PlanetaryBodyId::MoonIauSphere => &[
            ("APOLLO11", "Mare Tranquillitatis Statio", "MOON", 0.6741, 23.4730),
            ("TYCHO", "Tycho Central Peak", "MOON", -43.31, -11.36),
            ("SHACKLETON", "Shackleton South Rim", "MOON", -89.54, 0.0),
            ("COPERNICUS", "Copernicus Crater Floor", "MOON", 9.62, -20.08),
        ],
        PlanetaryBodyId::MarsIauSpheroid => &[
            ("JEZERO", "Jezero Delta Octavia E. Butler", "MARS", 18.4447, 77.4508),
            ("OLYMPUS", "Olympus Mons Caldera", "MARS", 18.65, -133.80),
            ("GALE", "Gale Crater Aeolis Mons", "MARS", -5.40, 137.80),
            ("VALLES", "Valles Marineris Melas Chasma", "MARS", -10.30, -72.80),
        ],
        PlanetaryBodyId::EarthWgs84Egm96 | PlanetaryBodyId::EarthWgs84Ellipsoid => &[],
    };
    raw.iter()
        .map(|&(ident, name, region, lat, lon)| ClassifiedNavFeature {
            ident: ident.to_owned(),
            kind: NavPointKind::PlanetarySite,
            name: name.to_owned(),
            region: region.to_owned(),
            lat_deg: lat,
            lon_deg: lon,
            elev_ft: 0,
            symbol_id: "site_planetary".to_owned(),
            tag_label: ident.to_owned(),
            tag_palette: "site_planet",
            lighting_code: "",
            light_halo: false,
            map_aligned: false,
            towered: false,
            hard_surface: false,
            has_fuel: false,
            has_beacon: false,
            beacon_part_time: false,
            mag_var_deg: None,
            is_private: false,
            is_military: false,
            is_cnf: false,
            rwy_hdg_deg: None,
            longest_rwy_ft: 0,
            tier: 1,
            priority: 10,
            runways: Vec::new(),
            use_true_runway_pattern: false,
            beacon_north_lat_deg: None,
        })
        .collect()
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
        let db = AirportDatabase::builtin();
        let west_only = select_viewport_features(
            &[&recs[320]],
            5.8,
            false,
            AeroChartStyle::Base,
            db,
        );
        let full_conus = select_viewport_features(&refs, 5.8, false, AeroChartStyle::Base, db);
        assert!(west_only.iter().any(|f| f.ident == "ZZWS"));
        assert!(
            full_conus.iter().any(|f| f.ident == "ZZWS"),
            "dense East Coast cluster must not starve sparse western airport at same zoom"
        );
    }

    #[test]
    fn airport_tiers_and_priorities_follow_strict_hierarchy() {
        use crate::navdata::simwpt::{
            FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_BEACON, FLAG_APT_HAS_FUEL,
            FLAG_APT_LONG_RWY_OVER_8069, FLAG_APT_PRIVATE, FLAG_APT_TOWERED,
        };

        let mk = |ident: &str, kind: NavPointKind, flags: u32, longest_100ft: u16| NavPointRecord {
            ident: ident.to_owned(),
            kind,
            state: "PA".to_owned(),
            name: ident.to_owned(),
            lat_deg: 40.6,
            lon_deg: -75.4,
            flags,
            aux0: 0xFFFF,
            aux1: longest_100ft,
        };
        let db = AirportDatabase::builtin();
        let tier1 = classify_record(
            &mk(
                "ZT1",
                NavPointKind::Airport,
                FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL | FLAG_APT_LONG_RWY_OVER_8069,
                100,
            ),
            db,
            AeroChartStyle::Base,
        );
        let tier2_twr = classify_record(
            &mk(
                "ZT2T",
                NavPointKind::Airport,
                FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL,
                38,
            ),
            db,
            AeroChartStyle::Base,
        );
        let tier2_untwr = classify_record(
            &mk(
                "ZT2U",
                NavPointKind::Airport,
                FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL,
                55,
            ),
            db,
            AeroChartStyle::Base,
        );
        let tier3_local = classify_record(
            &mk(
                "ZT3",
                NavPointKind::Airport,
                FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_BEACON,
                30,
            ),
            db,
            AeroChartStyle::Base,
        );
        let tier4_turf = classify_record(
            &mk("ZT4", NavPointKind::Airport, 0, 22),
            db,
            AeroChartStyle::Base,
        );
        let tier4_priv = classify_record(
            &mk("ZPRV", NavPointKind::Airport, FLAG_APT_PRIVATE, 20),
            db,
            AeroChartStyle::Base,
        );
        assert_eq!(tier1.tier, 1);
        assert_eq!(tier2_twr.tier, 2);
        assert_eq!(tier2_untwr.tier, 2);
        assert_eq!(tier3_local.tier, 3);
        assert_eq!(tier4_turf.tier, 4);
        assert_eq!(tier4_priv.tier, 4);
        assert!(tier1.priority < tier2_twr.priority);
        assert!(tier2_twr.priority < tier2_untwr.priority);
        assert!(tier2_untwr.priority < tier3_local.priority);
        assert!(tier3_local.priority < tier4_turf.priority);
        assert!(tier4_turf.priority < tier4_priv.priority);
    }
}
