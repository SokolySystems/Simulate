//! Coordinate, FRD (`JFK180020`), and crossing-radial (`JFK180/DPK270`) parsing helpers for search.

use flightbag::AirportDatabase;
use flightdeck_ownship::planet::PlanetaryReference;
use serde::Serialize;

use super::super::simwpt::{NavPointKind, SimWptIndex};
use super::super::symbology::ClassifiedNavFeature;
use super::radials::{parse_crossing_radials, parse_frd, split_frd};
use crate::coords::parse_mgrs;

/// Parses an explicit MGRS/ICAO/decimal/DMS coordinate, crossing radial (`JFK180/DPK270`, `JFK180*DPK270`),
/// or Place-Bearing-Distance / FRD (`JFK180020`) token into a synthetic feature.
#[must_use]
pub fn parse_coordinate_or_pbd(
    raw_query: &str,
    index: Option<&SimWptIndex>,
    db: &AirportDatabase,
    planet: &PlanetaryReference,
    near: Option<(f64, f64)>,
) -> Option<ClassifiedNavFeature> {
    let trimmed = raw_query.trim().to_ascii_uppercase();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((lat, lon, label)) = parse_coord_formats(&trimmed, planet.is_earth_wgs84()) {
        let name = format!("{lat:.4}, {lon:.4}");
        return Some(make_coord_feature(lat, lon, label, "COORD", name));
    }
    if planet.is_earth_wgs84() {
        if let Some(res) = parse_crossing_radials(&trimmed, index, db, near) {
            return Some(make_coord_feature(
                res.lat_deg,
                res.lon_deg,
                res.ident,
                res.region,
                res.display_name,
            ));
        }
        if let Some(res) = parse_frd(&trimmed, index, db, planet.sphere(), near) {
            return Some(make_coord_feature(
                res.lat_deg,
                res.lon_deg,
                res.ident,
                res.region,
                res.display_name,
            ));
        }
    }
    None
}

/// A position a pilot typed.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedCoordinate {
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude in degrees.
    pub longitude_deg: f64,
    /// Identifier for the point.
    pub ident: String,
    /// Whether `ident` is the text as typed, because a route can hold it as it is.
    pub is_route_text: bool,
}

/// Reads a position in decimal degrees, degrees and minutes, degrees, minutes and seconds, one of
/// the compact forms of ICAO and ARINC 424 routes, or MGRS, which is a grid of the Earth only.
#[must_use]
pub fn parse_typed_coordinate(raw: &str, is_earth: bool) -> Option<TypedCoordinate> {
    let text = raw.trim().to_ascii_uppercase();
    let (latitude_deg, longitude_deg, ident) = parse_coord_formats(&text, is_earth)?;
    Some(TypedCoordinate {
        latitude_deg,
        longitude_deg,
        is_route_text: ident != format_compact_lat_lon(latitude_deg, longitude_deg),
        ident,
    })
}

/// Says why a point on a radial, such as `BAL180020`, has no position: its station is not known.
///
/// Returns nothing for text of another form.
#[must_use]
pub fn describe_missing_station(raw: &str, is_navdata_current: bool) -> Option<String> {
    let text = raw.trim().to_ascii_uppercase();
    let (station, ..) = split_frd(&text)?;
    if parse_mgrs(&text).is_some() {
        return None;
    }
    Some(if is_navdata_current {
        format!("{text} is a point on a radial of {station}, which is not in the navigation data.")
    } else {
        format!(
            "{text} is a point on a radial of {station}, which cannot be looked up without current navigation data."
        )
    })
}

fn parse_coord_formats(raw: &str, is_earth: bool) -> Option<(f64, f64, String)> {
    if is_earth && let Some((lat, lon)) = parse_mgrs(raw) {
        return Some((lat, lon, format_compact_lat_lon(lat, lon)));
    }
    if let Some(hit) = parse_slash_deg_min(raw) {
        return Some(hit);
    }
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
    if let Some(hit) = parse_compact_icao_coord(raw) {
        return Some(hit);
    }
    parse_spaced_dms_pair(raw)
}

fn parse_slash_deg_min(raw: &str) -> Option<(f64, f64, String)> {
    let (lhs, rhs) = raw.split_once('/')?;
    if rhs.contains('/') {
        return None;
    }
    let lhs = lhs.trim();
    let rhs = rhs.trim();
    // 4030N/07415W
    if lhs.len() == 5 && rhs.len() == 6 {
        let lb = lhs.as_bytes();
        let rb = rhs.as_bytes();
        let lat_h = *lb.get(4)?;
        let lon_h = *rb.get(5)?;
        if matches!(lat_h, b'N' | b'S') && matches!(lon_h, b'E' | b'W') {
            let lat = parse_dm(lhs.get(0..2)?, lhs.get(2..4)?, lat_h == b'S', 90.0)?;
            let lon = parse_dm(rhs.get(0..3)?, rhs.get(3..5)?, lon_h == b'W', 180.0)?;
            return Some((lat, lon, format!("{lhs}/{rhs}")));
        }
    }
    // 4030/07415 (N/W defaults)
    if lhs.len() == 4
        && rhs.len() == 5
        && lhs.bytes().all(|b| b.is_ascii_digit())
        && rhs.bytes().all(|b| b.is_ascii_digit())
    {
        let lat = parse_dm(lhs.get(0..2)?, lhs.get(2..4)?, false, 90.0)?;
        let lon = parse_dm(rhs.get(0..3)?, rhs.get(3..5)?, true, 180.0)?;
        return Some((lat, lon, format!("{lhs}/{rhs}")));
    }
    None
}

fn parse_compact_icao_coord(raw: &str) -> Option<(f64, f64, String)> {
    if !raw.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    match raw.len() {
        15 => parse_icao_dms_15(raw),
        11 => parse_icao_dm_11(raw),
        9 => parse_icao_mixed_9(raw),
        7 => parse_icao_deg_7(raw),
        5 => parse_arinc_oceanic_5(raw),
        _ => None,
    }
}

fn parse_icao_dms_15(raw: &str) -> Option<(f64, f64, String)> {
    let b = raw.as_bytes();
    let lat_h = *b.get(6)?;
    let lon_h = *b.get(14)?;
    if !matches!(lat_h, b'N' | b'S') || !matches!(lon_h, b'E' | b'W') {
        return None;
    }
    let lat = parse_dms(
        raw.get(0..2)?,
        raw.get(2..4)?,
        raw.get(4..6)?,
        lat_h == b'S',
        90.0,
    )?;
    let lon = parse_dms(
        raw.get(7..10)?,
        raw.get(10..12)?,
        raw.get(12..14)?,
        lon_h == b'W',
        180.0,
    )?;
    Some((lat, lon, raw.to_owned()))
}

fn parse_icao_dm_11(raw: &str) -> Option<(f64, f64, String)> {
    let b = raw.as_bytes();
    let lat_h = *b.get(4)?;
    let lon_h = *b.get(10)?;
    if !matches!(lat_h, b'N' | b'S') || !matches!(lon_h, b'E' | b'W') {
        return None;
    }
    let lat = parse_dm(raw.get(0..2)?, raw.get(2..4)?, lat_h == b'S', 90.0)?;
    let lon = parse_dm(raw.get(5..8)?, raw.get(8..10)?, lon_h == b'W', 180.0)?;
    Some((lat, lon, raw.to_owned()))
}

fn parse_icao_mixed_9(raw: &str) -> Option<(f64, f64, String)> {
    let b = raw.as_bytes();
    // DDMM[N|S]DDD[E|W] (e.g. 4030S074E)
    if let (Some(&lat_h), Some(&lon_h)) = (b.get(4), b.get(8))
        && matches!(lat_h, b'N' | b'S')
        && matches!(lon_h, b'E' | b'W')
    {
        let lat = parse_dm(raw.get(0..2)?, raw.get(2..4)?, lat_h == b'S', 90.0)?;
        let lon = parse_deg(raw.get(5..8)?, lon_h == b'W', 180.0)?;
        return Some((lat, lon, raw.to_owned()));
    }
    // DD[N|S]DDDMM[E|W] (e.g. 40N07415E)
    if let (Some(&lat_h), Some(&lon_h)) = (b.get(2), b.get(8))
        && matches!(lat_h, b'N' | b'S')
        && matches!(lon_h, b'E' | b'W')
    {
        let lat = parse_deg(raw.get(0..2)?, lat_h == b'S', 90.0)?;
        let lon = parse_dm(raw.get(3..6)?, raw.get(6..8)?, lon_h == b'W', 180.0)?;
        return Some((lat, lon, raw.to_owned()));
    }
    None
}

fn parse_icao_deg_7(raw: &str) -> Option<(f64, f64, String)> {
    let b = raw.as_bytes();
    let lat_h = *b.get(2)?;
    let lon_h = *b.get(6)?;
    if !matches!(lat_h, b'N' | b'S') || !matches!(lon_h, b'E' | b'W') {
        return None;
    }
    let lat = parse_deg(raw.get(0..2)?, lat_h == b'S', 90.0)?;
    let lon = parse_deg(raw.get(3..6)?, lon_h == b'W', 180.0)?;
    Some((lat, lon, raw.to_owned()))
}

/// Parses 5-char ARINC 424 oceanic shorthand (`5030N`, `50N30`, `5030E`, `50E30`, `5030S`, `5030W`, `50S30`, `50W30`).
fn parse_arinc_oceanic_5(raw: &str) -> Option<(f64, f64, String)> {
    let b = raw.as_bytes();
    let (lat_s, lon_s, hem, lon_offset) = if matches!(b.get(4), Some(b'N' | b'S' | b'E' | b'W'))
        && raw.get(0..4)?.bytes().all(|c| c.is_ascii_digit())
    {
        (raw.get(0..2)?, raw.get(2..4)?, *b.get(4)?, 0.0)
    } else if matches!(b.get(2), Some(b'N' | b'S' | b'E' | b'W'))
        && raw.get(0..2)?.bytes().all(|c| c.is_ascii_digit())
        && raw.get(3..5)?.bytes().all(|c| c.is_ascii_digit())
    {
        (raw.get(0..2)?, raw.get(3..5)?, *b.get(2)?, 100.0)
    } else {
        return None;
    };
    let lat_abs: f64 = lat_s.parse().ok()?;
    let lon_abs: f64 = lon_s.parse::<f64>().ok()? + lon_offset;
    let (lat_sign, lon_sign) = match hem {
        b'N' => (1.0, -1.0),
        b'E' => (1.0, 1.0),
        b'S' => (-1.0, 1.0),
        b'W' => (-1.0, -1.0),
        _ => return None,
    };
    let lat = lat_abs * lat_sign;
    let lon = lon_abs * lon_sign;
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((
        lat,
        lon,
        raw.to_owned(),
    ))
}

fn parse_deg(deg_s: &str, neg: bool, bound: f64) -> Option<f64> {
    if !deg_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let val = deg_s.parse::<f64>().ok()? * if neg { -1.0 } else { 1.0 };
    (-bound..=bound).contains(&val).then_some(val)
}

fn parse_dm(deg_s: &str, min_s: &str, neg: bool, bound: f64) -> Option<f64> {
    if !deg_s.bytes().all(|b| b.is_ascii_digit()) || !min_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let deg: f64 = deg_s.parse().ok()?;
    let min: f64 = min_s.parse().ok()?;
    if min >= 60.0 {
        return None;
    }
    let val = (deg + min / 60.0) * if neg { -1.0 } else { 1.0 };
    (-bound..=bound).contains(&val).then_some(val)
}

fn parse_dms(deg_s: &str, min_s: &str, sec_s: &str, neg: bool, bound: f64) -> Option<f64> {
    if !deg_s.bytes().all(|b| b.is_ascii_digit())
        || !min_s.bytes().all(|b| b.is_ascii_digit())
        || !sec_s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let deg: f64 = deg_s.parse().ok()?;
    let min: f64 = min_s.parse().ok()?;
    let sec: f64 = sec_s.parse().ok()?;
    if min >= 60.0 || sec >= 60.0 {
        return None;
    }
    let val = (deg + min / 60.0 + sec / 3_600.0) * if neg { -1.0 } else { 1.0 };
    (-bound..=bound).contains(&val).then_some(val)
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
    if saw_hem && let Some(value) = parse_joined_dm(s.trim(), is_lat, sign) {
        return Some(value);
    }
    let cleaned = s.replace(['°', '\'', '"'], " ");
    // One word that is no number makes it something else, such as a grid reference.
    let nums: Vec<f64> = cleaned
        .split_whitespace()
        .map(|p| p.parse::<f64>().ok())
        .collect::<Option<_>>()?;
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

/// Reads `3851` as 38°51' and `07702` as 77°02', the way a route writes them next to a hemisphere.
fn parse_joined_dm(digits: &str, is_lat: bool, sign: f64) -> Option<f64> {
    let (degree_digits, bound) = if is_lat { (2, 90.0) } else { (3, 180.0) };
    if digits.len() != degree_digits + 2 {
        return None;
    }
    let (deg, min) = digits.split_at_checked(degree_digits)?;
    parse_dm(deg, min, sign < 0.0, bound)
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

fn make_coord_feature(
    lat_deg: f64,
    lon_deg: f64,
    ident: String,
    region: &str,
    name: String,
) -> ClassifiedNavFeature {
    ClassifiedNavFeature {
        ident: ident.clone(),
        kind: NavPointKind::Fix,
        name,
        region: region.to_owned(),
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
