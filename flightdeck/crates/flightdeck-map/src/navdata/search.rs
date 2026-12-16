//! Multi-format aeronautical search: coordinates, PBD radials, ident prefixes, facility names,
//! and viewport-aware effective-distance ranking.

mod coords;

use flightbag::{AirportDatabase, AirportRecord};
use flightdeck_link::planet::PlanetaryReference;

use super::simwpt::{NavPointKind, SimWptIndex};
use super::symbology::{
    AeroChartStyle, ClassifiedNavFeature, classify_record, is_legacy_vot_record,
};

pub use coords::parse_coordinate_or_pbd;

const METRES_PER_NM: f64 = 1_852.0;

#[derive(Clone, Copy)]
struct RankKey {
    tier: u8,
    effective_nm: f64,
    prominence: u16,
}

/// Executes unified prefix, name-substring, airport-DB, coordinate, and PBD search and ranking.
#[must_use]
pub fn search_nav_candidates(
    index: &SimWptIndex,
    db: &AirportDatabase,
    planet: &PlanetaryReference,
    raw_query: &str,
    near: Option<(f64, f64)>,
    viewport_bbox: Option<(f64, f64, f64, f64)>,
    limit: usize,
) -> Vec<ClassifiedNavFeature> {
    let query = raw_query.trim().to_ascii_uppercase();
    if query.is_empty() || limit == 0 {
        return Vec::new();
    }

    let mut results: Vec<ClassifiedNavFeature> = Vec::new();
    let mut is_name_match: Vec<bool> = Vec::new();

    if let Some(coord_feat) = parse_coordinate_or_pbd(&query, Some(index), db, planet) {
        results.push(coord_feat);
        is_name_match.push(false);
    }

    collect_prefix_candidates(index, db, &query, &mut results, &mut is_name_match);

    if query.len() >= 3 && query.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ') {
        collect_name_candidates(index, db, &query, &mut results, &mut is_name_match);
    }

    rank_candidates(
        &mut results,
        &query,
        planet.render_radius_m,
        near,
        viewport_bbox,
    );
    results.truncate(limit);
    results
}

/// Sorts an already-assembled list of candidates with effective-distance + viewport weighting.
pub fn sort_search_results(
    results: &mut [ClassifiedNavFeature],
    query: &str,
    planet: &PlanetaryReference,
    near: Option<(f64, f64)>,
) {
    rank_candidates(results, query, planet.render_radius_m, near, None);
}

/// Sorts candidates with an explicit viewport bounding box `(min_lat, min_lon, max_lat, max_lon)`.
#[cfg(test)]
pub(crate) fn sort_search_results_with_viewport(
    results: &mut [ClassifiedNavFeature],
    query: &str,
    planet: &PlanetaryReference,
    near: Option<(f64, f64)>,
    viewport_bbox: Option<(f64, f64, f64, f64)>,
) {
    rank_candidates(results, query, planet.render_radius_m, near, viewport_bbox);
}

fn collect_prefix_candidates(
    index: &SimWptIndex,
    db: &AirportDatabase,
    query: &str,
    results: &mut Vec<ClassifiedNavFeature>,
    is_name_match: &mut Vec<bool>,
) {
    let token: String = query
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if token.is_empty() {
        return;
    }
    for rec in index.search_prefix(&token, 200) {
        if is_legacy_vot_record(rec) {
            continue;
        }
        let feat = classify_record(rec, db, AeroChartStyle::Base);
        push_unique(results, is_name_match, feat, false);
    }
    if token.len() == 3 {
        let k_pref = format!("K{token}");
        for rec in index.search_prefix(&k_pref, 24) {
            if is_legacy_vot_record(rec) {
                continue;
            }
            let feat = classify_record(rec, db, AeroChartStyle::Base);
            push_unique(results, is_name_match, feat, false);
        }
    }
    if let Some((_, apt)) = db.by_code(&token).or_else(|| {
        (token.len() == 3)
            .then(|| format!("K{token}"))
            .and_then(|k| db.by_code(&k))
    }) {
        push_unique(results, is_name_match, airport_record_feature(apt), false);
    }
}

fn collect_name_candidates(
    index: &SimWptIndex,
    db: &AirportDatabase,
    query: &str,
    results: &mut Vec<ClassifiedNavFeature>,
    is_name_match: &mut Vec<bool>,
) {
    let mut name_hits = 0_usize;
    for rec in index.records() {
        if is_legacy_vot_record(rec) {
            continue;
        }
        if !rec.ident.starts_with(query) && rec.name.to_ascii_uppercase().contains(query) {
            let feat = classify_record(rec, db, AeroChartStyle::Base);
            if push_unique(results, is_name_match, feat, true) {
                name_hits = name_hits.wrapping_add(1);
                if name_hits >= 48 {
                    break;
                }
            }
        }
    }
    if name_hits < 24 {
        for apt in db.records() {
            if apt.name.to_ascii_uppercase().contains(query)
                || apt.municipality.to_ascii_uppercase().contains(query)
            {
                let feat = airport_record_feature(apt);
                if push_unique(results, is_name_match, feat, true) {
                    name_hits = name_hits.wrapping_add(1);
                    if name_hits >= 48 {
                        break;
                    }
                }
            }
        }
    }
}

fn push_unique(
    results: &mut Vec<ClassifiedNavFeature>,
    flags: &mut Vec<bool>,
    feat: ClassifiedNavFeature,
    name_match: bool,
) -> bool {
    if results
        .iter()
        .any(|existing| existing.ident == feat.ident && existing.kind == feat.kind)
    {
        return false;
    }
    results.push(feat);
    flags.push(name_match);
    true
}

fn rank_candidates(
    results: &mut [ClassifiedNavFeature],
    query: &str,
    radius_m: f64,
    near: Option<(f64, f64)>,
    viewport_bbox: Option<(f64, f64, f64, f64)>,
) {
    let q_clean: String = query
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let k_query = (q_clean.len() == 3).then(|| format!("K{q_clean}"));

    results.sort_by(|a, b| {
        let ka = rank_key(
            a,
            &q_clean,
            k_query.as_deref(),
            radius_m,
            near,
            viewport_bbox,
        );
        let kb = rank_key(
            b,
            &q_clean,
            k_query.as_deref(),
            radius_m,
            near,
            viewport_bbox,
        );
        ka.tier
            .cmp(&kb.tier)
            .then_with(|| ka.effective_nm.total_cmp(&kb.effective_nm))
            .then_with(|| ka.prominence.cmp(&kb.prominence))
            .then_with(|| a.ident.cmp(&b.ident))
    });
}

fn rank_key(
    feat: &ClassifiedNavFeature,
    query: &str,
    k_query: Option<&str>,
    radius_m: f64,
    near: Option<(f64, f64)>,
    viewport_bbox: Option<(f64, f64, f64, f64)>,
) -> RankKey {
    let tier = if feat.ident.contains('/') || feat.tag_palette == "coord" {
        0
    } else if feat.ident == query {
        1
    } else if k_query.is_some_and(|k| feat.kind == NavPointKind::Airport && feat.ident == k) {
        2
    } else if feat.ident.starts_with(query) {
        3
    } else {
        4
    };

    let prominence = feat.kind.prominence_rank();
    let effective_nm = if let Some((ref_lat, ref_lon)) = near {
        let dist_nm =
            great_circle_m(radius_m, ref_lat, ref_lon, feat.lat_deg, feat.lon_deg) / METRES_PER_NM;
        if tier <= 2 {
            // Exact ident matches break ties strictly by distance (+ tiny airport preference within 1 NM).
            dist_nm + f64::from(prominence) * 0.05
        } else {
            let (weight, bias_nm) = kind_distance_weight(feat);
            let inside_viewport =
                viewport_bbox.is_some_and(|(min_lat, min_lon, max_lat, max_lon)| {
                    feat.lat_deg >= min_lat
                        && feat.lat_deg <= max_lat
                        && feat.lon_deg >= min_lon
                        && feat.lon_deg <= max_lon
                });
            let vp_mult = if inside_viewport { 0.7 } else { 1.0 };
            (dist_nm * weight + bias_nm) * vp_mult
        }
    } else {
        f64::from(prominence) * 100.0
    };

    RankKey {
        tier,
        effective_nm,
        prominence,
    }
}

const fn kind_distance_weight(feat: &ClassifiedNavFeature) -> (f64, f64) {
    match feat.kind {
        NavPointKind::Airport if feat.is_private && !feat.is_military && !feat.towered => {
            (1.8, 40.0)
        }
        NavPointKind::Airport => (1.0, 0.0),
        NavPointKind::Heliport | NavPointKind::SeaplaneBase => (1.8, 40.0),
        NavPointKind::Vortac
        | NavPointKind::VorDme
        | NavPointKind::Vor
        | NavPointKind::Tacan
        | NavPointKind::Dme
        | NavPointKind::Ndb
        | NavPointKind::NdbDme => (1.15, 8.0),
        NavPointKind::Fix | NavPointKind::VfrWaypoint | NavPointKind::PlanetarySite => (1.35, 15.0),
    }
}

fn airport_record_feature(apt: &AirportRecord) -> ClassifiedNavFeature {
    let ident = apt.ids.primary.as_str().to_owned();
    let name = if apt.municipality.is_empty() {
        apt.name.as_ref().to_owned()
    } else {
        format!("{} · {}", apt.name, apt.municipality)
    };
    let runways = apt
        .runways
        .iter()
        .flat_map(|r| r.ends.iter().map(|e| e.designator.as_str().to_owned()))
        .filter(|s| !s.is_empty())
        .collect();
    ClassifiedNavFeature {
        ident: ident.clone(),
        kind: NavPointKind::Airport,
        name,
        region: String::new(),
        lat_deg: apt.lat_deg,
        lon_deg: apt.lon_deg,
        elev_ft: (f64::from(apt.elevation_msl_m) / 0.3048).round() as i32,
        symbol_id: "apt_public".to_owned(),
        tag_label: ident,
        tag_palette: "airport",
        lighting_code: "",
        light_halo: false,
        map_aligned: false,
        towered: apt.towered,
        hard_surface: true,
        has_fuel: false,
        has_beacon: false,
        beacon_part_time: false,
        mag_var_deg: None,
        is_private: false,
        is_military: false,
        is_cnf: false,
        rwy_hdg_deg: None,
        longest_rwy_ft: (f64::from(apt.longest_runway_m) / 0.3048).round() as i32,
        tier: 1,
        priority: 1,
        runways,
        use_true_runway_pattern: false,
        beacon_north_lat_deg: None,
        rwy_tier: None,
        detail_symbol_id: None,
        colocated_vor: false,
    }
}

fn great_circle_m(
    radius_m: f64,
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
) -> f64 {
    let lat1 = lat1_deg.to_radians();
    let lat2 = lat2_deg.to_radians();
    let dlat = lat2 - lat1;
    let dlon = (lon2_deg - lon1_deg).to_radians();
    let sin_dlat = (dlat * 0.5).sin();
    let sin_dlon = (dlon * 0.5).sin();
    let h = sin_dlat * sin_dlat + lat1.cos() * lat2.cos() * sin_dlon * sin_dlon;
    2.0 * radius_m.max(1_000.0) * h.clamp(0.0, 1.0).sqrt().asin()
}
