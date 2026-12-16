//! Coordinate and Place-Bearing-Distance (`PBD`) parsing helpers for aeronautical search.

use core::f64::consts::PI;

use flightbag::AirportDatabase;
use flightdeck_link::planet::PlanetaryReference;

use super::super::simwpt::{NavPointKind, NavPointRecord, SimWptIndex};
use super::super::symbology::{ClassifiedNavFeature, is_legacy_vot_record};

const METRES_PER_NM: f64 = 1_852.0;

/// Parses an explicit coordinate string or Place-Bearing-Distance (`SBJ090015`) into a synthetic feature.
#[must_use]
pub fn parse_coordinate_or_pbd(
    raw_query: &str,
    index: Option<&SimWptIndex>,
    db: &AirportDatabase,
    planet: &PlanetaryReference,
) -> Option<ClassifiedNavFeature> {
    let trimmed = raw_query.trim().to_ascii_uppercase();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((lat, lon, label)) = parse_coord_formats(&trimmed) {
        return Some(make_coord_feature(lat, lon, label));
    }
    if planet.is_earth_wgs84()
        && let Some((lat, lon, label)) = parse_pbd(&trimmed, index, db, planet.render_radius_m)
    {
        return Some(make_coord_feature(lat, lon, label));
    }
    None
}

fn parse_pbd(
    token: &str,
    index: Option<&SimWptIndex>,
    db: &AirportDatabase,
    radius_m: f64,
) -> Option<(f64, f64, String)> {
    let bytes = token.as_bytes();
    if bytes.len() < 8 || bytes.len() > 12 {
        return None;
    }
    let split = bytes.len() - 6;
    let (anchor_ident, radial_dist) = token.split_at(split);
    if !anchor_ident.bytes().all(|b| b.is_ascii_alphanumeric())
        || !radial_dist.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let bearing_deg: f64 = radial_dist.get(0..3)?.parse().ok()?;
    let dist_nm: f64 = radial_dist.get(3..6)?.parse().ok()?;
    if bearing_deg > 360.0 || dist_nm <= 0.0 || dist_nm > 999.0 {
        return None;
    }

    let (lat0, lon0, magvar) = resolve_anchor(anchor_ident, index, db)?;
    let true_brg_deg = (bearing_deg + magvar).rem_euclid(360.0);
    let (lat1, lon1) = project_radial(radius_m, lat0, lon0, true_brg_deg, dist_nm * METRES_PER_NM);
    Some((lat1, lon1, format!("{anchor_ident}{radial_dist}")))
}

fn resolve_anchor(
    ident: &str,
    index: Option<&SimWptIndex>,
    db: &AirportDatabase,
) -> Option<(f64, f64, f64)> {
    if let Some(idx) = index {
        let mut best: Option<&NavPointRecord> = None;
        for rec in idx.search_prefix(ident, 16) {
            if rec.ident != ident || is_legacy_vot_record(rec) {
                continue;
            }
            if best.is_none_or(|b| rec.kind.prominence_rank() < b.kind.prominence_rank()) {
                best = Some(rec);
            }
        }
        if let Some(rec) = best {
            return Some((
                rec.lat_deg,
                rec.lon_deg,
                rec.navaid_mag_var_deg().unwrap_or(0.0),
            ));
        }
    }
    db.by_code(ident)
        .or_else(|| {
            (ident.len() == 3)
                .then(|| format!("K{ident}"))
                .and_then(|k| db.by_code(&k))
        })
        .map(|(_, apt)| (apt.lat_deg, apt.lon_deg, 0.0))
}

fn parse_coord_formats(raw: &str) -> Option<(f64, f64, String)> {
    for sep in ['/', ','] {
        if raw.contains(sep) {
            let parts: Vec<&str> = raw.split(sep).map(str::trim).collect();
            if let [lat_s, lon_s] = parts.as_slice()
                && let (Some(lat), Some(lon)) =
                    (parse_angle(lat_s, true), parse_angle(lon_s, false))
            {
                return Some((lat, lon, format_compact_lat_lon(lat, lon)));
            }
        }
    }

    if raw.len() == 11 {
        let b = raw.as_bytes();
        if let (Some(&lat_h), Some(&lon_h)) = (b.get(4), b.get(10))
            && matches!(lat_h, b'N' | b'S')
            && matches!(lon_h, b'E' | b'W')
        {
            let d_lat: f64 = raw.get(0..2)?.parse().ok()?;
            let m_lat: f64 = raw.get(2..4)?.parse().ok()?;
            let d_lon: f64 = raw.get(5..8)?.parse().ok()?;
            let m_lon: f64 = raw.get(8..10)?.parse().ok()?;
            if m_lat < 60.0 && m_lon < 60.0 {
                let lat = (d_lat + m_lat / 60.0) * if lat_h == b'S' { -1.0 } else { 1.0 };
                let lon = (d_lon + m_lon / 60.0) * if lon_h == b'W' { -1.0 } else { 1.0 };
                if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
                    return Some((lat, lon, raw.to_owned()));
                }
            }
        }
    }

    parse_spaced_dms_pair(raw)
}

fn parse_spaced_dms_pair(raw: &str) -> Option<(f64, f64, String)> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.len() < 2 {
        return None;
    }
    for split in 1..tokens.len() {
        let lhs = tokens.get(..split)?.join(" ");
        let rhs = tokens.get(split..)?.join(" ");
        if let (Some(lat), Some(lon)) = (parse_angle(&lhs, true), parse_angle(&rhs, false)) {
            return Some((lat, lon, format_compact_lat_lon(lat, lon)));
        }
    }
    None
}

fn parse_angle(raw: &str, is_lat: bool) -> Option<f64> {
    let mut s = raw.trim().to_owned();
    if s.is_empty() {
        return None;
    }
    let (sign, saw_hem) = strip_hemisphere(&mut s, is_lat);
    let cleaned = s.replace(['°', '\'', '"'], " ");
    let nums: Vec<f64> = cleaned
        .split_whitespace()
        .filter_map(|p| p.parse::<f64>().ok())
        .collect();
    if nums.is_empty() || nums.len() > 3 || !nums.iter().all(|v| v.is_finite()) {
        return None;
    }
    if nums.len() >= 2 && !saw_hem && !s.trim_start().starts_with('-') && !raw.contains('°') {
        return None;
    }
    let deg0 = *nums.first()?;
    let local_sign = if deg0 < 0.0 && !saw_hem { -1.0 } else { sign };
    let min = nums.get(1).copied().unwrap_or(0.0);
    let sec = nums.get(2).copied().unwrap_or(0.0);
    if min < 0.0 || min >= 60.0 || sec < 0.0 || sec >= 60.0 {
        return None;
    }
    let value = (deg0.abs() + min / 60.0 + sec / 3_600.0) * local_sign;
    let bound = if is_lat { 90.0 } else { 180.0 };
    (-bound..=bound).contains(&value).then_some(value)
}

fn strip_hemisphere(s: &mut String, is_lat: bool) -> (f64, bool) {
    let hem_sign = |ch: char| -> Option<f64> {
        match (is_lat, ch) {
            (true, 'N') => Some(1.0),
            (true, 'S') => Some(-1.0),
            (false, 'E') => Some(1.0),
            (false, 'W') => Some(-1.0),
            _ => None,
        }
    };
    if let Some(first) = s.chars().next()
        && let Some(h) = hem_sign(first)
    {
        s.remove(0);
        return (h, true);
    }
    if let Some(last) = s.chars().last()
        && let Some(h) = hem_sign(last)
    {
        s.pop();
        return (h, true);
    }
    (1.0, false)
}

fn format_compact_lat_lon(lat: f64, lon: f64) -> String {
    let lat_h = if lat < 0.0 { 'S' } else { 'N' };
    let lon_h = if lon < 0.0 { 'W' } else { 'E' };
    format!("{:.2}{lat_h}/{:.2}{lon_h}", lat.abs(), lon.abs())
}

fn make_coord_feature(lat_deg: f64, lon_deg: f64, ident: String) -> ClassifiedNavFeature {
    let name = format!("{lat_deg:.4}, {lon_deg:.4}");
    ClassifiedNavFeature {
        ident: ident.clone(),
        kind: NavPointKind::Fix,
        name,
        region: "COORD".to_owned(),
        lat_deg,
        lon_deg,
        elev_ft: 0,
        symbol_id: "waypoint".to_owned(),
        tag_label: ident,
        tag_palette: "coord",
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
        tier: 0,
        priority: 0,
        runways: Vec::new(),
        use_true_runway_pattern: false,
        beacon_north_lat_deg: None,
        rwy_tier: None,
        detail_symbol_id: None,
        colocated_vor: false,
    }
}

fn project_radial(
    radius_m: f64,
    lat_deg: f64,
    lon_deg: f64,
    true_brg_deg: f64,
    dist_m: f64,
) -> (f64, f64) {
    let angular = dist_m / radius_m.max(1_000.0);
    let lat1 = lat_deg.to_radians();
    let lon1 = lon_deg.to_radians();
    let brg = true_brg_deg.to_radians();
    let sin_lat2 = lat1.sin() * angular.cos() + lat1.cos() * angular.sin() * brg.cos();
    let lat2 = sin_lat2.clamp(-1.0, 1.0).asin();
    let y = brg.sin() * angular.sin() * lat1.cos();
    let x = angular.cos() - lat1.sin() * lat2.sin();
    let lon2 = ((lon1 + y.atan2(x) + PI).rem_euclid(2.0 * PI)) - PI;
    (lat2.to_degrees(), lon2.to_degrees())
}
